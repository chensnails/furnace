//! 硬盘跑分。
//!
//! - 顺序读写:1 MiB 块,单线程单队列
//! - 随机 4K 读写:4 KiB 块,单线程,和 8 线程各一组
//!
//! 测试文件用 `FILE_FLAG_NO_BUFFERING | FILE_FLAG_WRITE_THROUGH` 打开,缓冲区按 4096 对齐,
//! 测的是盘不是系统缓存。文件还带 `FILE_FLAG_DELETE_ON_CLOSE`:正常结束、取消、出错、
//! 甚至进程被强行结束,系统关句柄时都会把它删掉。

use crate::runner::{Reporter, SubSpec, measure};
use crate::{BenchOptions, CancelToken, Category, CategoryResult, Timing};
use serde::Serialize;

pub const SUBTESTS: [SubSpec; 6] = [
    SubSpec {
        id: "disk.seq.read",
        name: "顺序读取",
        unit: "MB/s",
        lower_is_better: false,
    },
    SubSpec {
        id: "disk.seq.write",
        name: "顺序写入",
        unit: "MB/s",
        lower_is_better: false,
    },
    SubSpec {
        id: "disk.rnd4k.read",
        name: "4K 随机读取(单线程)",
        unit: "IOPS",
        lower_is_better: false,
    },
    SubSpec {
        id: "disk.rnd4k.write",
        name: "4K 随机写入(单线程)",
        unit: "IOPS",
        lower_is_better: false,
    },
    SubSpec {
        id: "disk.rnd4k.read.t8",
        name: "4K 随机读取(8 线程)",
        unit: "IOPS",
        lower_is_better: false,
    },
    SubSpec {
        id: "disk.rnd4k.write.t8",
        name: "4K 随机写入(8 线程)",
        unit: "IOPS",
        lower_is_better: false,
    },
];

/// 可以拿来测试的分区
#[derive(Serialize, Clone, Debug)]
pub struct Volume {
    /// 盘符根目录,如 `C:\`
    pub root: String,
    pub label: Option<String>,
    pub free_bytes: u64,
    pub total_bytes: u64,
    pub is_system: bool,
}

fn skipped(reason: impl Into<String>) -> CategoryResult {
    CategoryResult {
        category: Category::Disk,
        name: Category::Disk.name().into(),
        subtests: Vec::new(),
        score: None,
        skipped: Some(reason.into()),
        detail: None,
    }
}

#[cfg(windows)]
pub use imp::{list_volumes, run};

#[cfg(not(windows))]
pub fn list_volumes() -> Vec<Volume> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn run(
    _opts: &BenchOptions,
    _timing: Timing,
    _cancel: &CancelToken,
    _rep: &mut Reporter<'_>,
) -> Result<CategoryResult, crate::Cancelled> {
    Ok(skipped("当前只支持 Windows"))
}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::cpu::XorShift;
    use crate::runner::run_until;
    use std::alloc::{Layout, alloc_zeroed, dealloc};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE};
    use windows::Win32::Storage::FileSystem::{
        CREATE_ALWAYS, CreateFileW, FILE_FLAG_DELETE_ON_CLOSE, FILE_FLAG_NO_BUFFERING,
        FILE_FLAG_WRITE_THROUGH, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ,
        FILE_SHARE_WRITE, GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives,
        GetVolumeInformationW, OPEN_EXISTING, ReadFile, WriteFile,
    };
    use windows::Win32::System::IO::OVERLAPPED;
    use windows::core::HSTRING;

    /// 系统的 `DRIVE_FIXED`
    const DRIVE_FIXED: u32 = 3;
    const SEQ_BLOCK: usize = 1024 * 1024;
    const RND_BLOCK: usize = 4096;
    const ALIGN: usize = 4096;
    const THREADS: usize = 8;
    /// 剩余空间至少要比测试文件多这么多
    const MARGIN: u64 = 256 * 1024 * 1024;
    /// 测试文件名前缀,启动时顺手清掉上次异常残留
    const FILE_PREFIX: &str = "furnace-bench-";

    pub fn list_volumes() -> Vec<Volume> {
        let system = std::env::var("SystemDrive")
            .unwrap_or_else(|_| "C:".into())
            .to_ascii_uppercase();
        let mask = unsafe { GetLogicalDrives() };
        let mut out = Vec::new();
        for i in 0..26u32 {
            if mask & (1 << i) == 0 {
                continue;
            }
            let letter = (b'A' + i as u8) as char;
            let root = format!("{letter}:\\");
            let root_h = HSTRING::from(root.as_str());
            if unsafe { GetDriveTypeW(&root_h) } != DRIVE_FIXED {
                continue;
            }
            let Some((free, total)) = free_space(Path::new(&root)) else {
                continue;
            };
            let mut label = [0u16; 261];
            let label =
                unsafe { GetVolumeInformationW(&root_h, Some(&mut label), None, None, None, None) }
                    .ok()
                    .map(|_| wide(&label))
                    .filter(|s| !s.trim().is_empty());
            out.push(Volume {
                is_system: root.starts_with(&system),
                root,
                label,
                free_bytes: free,
                total_bytes: total,
            });
        }
        out
    }

    fn wide(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }

    fn free_space(dir: &Path) -> Option<(u64, u64)> {
        let mut free = 0u64;
        let mut total = 0u64;
        let path = HSTRING::from(dir.as_os_str());
        unsafe { GetDiskFreeSpaceExW(&path, Some(&mut free), Some(&mut total), None) }.ok()?;
        Some((free, total))
    }

    /// 把用户选的盘换成实际放测试文件的目录:系统盘用系统临时目录,其他盘用盘根下的
    /// `.furnace-bench`(测完连目录一起删)。
    fn resolve_dir(choice: Option<&Path>) -> (PathBuf, bool) {
        let temp = std::env::temp_dir();
        let Some(choice) = choice else {
            return (temp, false);
        };
        let same_drive = |a: &Path, b: &Path| {
            let d = |p: &Path| {
                p.to_string_lossy()
                    .chars()
                    .next()
                    .map(|c| c.to_ascii_uppercase())
            };
            d(a) == d(b)
        };
        if same_drive(choice, &temp) {
            return (temp, false);
        }
        let is_root = choice.parent().is_none();
        if is_root {
            (choice.join(".furnace-bench"), true)
        } else {
            (choice.to_path_buf(), false)
        }
    }

    /// 测试文件的守卫:不管怎么离开(正常、取消、出错、panic),drop 时关句柄、删文件、删自己建的目录。
    struct TestFile {
        handle: HANDLE,
        path: PathBuf,
        dir: PathBuf,
        remove_dir: bool,
    }

    impl Drop for TestFile {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.handle);
            }
            let _ = std::fs::remove_file(&self.path);
            if self.remove_dir {
                let _ = std::fs::remove_dir(&self.dir);
            }
        }
    }

    fn flags(delete_on_close: bool) -> FILE_FLAGS_AND_ATTRIBUTES {
        let mut f = FILE_FLAG_NO_BUFFERING | FILE_FLAG_WRITE_THROUGH;
        if delete_on_close {
            f |= FILE_FLAG_DELETE_ON_CLOSE;
        }
        f
    }

    fn open(path: &Path, create: bool) -> windows::core::Result<HANDLE> {
        let name = HSTRING::from(path.as_os_str());
        unsafe {
            CreateFileW(
                &name,
                (GENERIC_READ | GENERIC_WRITE).0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                if create { CREATE_ALWAYS } else { OPEN_EXISTING },
                flags(create),
                None,
            )
        }
    }

    /// 按 4096 对齐的缓冲区(无缓冲 IO 要求地址和长度都按扇区对齐)
    struct AlignedBuf {
        ptr: *mut u8,
        len: usize,
    }

    impl AlignedBuf {
        fn new(len: usize, seed: u64) -> Option<Self> {
            let layout = Layout::from_size_align(len, ALIGN).ok()?;
            let ptr = unsafe { alloc_zeroed(layout) };
            if ptr.is_null() {
                return None;
            }
            let mut b = Self { ptr, len };
            // 填随机数据,免得有的固态盘主控压缩/去重零数据,测出虚高的写入速度
            let mut rng = XorShift(seed | 1);
            for chunk in b.as_mut().chunks_mut(8) {
                let v = rng.next().to_le_bytes();
                chunk.copy_from_slice(&v[..chunk.len()]);
            }
            Some(b)
        }
        fn as_mut(&mut self) -> &mut [u8] {
            unsafe { std::slice::from_raw_parts_mut(self.ptr, self.len) }
        }
        fn as_ref(&self) -> &[u8] {
            unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
        }
    }

    impl Drop for AlignedBuf {
        fn drop(&mut self) {
            unsafe { dealloc(self.ptr, Layout::from_size_align_unchecked(self.len, ALIGN)) }
        }
    }

    fn overlapped(offset: u64) -> OVERLAPPED {
        let mut ov = OVERLAPPED::default();
        ov.Anonymous.Anonymous.Offset = offset as u32;
        ov.Anonymous.Anonymous.OffsetHigh = (offset >> 32) as u32;
        ov
    }

    fn read_at(h: HANDLE, buf: &mut AlignedBuf, offset: u64) -> bool {
        let mut ov = overlapped(offset);
        let mut n = 0u32;
        unsafe { ReadFile(h, Some(buf.as_mut()), Some(&mut n), Some(&mut ov)) }.is_ok()
    }

    fn write_at(h: HANDLE, buf: &AlignedBuf, offset: u64) -> bool {
        let mut ov = overlapped(offset);
        let mut n = 0u32;
        unsafe { WriteFile(h, Some(buf.as_ref()), Some(&mut n), Some(&mut ov)) }.is_ok()
    }

    #[derive(Clone, Copy)]
    enum Pattern {
        SeqRead,
        SeqWrite,
        RndRead,
        RndWrite,
    }

    pub fn run(
        opts: &BenchOptions,
        timing: Timing,
        cancel: &CancelToken,
        rep: &mut Reporter<'_>,
    ) -> Result<CategoryResult, crate::Cancelled> {
        let size = opts.disk_size_mb.max(64) * 1024 * 1024;
        // remove_dir:`.furnace-bench` 是我们专用的目录,不管是不是这次建的,测完都删
        // (只有空目录才删得掉;上次被强行结束留下的空目录也会这样被清掉)
        let (dir, remove_dir) = resolve_dir(opts.disk_dir.as_deref());
        if let Err(e) = std::fs::create_dir_all(&dir) {
            return Ok(skipped(format!("无法创建测试目录 {}:{e}", dir.display())));
        }
        clean_leftovers(&dir);

        match free_space(&dir) {
            Some((free, _)) if free >= size + MARGIN => {}
            Some((free, _)) => {
                if remove_dir {
                    let _ = std::fs::remove_dir(&dir);
                }
                return Ok(skipped(format!(
                    "剩余空间不足:需要 {} MB,只有 {} MB",
                    (size + MARGIN) / 1_048_576,
                    free / 1_048_576
                )));
            }
            None => {}
        }

        let path = dir.join(format!("{FILE_PREFIX}{}.tmp", std::process::id()));
        let handle = match open(&path, true) {
            Ok(h) => h,
            Err(e) => {
                if remove_dir {
                    let _ = std::fs::remove_dir(&dir);
                }
                return Ok(skipped(format!("无法创建测试文件:{e}")));
            }
        };
        let file = TestFile {
            handle,
            path,
            dir,
            remove_dir,
        };

        // 先把整个文件写满随机数据:没写过的区域读起来不碰盘,会测出假的读取速度
        let Some(fill) = AlignedBuf::new(SEQ_BLOCK, 1) else {
            return Ok(skipped("分配缓冲区失败"));
        };
        let blocks = size / SEQ_BLOCK as u64;
        for i in 0..blocks {
            cancel.check()?;
            if i % 64 == 0 {
                rep.stage(format!("准备测试文件 {}%", i * 100 / blocks), 0.0);
            }
            if !write_at(file.handle, &fill, i * SEQ_BLOCK as u64) {
                return Ok(skipped("写入测试文件失败"));
            }
        }

        let patterns = [
            (Pattern::SeqRead, 1),
            (Pattern::SeqWrite, 1),
            (Pattern::RndRead, 1),
            (Pattern::RndWrite, 1),
            (Pattern::RndRead, THREADS),
            (Pattern::RndWrite, THREADS),
        ];
        let mut subtests = Vec::new();
        for (spec, (pattern, threads)) in SUBTESTS.iter().zip(patterns) {
            let mut failed = false;
            let sub = measure(*spec, timing, cancel, rep, |d| {
                let r = if threads == 1 {
                    single(file.handle, pattern, size, d, cancel)
                } else {
                    multi(&file.path, pattern, size, threads, d, cancel)
                };
                Ok(r.unwrap_or_else(|| {
                    failed = true;
                    0.0
                }))
            })?;
            if failed {
                return Ok(skipped(format!("{}时读写出错", spec.name)));
            }
            subtests.push(sub);
        }
        cancel.check()?;

        let detail = format!(
            "测试位置 {},测试文件 {} MB",
            file.dir.display(),
            size / 1_048_576
        );
        drop(file);
        Ok(CategoryResult {
            category: Category::Disk,
            name: Category::Disk.name().into(),
            subtests,
            score: None,
            skipped: None,
            detail: Some(detail),
        })
    }

    /// 清掉以前异常退出留下的测试文件(正常情况下不会有)
    fn clean_leftovers(dir: &Path) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with(FILE_PREFIX) && name.ends_with(".tmp") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }

    /// 单线程跑一种模式,返回 MB/s(顺序)或 IOPS(随机);读写失败返回 None
    fn single(
        h: HANDLE,
        pattern: Pattern,
        size: u64,
        duration: Duration,
        cancel: &CancelToken,
    ) -> Option<f64> {
        let block = match pattern {
            Pattern::SeqRead | Pattern::SeqWrite => SEQ_BLOCK,
            _ => RND_BLOCK,
        };
        let mut buf = AlignedBuf::new(block, 7)?;
        let mut rng = XorShift(0xA5A5_5A5A_1234_5678);
        let slots = size / block as u64;
        let mut i = 0u64;
        let mut ok = true;
        let (ops, secs) = run_until(duration, cancel, || {
            let offset = match pattern {
                Pattern::SeqRead | Pattern::SeqWrite => (i % slots) * block as u64,
                _ => (rng.next() % slots) * block as u64,
            };
            i += 1;
            ok &= match pattern {
                Pattern::SeqRead | Pattern::RndRead => read_at(h, &mut buf, offset),
                Pattern::SeqWrite | Pattern::RndWrite => write_at(h, &buf, offset),
            };
            1.0
        })
        .ok()?;
        if !ok {
            return None;
        }
        Some(match pattern {
            Pattern::SeqRead | Pattern::SeqWrite => ops * block as f64 / secs / 1e6,
            _ => ops / secs,
        })
    }

    /// 多线程随机 4K,每个线程自己开一个句柄;返回总 IOPS
    fn multi(
        path: &Path,
        pattern: Pattern,
        size: u64,
        threads: usize,
        duration: Duration,
        cancel: &CancelToken,
    ) -> Option<f64> {
        let ops = AtomicU64::new(0);
        let errors = AtomicU64::new(0);
        let start = Instant::now();
        let deadline = start + duration;
        std::thread::scope(|s| {
            for t in 0..threads {
                let (ops, errors) = (&ops, &errors);
                s.spawn(move || {
                    let Ok(h) = open(path, false) else {
                        errors.fetch_add(1, Ordering::Relaxed);
                        return;
                    };
                    let Some(mut buf) = AlignedBuf::new(RND_BLOCK, t as u64 + 11) else {
                        errors.fetch_add(1, Ordering::Relaxed);
                        unsafe {
                            let _ = CloseHandle(h);
                        }
                        return;
                    };
                    let mut rng = XorShift(0x1234_5678_9ABC_DEF1 ^ (t as u64 * 0x9E37));
                    let slots = size / RND_BLOCK as u64;
                    let mut n = 0u64;
                    while Instant::now() < deadline && !cancel.is_cancelled() {
                        let offset = (rng.next() % slots) * RND_BLOCK as u64;
                        let ok = match pattern {
                            Pattern::RndWrite | Pattern::SeqWrite => write_at(h, &buf, offset),
                            _ => read_at(h, &mut buf, offset),
                        };
                        if !ok {
                            errors.fetch_add(1, Ordering::Relaxed);
                            break;
                        }
                        n += 1;
                    }
                    unsafe {
                        let _ = CloseHandle(h);
                    }
                    ops.fetch_add(n, Ordering::Relaxed);
                });
            }
        });
        if errors.load(Ordering::Relaxed) > 0 {
            return None;
        }
        Some(ops.load(Ordering::Relaxed) as f64 / start.elapsed().as_secs_f64())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::runner::Reporter;
    use std::time::Duration;

    /// 跑到一半取消,测试文件必须被删掉
    #[test]
    fn 取消后不留测试文件() {
        let dir = std::env::temp_dir().join(format!("furnace-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let opts = BenchOptions {
            categories: vec![Category::Disk],
            disk_dir: Some(dir.clone()),
            disk_size_mb: 64,
            gpu_index: None,
            quick: true,
        };
        let cancel = CancelToken::new();
        let c2 = cancel.clone();
        let stopper = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(800));
            c2.cancel();
        });
        let mut sink = |_| {};
        let mut rep = Reporter::for_test(&mut sink);
        let r = run(&opts, Timing::for_options(&opts), &cancel, &mut rep);
        stopper.join().unwrap();
        assert!(r.is_err(), "应该是被取消");
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
        assert!(left.is_empty(), "残留文件:{left:?}");
        std::fs::remove_dir(&dir).unwrap();
    }
}
