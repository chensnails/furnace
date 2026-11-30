//! CPU 跑分。
//!
//! - 整数:固定数据集上的 SHA-256 + 素数筛 + 简易 LZ 压缩,三样合成一个"单元"
//! - 浮点:分块 f64 矩阵乘法 + N-body 模拟,两样合成一个"单元"
//!
//! 单核用 1 个线程,多核每个逻辑处理器一个线程,统计每秒完成多少个单元。
//! 每个单元不到 1 毫秒,取消能立即生效。算法都手写,保证不同机器上跑的是同一份代码。

use crate::runner::{Reporter, SubSpec, measure};
use crate::{CancelToken, Category, CategoryResult, Timing};
use std::hint::black_box;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

pub const SUBTESTS: [SubSpec; 4] = [
    SubSpec {
        id: "cpu.int.single",
        name: "整数运算(单核)",
        unit: "次/秒",
        lower_is_better: false,
    },
    SubSpec {
        id: "cpu.int.multi",
        name: "整数运算(多核)",
        unit: "次/秒",
        lower_is_better: false,
    },
    SubSpec {
        id: "cpu.float.single",
        name: "浮点运算(单核)",
        unit: "次/秒",
        lower_is_better: false,
    },
    SubSpec {
        id: "cpu.float.multi",
        name: "浮点运算(多核)",
        unit: "次/秒",
        lower_is_better: false,
    },
];

pub fn run(
    timing: Timing,
    cancel: &CancelToken,
    rep: &mut Reporter<'_>,
) -> Result<CategoryResult, crate::Cancelled> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut subtests = Vec::new();
    for (i, spec) in SUBTESTS.iter().enumerate() {
        let is_int = i < 2;
        let n = if i % 2 == 0 { 1 } else { threads };
        subtests.push(measure(*spec, timing, cancel, rep, |d| {
            Ok(if is_int {
                rate::<IntWork>(n, d, cancel)
            } else {
                rate::<FloatWork>(n, d, cancel)
            })
        })?);
    }
    cancel.check()?;
    Ok(CategoryResult {
        category: Category::Cpu,
        name: Category::Cpu.name().into(),
        subtests,
        score: None,
        skipped: None,
        detail: Some(format!("多核测试使用 {threads} 个线程")),
    })
}

/// 一种工作负载:每个线程自己建一份数据,反复跑单元
trait Work {
    fn new() -> Self;
    /// 跑一个单元,返回校验值(防止被编译器优化掉)
    fn unit(&mut self) -> u64;
}

/// `threads` 个线程各自跑到截止时间,返回每秒完成的单元数。被取消时返回已有的速率,调用方会再查取消。
fn rate<W: Work>(threads: usize, duration: Duration, cancel: &CancelToken) -> f64 {
    let done = AtomicU64::new(0);
    let start = Instant::now();
    let deadline = start + duration;
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                if threads == 1 {
                    crate::affinity::pin_current_thread_to_best_core();
                }
                let mut w = W::new();
                let mut count = 0u64;
                let mut check = 0u64;
                while Instant::now() < deadline && !cancel.is_cancelled() {
                    check = check.wrapping_add(w.unit());
                    count += 1;
                }
                black_box(check);
                done.fetch_add(count, Ordering::Relaxed);
            });
        }
    });
    done.load(Ordering::Relaxed) as f64 / start.elapsed().as_secs_f64()
}

// ---------------------------------------------------------------- 整数

struct IntWork {
    data: Vec<u8>,
    text: Vec<u8>,
    sieve: Vec<bool>,
    lz_out: Vec<u8>,
    lz_table: Vec<u32>,
}

/// SHA-256 输入大小
const SHA_LEN: usize = 16 * 1024;
/// 素数筛上限
const SIEVE_LIMIT: usize = 64 * 1024;
/// LZ 压缩输入大小
const TEXT_LEN: usize = 16 * 1024;

impl Work for IntWork {
    fn new() -> Self {
        let mut rng = XorShift(0x9E37_79B9_7F4A_7C15);
        let data = (0..SHA_LEN).map(|_| rng.next() as u8).collect();
        Self {
            data,
            text: make_text(TEXT_LEN, 0x1234_5678),
            sieve: vec![true; SIEVE_LIMIT + 1],
            lz_out: Vec::with_capacity(TEXT_LEN * 2),
            lz_table: vec![0; LZ_HASH_SIZE],
        }
    }

    fn unit(&mut self) -> u64 {
        let h = sha256(black_box(&self.data));
        let primes = count_primes(&mut self.sieve);
        let packed = lz_compress(black_box(&self.text), &mut self.lz_out, &mut self.lz_table);
        u64::from(h[0]) ^ primes as u64 ^ packed as u64
    }
}

/// 简单的确定性伪随机数(xorshift64)
pub(crate) struct XorShift(pub u64);

impl XorShift {
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

/// 生成一段像文本的数据(从小词表里随机挑词),给 LZ 压缩用
fn make_text(len: usize, seed: u64) -> Vec<u8> {
    const WORDS: &[&str] = &[
        "furnace",
        "benchmark",
        "the",
        "of",
        "and",
        "memory",
        "processor",
        "integer",
        "float",
        "graphics",
        "disk",
        "speed",
        "score",
        "temperature",
        "炉火",
        "跑分",
        "处理器",
        "内存",
        "显卡",
        "硬盘",
        "速度",
        "a",
        "is",
        "to",
        "in",
        "that",
        "with",
        "for",
    ];
    let mut rng = XorShift(seed);
    let mut out = Vec::with_capacity(len + 32);
    while out.len() < len {
        out.extend_from_slice(WORDS[(rng.next() % WORDS.len() as u64) as usize].as_bytes());
        out.push(if rng.next().is_multiple_of(12) {
            b'\n'
        } else {
            b' '
        });
    }
    out.truncate(len);
    out
}

/// 埃氏筛,返回不超过上限的素数个数
fn count_primes(sieve: &mut [bool]) -> usize {
    sieve.fill(true);
    sieve[0] = false;
    sieve[1] = false;
    let n = sieve.len() - 1;
    let mut i = 2;
    while i * i <= n {
        if sieve[i] {
            let mut j = i * i;
            while j <= n {
                sieve[j] = false;
                j += i;
            }
        }
        i += 1;
    }
    sieve.iter().filter(|&&p| p).count()
}

/// SHA-256(FIPS 180-4),手写的纯软件实现
pub(crate) fn sha256(data: &[u8]) -> [u32; 8] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let mut compress = |block: &[u8]| {
        let mut w = [0u32; 64];
        for (i, word) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(y);
        }
    };

    let full = data.len() / 64 * 64;
    for block in data[..full].as_chunks::<64>().0 {
        compress(block);
    }
    // 补位:0x80,补零,末尾 8 字节放比特长度
    let mut tail = [0u8; 128];
    let rest = &data[full..];
    tail[..rest.len()].copy_from_slice(rest);
    tail[rest.len()] = 0x80;
    let tail_len = if rest.len() < 56 { 64 } else { 128 };
    tail[tail_len - 8..tail_len].copy_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in tail[..tail_len].as_chunks::<64>().0 {
        compress(block);
    }
    h
}

const LZ_HASH_BITS: u32 = 12;
const LZ_HASH_SIZE: usize = 1 << LZ_HASH_BITS;
const LZ_MIN_MATCH: usize = 4;
const LZ_MAX_MATCH: usize = 255 + LZ_MIN_MATCH;

/// 简易 LZ77 压缩。格式:标记字节 0 + 字面量;或标记字节 1 + 偏移(2 字节小端)+ 长度(1 字节)。
/// 返回压缩后长度。追求的是"像真压缩那样跑分支和查表",不追求压缩率。
fn lz_compress(input: &[u8], out: &mut Vec<u8>, table: &mut [u32]) -> usize {
    out.clear();
    table.fill(u32::MAX);
    let hash = |p: &[u8]| -> usize {
        let v = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
        (v.wrapping_mul(2_654_435_761) >> (32 - LZ_HASH_BITS)) as usize
    };
    let mut i = 0;
    while i < input.len() {
        if i + LZ_MIN_MATCH <= input.len() {
            let h = hash(&input[i..]);
            let cand = table[h];
            table[h] = i as u32;
            if cand != u32::MAX {
                let cand = cand as usize;
                let offset = i - cand;
                if offset <= u16::MAX as usize {
                    let max = (input.len() - i).min(LZ_MAX_MATCH);
                    let len = input[cand..]
                        .iter()
                        .zip(&input[i..i + max])
                        .take_while(|(a, b)| a == b)
                        .count();
                    if len >= LZ_MIN_MATCH {
                        out.push(1);
                        out.extend_from_slice(&(offset as u16).to_le_bytes());
                        out.push((len - LZ_MIN_MATCH) as u8);
                        i += len;
                        continue;
                    }
                }
            }
        }
        out.push(0);
        out.push(input[i]);
        i += 1;
    }
    out.len()
}

/// 解压,只给测试核对压缩是否正确
#[cfg(test)]
fn lz_decompress(packed: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < packed.len() {
        if packed[i] == 0 {
            out.push(packed[i + 1]);
            i += 2;
        } else {
            let offset = u16::from_le_bytes([packed[i + 1], packed[i + 2]]) as usize;
            let len = packed[i + 3] as usize + LZ_MIN_MATCH;
            let start = out.len() - offset;
            for k in 0..len {
                out.push(out[start + k]);
            }
            i += 4;
        }
    }
    out
}

// ---------------------------------------------------------------- 浮点

/// 矩阵边长
const MAT_N: usize = 64;
/// 分块大小
const MAT_BLOCK: usize = 16;
/// N-body 天体数
const BODIES: usize = 128;

struct FloatWork {
    a: Vec<f64>,
    b: Vec<f64>,
    c: Vec<f64>,
    /// 初始位置;每个单元都从这里开始
    pos0: Vec<[f64; 3]>,
    pos: Vec<[f64; 3]>,
    vel: Vec<[f64; 3]>,
    mass: Vec<f64>,
}

impl Work for FloatWork {
    fn new() -> Self {
        let mut rng = XorShift(0xDEAD_BEEF_CAFE_F00D);
        let mut unit = || (rng.next() % 10_000) as f64 / 10_000.0;
        let a = (0..MAT_N * MAT_N).map(|_| unit() - 0.5).collect();
        let b = (0..MAT_N * MAT_N).map(|_| unit() - 0.5).collect();
        let pos0: Vec<[f64; 3]> = (0..BODIES)
            .map(|_| [unit() * 10.0, unit() * 10.0, unit() * 10.0])
            .collect();
        let vel = (0..BODIES).map(|_| [0.0; 3]).collect();
        let mass = (0..BODIES).map(|_| 0.5 + unit()).collect();
        Self {
            a,
            b,
            c: vec![0.0; MAT_N * MAT_N],
            pos: pos0.clone(),
            pos0,
            vel,
            mass,
        }
    }

    fn unit(&mut self) -> u64 {
        matmul_blocked(black_box(&self.a), black_box(&self.b), &mut self.c);
        // 每个单元都从同一状态开始:位置和速度一起复位。只复位速度的话天体会越跑越近,
        // 坐标差掉进非规格化浮点数,计算慢几十倍,分数随运行时长忽高忽低
        self.pos.copy_from_slice(&self.pos0);
        self.vel.iter_mut().for_each(|v| *v = [0.0; 3]);
        let e = nbody_step(&mut self.pos, &mut self.vel, &self.mass, 0.001);
        (self.c[MAT_N + 1] * 1e6) as i64 as u64 ^ (e * 1e6) as i64 as u64
    }
}

/// 分块矩阵乘法 C = A × B(行主序,MAT_N × MAT_N)
fn matmul_blocked(a: &[f64], b: &[f64], c: &mut [f64]) {
    c.fill(0.0);
    for ii in (0..MAT_N).step_by(MAT_BLOCK) {
        for kk in (0..MAT_N).step_by(MAT_BLOCK) {
            for jj in (0..MAT_N).step_by(MAT_BLOCK) {
                for i in ii..ii + MAT_BLOCK {
                    for k in kk..kk + MAT_BLOCK {
                        let aik = a[i * MAT_N + k];
                        let row_b = &b[k * MAT_N + jj..k * MAT_N + jj + MAT_BLOCK];
                        let row_c = &mut c[i * MAT_N + jj..i * MAT_N + jj + MAT_BLOCK];
                        for (cv, bv) in row_c.iter_mut().zip(row_b) {
                            *cv += aik * bv;
                        }
                    }
                }
            }
        }
    }
}

/// N-body 走一步(两两引力,带软化项),返回动能
fn nbody_step(pos: &mut [[f64; 3]], vel: &mut [[f64; 3]], mass: &[f64], dt: f64) -> f64 {
    let n = pos.len();
    for i in 0..n {
        let mut acc = [0.0f64; 3];
        let pi = pos[i];
        for j in 0..n {
            let d = [pos[j][0] - pi[0], pos[j][1] - pi[1], pos[j][2] - pi[2]];
            let dist2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2] + 0.01;
            let inv = mass[j] / (dist2 * dist2.sqrt());
            acc[0] += d[0] * inv;
            acc[1] += d[1] * inv;
            acc[2] += d[2] * inv;
        }
        for k in 0..3 {
            vel[i][k] += acc[k] * dt;
        }
    }
    let mut energy = 0.0;
    for i in 0..n {
        for k in 0..3 {
            pos[i][k] += vel[i][k] * dt;
        }
        let v2 = vel[i][0] * vel[i][0] + vel[i][1] * vel[i][1] + vel[i][2] * vel[i][2];
        energy += 0.5 * mass[i] * v2;
    }
    energy
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(h: [u32; 8]) -> String {
        h.iter().map(|w| format!("{w:08x}")).collect()
    }

    #[test]
    fn sha256_标准向量() {
        assert_eq!(
            hex(sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // 56 字节,补位要多出一个块
        assert_eq!(
            hex(sha256(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn 素数筛() {
        let mut s = vec![true; 101];
        assert_eq!(count_primes(&mut s), 25);
        let mut s = vec![true; SIEVE_LIMIT + 1];
        assert_eq!(count_primes(&mut s), 6542);
    }

    #[test]
    fn lz_压缩能还原且确实变小() {
        let text = make_text(TEXT_LEN, 42);
        let mut out = Vec::new();
        let mut table = vec![0; LZ_HASH_SIZE];
        let n = lz_compress(&text, &mut out, &mut table);
        assert!(n < text.len(), "文本应该能压缩:{n} >= {}", text.len());
        assert_eq!(lz_decompress(&out), text);
    }

    #[test]
    fn 矩阵乘法和朴素算法一致() {
        let w = FloatWork::new();
        let mut c = vec![0.0; MAT_N * MAT_N];
        matmul_blocked(&w.a, &w.b, &mut c);
        for i in [0, 17, 63] {
            for j in [0, 5, 63] {
                let naive: f64 = (0..MAT_N)
                    .map(|k| w.a[i * MAT_N + k] * w.b[k * MAT_N + j])
                    .sum();
                assert!((c[i * MAT_N + j] - naive).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn 单元结果确定() {
        let mut a = IntWork::new();
        let mut b = IntWork::new();
        assert_eq!(a.unit(), b.unit());
        let mut a = FloatWork::new();
        let mut b = FloatWork::new();
        assert_eq!(a.unit(), b.unit());
    }
}
