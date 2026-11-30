//! 内存跑分。
//!
//! - 读 / 写 / 拷贝带宽:512 MB 缓冲区,每个逻辑处理器一个线程各管一段,顺序读、写、拷贝
//! - 延迟:256 MB 缓冲区里按 64 字节缓存行做随机指针追逐,单线程,每一跳都要等上一跳
//!
//! 内存不够分配时跳过这一项,不崩溃。

use crate::cpu::XorShift;
use crate::runner::{Reporter, SubSpec, measure};
use crate::{CancelToken, Category, CategoryResult, Timing};
use std::hint::black_box;
use std::sync::atomic::{AtomicU64, Ordering};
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

pub fn run(
    timing: Timing,
    cancel: &CancelToken,
    rep: &mut Reporter<'_>,
) -> Result<CategoryResult, crate::Cancelled> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut subtests = Vec::new();

    rep.stage("分配内存", 0.0);
    let Some(mut buf) = alloc_u64(BANDWIDTH_BYTES / 8) else {
        return Ok(skipped("可用内存不足 768 MB,跳过内存测试"));
    };
    // 先整块写一遍,让系统把页真正分配下来,不把缺页算进带宽
    buf.fill(1);

    subtests.push(measure(SUBTESTS[0], timing, cancel, rep, |d| {
        Ok(bandwidth(threads, d, cancel, &mut buf, Kernel::Read))
    })?);
    subtests.push(measure(SUBTESTS[1], timing, cancel, rep, |d| {
        Ok(bandwidth(threads, d, cancel, &mut buf, Kernel::Write))
    })?);
    subtests.push(measure(SUBTESTS[2], timing, cancel, rep, |d| {
        Ok(bandwidth(threads, d, cancel, &mut buf, Kernel::Copy))
    })?);
    drop(buf);

    rep.stage("内存延迟 · 准备随机链", 0.0);
    let Some(chain) = build_chain(LATENCY_BYTES) else {
        return Ok(skipped("可用内存不足 256 MB,跳过内存延迟测试"));
    };
    subtests.push(measure(SUBTESTS[3], timing, cancel, rep, |d| {
        Ok(latency_ns(&chain, d, cancel))
    })?);
    cancel.check()?;

    Ok(CategoryResult {
        category: Category::Memory,
        name: Category::Memory.name().into(),
        subtests,
        score: None,
        skipped: None,
        detail: Some(format!("带宽测试使用 {threads} 个线程")),
    })
}

fn skipped(reason: &str) -> CategoryResult {
    CategoryResult {
        category: Category::Memory,
        name: Category::Memory.name().into(),
        subtests: Vec::new(),
        score: None,
        skipped: Some(reason.into()),
        detail: None,
    }
}

/// 分配失败返回 None,不让整个程序因为内存不足退出
fn alloc_u64(len: usize) -> Option<Vec<u64>> {
    let mut v: Vec<u64> = Vec::new();
    v.try_reserve_exact(len).ok()?;
    v.resize(len, 0);
    Some(v)
}

#[derive(Clone, Copy)]
enum Kernel {
    Read,
    Write,
    Copy,
}

/// 多线程带宽,返回 GB/s(10^9 字节)。拷贝把缓冲区前后两半当源和目标,按拷贝的字节数算。
fn bandwidth(
    threads: usize,
    duration: Duration,
    cancel: &CancelToken,
    buf: &mut [u64],
    kernel: Kernel,
) -> f64 {
    let bytes = AtomicU64::new(0);
    let start = Instant::now();
    let deadline = start + duration;

    std::thread::scope(|s| {
        let bytes = &bytes;
        match kernel {
            Kernel::Copy => {
                let (front, back) = buf.split_at_mut(buf.len() / 2);
                let chunk = front.len().div_ceil(threads);
                for (src, dst) in front.chunks(chunk).zip(back.chunks_mut(chunk)) {
                    s.spawn(move || {
                        let mut done = 0u64;
                        while Instant::now() < deadline && !cancel.is_cancelled() {
                            stream_copy(src, dst);
                            black_box(&mut *dst);
                            // 和 AIDA64 一样按读 + 写的总流量计
                            done += (src.len() * 16) as u64;
                        }
                        bytes.fetch_add(done, Ordering::Relaxed);
                    });
                }
            }
            Kernel::Read | Kernel::Write => {
                let chunk = buf.len().div_ceil(threads);
                for part in buf.chunks_mut(chunk) {
                    s.spawn(move || {
                        let mut done = 0u64;
                        let mut pass = 0u64;
                        while Instant::now() < deadline && !cancel.is_cancelled() {
                            match kernel {
                                Kernel::Read => {
                                    black_box(sum(part));
                                }
                                _ => {
                                    pass += 1;
                                    stream_fill(part, pass);
                                    black_box(&mut *part);
                                }
                            }
                            done += (part.len() * 8) as u64;
                        }
                        bytes.fetch_add(done, Ordering::Relaxed);
                    });
                }
            }
        }
    });
    bytes.load(Ordering::Relaxed) as f64 / start.elapsed().as_secs_f64() / 1e9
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
    #[allow(unused_unsafe)]
    let v = unsafe { _mm_set1_epi64x(value as i64) };
    for slot in body {
        unsafe { _mm_stream_si128(slot, v) };
    }
    #[allow(unused_unsafe)]
    unsafe {
        _mm_sfence()
    };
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
    #[allow(unused_unsafe)]
    unsafe {
        _mm_sfence()
    };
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
/// 每个缓存行开头存下一跳的下标。
fn build_chain(bytes: usize) -> Option<Vec<usize>> {
    let lines = bytes / LINE;
    let stride = LINE / size_of::<usize>();
    let mut order: Vec<u32> = Vec::new();
    order.try_reserve_exact(lines).ok()?;
    order.extend(0..lines as u32);
    let mut rng = XorShift(0x5DEE_CE66_D1CE_4E5B);
    for i in (1..lines).rev() {
        let j = (rng.next() % i as u64) as usize;
        order.swap(i, j);
    }
    let mut chain: Vec<usize> = Vec::new();
    chain.try_reserve_exact(lines * stride).ok()?;
    chain.resize(lines * stride, 0);
    for w in 0..lines {
        let from = order[w] as usize;
        let to = order[(w + 1) % lines] as usize;
        chain[from * stride] = to * stride;
    }
    Some(chain)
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
        let chain = build_chain(64 * 1024).unwrap();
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
    fn 求和() {
        let v: Vec<u64> = (1..=21).collect();
        assert_eq!(sum(&v), 231);
    }
}
