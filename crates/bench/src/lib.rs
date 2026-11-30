//! 跑分与计分。
//!
//! 四大项:CPU、内存、硬盘、显卡。每个子项先预热,再跑 3 轮取中位数;随时可取消,
//! 取消在 1 秒内生效。计分规则见 `docs/scoring.md`。

mod affinity;
pub mod cpu;
pub mod disk;
pub mod gpu;
pub mod memory;
mod model;
pub mod precheck;
mod runner;
pub mod score;

pub use model::*;
pub use runner::{Cancelled, run};

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// 取消标记。界面点"取消"或命令行按 Ctrl+C 时置位,各项测试在循环里检查。
#[derive(Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
    /// 取消了就返回 `Err(Cancelled)`,方便在循环里用 `?`。
    pub fn check(&self) -> Result<(), Cancelled> {
        if self.is_cancelled() {
            Err(Cancelled)
        } else {
            Ok(())
        }
    }
}
