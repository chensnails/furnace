//! Windows 采集实现。每一项一个线程并行跑,各自初始化 COM / 打开 WMI 连接,互不影响。

mod board;
mod cpu;
mod devices;
mod disk;
mod display;
mod gpu;
mod memory;
mod os;
mod power;
mod util;

use crate::{CollectError, HardwareInfo};
use std::time::Instant;

pub use util::local_time_text;

type SectionResult<T> = Result<T, String>;

pub fn collect() -> HardwareInfo {
    let start = Instant::now();
    let mut info = HardwareInfo {
        collected_at: util::local_time_text(),
        ..Default::default()
    };
    let mut errors: Vec<CollectError> = Vec::new();

    std::thread::scope(|s| {
        let cpu = s.spawn(cpu::collect);
        let board = s.spawn(board::collect);
        let memory = s.spawn(memory::collect);
        let gpus = s.spawn(gpu::collect);
        let disks = s.spawn(disk::collect);
        let displays = s.spawn(display::collect);
        let os = s.spawn(os::collect);
        let battery = s.spawn(power::collect_battery);
        let computer = s.spawn(devices::collect_computer);
        let network = s.spawn(devices::collect_network);
        let audio = s.spawn(devices::collect_audio);

        info.cpu = take("处理器", cpu.join(), &mut errors);
        info.motherboard = take("主板", board.join(), &mut errors);
        info.memory = take("内存", memory.join(), &mut errors);
        info.gpus = take("显卡", gpus.join(), &mut errors).unwrap_or_default();
        info.disks = take("硬盘", disks.join(), &mut errors).unwrap_or_default();
        info.displays = take("显示器", displays.join(), &mut errors).unwrap_or_default();
        info.os = take("系统", os.join(), &mut errors);
        // 电池:Ok(None) 是台式机没电池,不算错误
        info.battery = take("电池", battery.join(), &mut errors).flatten();
        // 组装机没有整机型号,Ok(None) 不算错误
        info.computer = take("整机", computer.join(), &mut errors).flatten();
        info.network = take("网卡", network.join(), &mut errors).unwrap_or_default();
        info.audio = take("声卡", audio.join(), &mut errors).unwrap_or_default();
    });

    info.errors = errors;
    info.elapsed_ms = start.elapsed().as_millis() as u64;
    info
}

/// 收一项的结果:采集函数返回错误或者线程 panic 都只记错误,这一项当作未知。
fn take<T>(
    section: &str,
    joined: std::thread::Result<SectionResult<T>>,
    errors: &mut Vec<CollectError>,
) -> Option<T> {
    let message = match joined {
        Ok(Ok(v)) => return Some(v),
        Ok(Err(e)) => e,
        Err(panic) => panic
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| panic.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "采集线程崩溃".into()),
    };
    errors.push(CollectError {
        section: section.into(),
        message,
    });
    None
}
