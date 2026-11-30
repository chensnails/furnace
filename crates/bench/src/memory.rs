//! 内存跑分。
//!
//! - 读 / 写 / 拷贝带宽:512 MB 缓冲区,每个逻辑处理器一个线程各管一段,顺序读、写、拷贝
//! - 延迟:256 MB 缓冲区里按 64 字节缓存行做随机指针追逐,单线程,每一跳都要等上一跳
//!
//! 分配前先看可用物理内存,不够就跳过,不让系统边测边换页;分配失败同样跳过,不崩溃。

use crate::cpu::XorShift;
use crate::runner::{self, Abort, Reporter, SubSpec, measure, parallel_rate};
use crate::{CancelToken, Category, CategoryResult, Timing};
use std::hint::black_box;
use std::time::{Duration, Instant};

pub const SUBTESTS: [SubSpec; 4] = [
    SubSpec {
        id: "mem.read",
        name: "内存读取",
        unit: "GB/s",
        lower_is_better: false,
    },
    SubSpec {
        id: "mem.write",
        name: "内存写入",
        unit: "GB/s",
        lower_is_better: false,
    },
    SubSpec {
        id: "mem.copy",
        name: "内存拷贝",
        unit: "GB/s",
        lower_is_better: false,
    },
    SubSpec {
        id: "mem.latency",
        name: "内存延迟",
        unit: "ns",
        lower_is_better: true,
    },
];

const BANDWIDTH_BYTES: usize = 512 * 1024 * 1024;
const LATENCY_BYTES: usize = 256 * 1024 * 1024;
const LINE: usize = 64;
/// 可用物理内存除了测试缓冲区,还要再留这么多给系统和别的程序,免得测着测着换页
const PHYS_MARGIN: u64 = 512 * 1024 * 1024;
/// 准备阶段(写满缓冲区、建随机链)每做这么多就查一次取消
const PREP_CHUNK: usize = 1 << 20;

pub fn run(
    timing: Timing,
    cancel: &CancelToken,
    rep: &mut Reporter<'_>,
) -> Result<CategoryResult, crate::Cancelled> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    runner::category(Category::Memory, |r| {
        r.detail = Some(format!("带宽测试使用 {threads} 个线程"));

        // 带宽和延迟的缓冲区不同时占用:带宽测完先释放,再建延迟的随机链
        rep.stage("分配内存", 0.0);
        check_physical(available_physical(), BANDWIDTH_BYTES, "带宽测试")?;
        // 写满一遍,让系统把页真正分配下来,不把缺页算进带宽。填 1 不填 0:申请后紧跟着填 0
        // 可能被编译器合并成"申请清零内存",系统给的是还没落实的零页,等于没写
        let mut buf = alloc_filled(BANDWIDTH_BYTES / 8, 1u64, cancel)?;
        for (spec, kernel) in SUBTESTS
            .iter()
            .zip([Kernel::Read, Kernel::Write, Kernel::Copy])
        {
            r.subtests.push(measure(*spec, timing, cancel, rep, |d| {
                bandwidth(threads, d, cancel, &mut buf, kernel)
            })?);
        }
        drop(buf);

        rep.stage("内存延迟 · 准备随机链", 0.0);
        check_physical(available_physical(), LATENCY_BYTES, "延迟测试")?;
        let chain = build_chain(LATENCY_BYTES, cancel)?;
        r.subtests
            .push(measure(SUBTESTS[3], timing, cancel, rep, |d| {
                Ok(latency_ns(&chain, d, cancel))
            })?);
        Ok(())
    })
}

/// 可用物理内存(字节);读不到返回 None
#[cfg(windows)]
fn available_physical() -> Option<u64> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe { GlobalMemoryStatusEx(&mut status) }.ok()?;
    Some(status.ullAvailPhys)
}

#[cfg(not(windows))]
fn available_physical() -> Option<u64> {
    None
}

/// 可用物理内存要够 缓冲区 + 余量。只靠 `try_reserve` 不行:它只看提交量,
/// 物理内存不够时照样分配成功,测的就成了换页速度。读不到可用内存时不拦。
fn check_physical(available: Option<u64>, bytes: usize, what: &str) -> Result<(), Abort> {
    let need = bytes as u64 + PHYS_MARGIN;
    match available {
        Some(avail) if avail < need => Err(Abort::failed(format!(
            "可用物理内存不足:{what}需要 {} MB({} MB 缓冲区 + {} MB 余量),现在只有 {} MB",
            need >> 20,
            bytes >> 20,
            PHYS_MARGIN >> 20,
            avail >> 20
        ))),
        _ => Ok(()),
    }
}

/// 分配一块缓冲区并写满 `value`,分块写、块间查取消。分配失败跳过,不让整个程序因为内存不足退出。
fn alloc_filled<T: Clone>(len: usize, value: T, cancel: &CancelToken) -> Result<Vec<T>, Abort> {
    let mut v: Vec<T> = Vec::new();
    v.try_reserve_exact(len)
        .map_err(|_| Abort::failed(format!("分配 {} MB 内存失败", (len * size_of::<T>()) >> 20)))?;
    while v.len() < len {
        cancel.check()?;
        let n = (len - v.len()).min(PREP_CHUNK);
        v.resize(v.len() + n, value.clone());
    }
    Ok(v)
}

#[derive(Clone, Copy)]
enum Kernel {
    Read,
    Write,
    Copy,
}

/// 多线程带宽,返回 GB/s(10^9 字节)。每个线程管一段;拷贝把缓冲区前后两半当源和目标。
fn bandwidth(
    threads: usize,
    duration: Duration,
    cancel: &CancelToken,
    buf: &mut [u64],
    kernel: Kernel,
) -> Result<f64, Abort> {
    let bytes_per_sec = match kernel {
        Kernel::Read => {
            let parts: Vec<&[u64]> = buf.chunks(buf.len().div_ceil(threads)).collect();
            parallel_rate(parts, duration, cancel, Ok, |part| {
                black_box(sum(part));
                Ok((part.len() * 8) as u64)
            })?
        }
        Kernel::Write => {
            // 每一遍写的值都不一样(遍数),免得被当成重复写入省掉
            let parts: Vec<(&mut [u64], u64)> = buf
                .chunks_mut(buf.len().div_ceil(threads))
                .map(|part| (part, 0))
                .collect();
            parallel_rate(parts, duration, cancel, Ok, |(part, pass)| {
                *pass += 1;
                stream_fill(part, *pass);
                black_box(&mut **part);
                Ok((part.len() * 8) as u64)
            })?
        }
        Kernel::Copy => {
            let (front, back) = buf.split_at_mut(buf.len() / 2);
            let chunk = front.len().div_ceil(threads);
            let parts: Vec<(&[u64], &mut [u64])> =
                front.chunks(chunk).zip(back.chunks_mut(chunk)).collect();
            parallel_rate(parts, duration, cancel, Ok, |(src, dst)| {
                stream_copy(src, dst);
                black_box(&mut **dst);
                // 和 AIDA64 一样按读 + 写的总流量计
                Ok((src.len() * 16) as u64)
            })?
        }
    };
    Ok(bytes_per_sec / 1e9)
}

/// 写内存用非临时存储(绕过缓存直接写内存),和 AIDA64 等工具口径一致。
/// 普通写入要先把缓存行读进来(RFO),测出来只有一半带宽,测的就不是"写"了。
#[cfg(target_arch = "x86_64")]
fn stream_fill(dst: &mut [u64], value: u64) {
    use std::arch::x86_64::{__m128i, _mm_set1_epi64x, _mm_sfence, _mm_stream_si128};
    // 开头不满 16 字节对齐的部分、结尾零头用普通写入
    let (head, body, tail) = unsafe { dst.align_to_mut::<__m128i>() };
    head.fill(value);
    tail.fill(value);
    // 这几个内建函数带 #[target_feature(enable = "sse2")],调用方没标同样的特性时仍要 unsafe
    let v = unsafe { _mm_set1_epi64x(value as i64) };
    for slot in body {
        unsafe { _mm_stream_si128(slot, v) };
    }
    unsafe { _mm_sfence() };
}

#[cfg(not(target_arch = "x86_64"))]
fn stream_fill(dst: &mut [u64], value: u64) {
    dst.fill(value);
}

/// 拷贝:普通读 + 非临时写
#[cfg(target_arch = "x86_64")]
fn stream_copy(src: &[u64], dst: &mut [u64]) {
    use std::arch::x86_64::{__m128i, _mm_loadu_si128, _mm_sfence, _mm_stream_si128};
    let len = src.len().min(dst.len());
    let (src, dst) = (&src[..len], &mut dst[..len]);
    let (head, body, tail) = unsafe { dst.align_to_mut::<__m128i>() };
    let (h, b) = (head.len(), body.len() * 2);
    head.copy_from_slice(&src[..h]);
    tail.copy_from_slice(&src[h + b..]);
    let body_src = src[h..h + b].as_ptr().cast::<__m128i>();
    for (i, slot) in body.iter_mut().enumerate() {
        unsafe { _mm_stream_si128(slot, _mm_loadu_si128(body_src.add(i))) };
    }
    unsafe { _mm_sfence() };
}

#[cfg(not(target_arch = "x86_64"))]
fn stream_copy(src: &[u64], dst: &mut [u64]) {
    dst.copy_from_slice(src);
}

/// 8 路独立累加,让编译器能向量化、CPU 能并行发射
fn sum(c: &[u64]) -> u64 {
    let mut acc = [0u64; 8];
    let (blocks, rest) = c.as_chunks::<8>();
    for blk in blocks {
        for (a, v) in acc.iter_mut().zip(blk) {
            *a = a.wrapping_add(*v);
        }
    }
    acc.iter().chain(rest).fold(0u64, |a, &b| a.wrapping_add(b))
}

/// 建一条覆盖所有缓存行的随机环(Sattolo 洗牌保证是一个大环),
/// 每个缓存行开头存下一跳的下标。256 MB 的链要建几百毫秒,洗牌和写链都分块做、块间查取消。
fn build_chain(bytes: usize, cancel: &CancelToken) -> Result<Vec<usize>, Abort> {
    let lines = bytes / LINE;
    let stride = LINE / size_of::<usize>();
    let mut order: Vec<u32> = Vec::new();
    order
        .try_reserve_exact(lines)
        .map_err(|_| Abort::failed(format!("分配 {} MB 内存失败", (lines * 4) >> 20)))?;
    order.extend(0..lines as u32);
    let mut rng = XorShift(0x5DEE_CE66_D1CE_4E5B);
    // i 从 lines-1 往下到 1,每块 PREP_CHUNK 个
    let mut top = lines;
    while top > 1 {
        cancel.check()?;
        let bottom = top.saturating_sub(PREP_CHUNK).max(1);
        for i in (bottom..top).rev() {
            let j = (rng.next() % i as u64) as usize;
            order.swap(i, j);
        }
        top = bottom;
    }
    let mut chain = alloc_filled(lines * stride, 0usize, cancel)?;
    for block in (0..lines).step_by(PREP_CHUNK) {
        cancel.check()?;
        for w in block..(block + PREP_CHUNK).min(lines) {
            let from = order[w] as usize;
            let to = order[(w + 1) % lines] as usize;
            chain[from * stride] = to * stride;
        }
    }
    Ok(chain)
}

/// 指针追逐,返回每一跳的平均纳秒数
fn latency_ns(chain: &[usize], duration: Duration, cancel: &CancelToken) -> f64 {
    // 放到单独的线程里绑核跑:线程在核心间迁移会把缓存和 TLB 一起清掉,延迟忽高忽低
    std::thread::scope(|s| {
        s.spawn(|| {
            crate::affinity::pin_current_thread_to_best_core();
            chase(chain, duration, cancel)
        })
        .join()
        .unwrap_or(0.0)
    })
}

fn chase(chain: &[usize], duration: Duration, cancel: &CancelToken) -> f64 {
    const BATCH: u64 = 200_000;
    let start = Instant::now();
    let mut p = 0usize;
    let mut hops = 0u64;
    while start.elapsed() < duration && !cancel.is_cancelled() {
        for _ in 0..BATCH {
            p = chain[p];
        }
        hops += BATCH;
    }
    black_box(p);
    start.elapsed().as_nanos() as f64 / hops.max(1) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 随机链是一个覆盖全部缓存行的大环() {
        let chain = build_chain(64 * 1024, &CancelToken::new()).unwrap();
        let stride = LINE / size_of::<usize>();
        let lines = chain.len() / stride;
        let mut p = 0;
        let mut seen = vec![false; lines];
        for _ in 0..lines {
            assert!(!seen[p / stride], "提前回到了走过的缓存行");
            seen[p / stride] = true;
            p = chain[p];
        }
        assert_eq!(p, 0);
        assert!(seen.iter().all(|&s| s));
    }

    #[test]
    fn 非临时写和拷贝结果正确() {
        // 故意从奇数位置切,让开头不对齐
        let mut buf = vec![0u64; 1001];
        stream_fill(&mut buf[1..], 7);
        assert_eq!(buf[0], 0);
        assert!(buf[1..].iter().all(|&v| v == 7));
        let src: Vec<u64> = (0..999).collect();
        let mut dst = vec![0u64; 1000];
        stream_copy(&src, &mut dst[1..]);
        assert_eq!(&dst[1..], &src[..]);
    }

    #[test]
    fn 可用物理内存不够就跳过() {
        const MB: u64 = 1024 * 1024;
        assert!(check_physical(Some(2048 * MB), BANDWIDTH_BYTES, "带宽测试").is_ok());
        assert!(check_physical(None, BANDWIDTH_BYTES, "带宽测试").is_ok());
        let Err(Abort::Failed(reason)) =
            check_physical(Some(900 * MB), BANDWIDTH_BYTES, "带宽测试")
        else {
            panic!("900 MB 不够带宽测试");
        };
        assert!(
            reason.contains("1024 MB") && reason.contains("900 MB"),
            "{reason}"
        );
        // 延迟测试单独占 256 MB,带宽的缓冲区那时已经释放
        assert!(check_physical(Some(800 * MB), LATENCY_BYTES, "延迟测试").is_ok());
    }

    #[test]
    fn 建随机链能取消() {
        let cancel = CancelToken::new();
        cancel.cancel();
        assert_eq!(
            build_chain(64 * 1024, &cancel).unwrap_err(),
            Abort::Cancelled
        );
    }

    #[test]
    fn 求和() {
        let v: Vec<u64> = (1..=21).collect();
        assert_eq!(sum(&v), 231);
    }
}
