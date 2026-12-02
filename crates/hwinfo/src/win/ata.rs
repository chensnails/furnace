//! SATA SSD / 机械盘的 SMART 属性查询。
//!
//! `IOCTL_ATA_PASS_THROUGH` 发一条只读的 SMART READ DATA(0xB5)命令,
//! 需要管理员权限;打不开设备或命令失败就静默跳过,不影响其它硬件采集。
//!
//! 休眠盘:`ATA_FLAGS_DRDY_REQUIRED` 要求设备处于就绪态才发命令,
//! 配合 2 秒超时,休眠/未就绪的机械盘会直接失败,不会被这条查询唤醒。

use super::device::Device;
use crate::{DiskHealth, parse};
use std::mem::size_of;
use windows::Win32::Storage::IscsiDisc::{
    ATA_FLAGS_DATA_IN, ATA_FLAGS_DRDY_REQUIRED, ATA_FLAGS_NO_MULTIPLE, ATA_PASS_THROUGH_EX,
    IOCTL_ATA_PASS_THROUGH,
};

/// 直通头 + 512 字节 SMART 数据,一次 IOCTL 拿回来
#[repr(C)]
struct PassThrough {
    header: ATA_PASS_THROUGH_EX,
    data: [u8; 512],
}

/// 读 SMART 属性表;解析不出认识的属性返回 `None`
pub fn health(dev: &Device, is_ssd: bool) -> Option<DiskHealth> {
    let mut buf = Box::new(PassThrough {
        header: ATA_PASS_THROUGH_EX {
            Length: size_of::<ATA_PASS_THROUGH_EX>() as u16,
            AtaFlags: (ATA_FLAGS_DATA_IN | ATA_FLAGS_DRDY_REQUIRED | ATA_FLAGS_NO_MULTIPLE) as u16,
            DataTransferLength: 512,
            TimeOutValue: 2,
            DataBufferOffset: size_of::<ATA_PASS_THROUGH_EX>(),
            ..Default::default()
        },
        data: [0; 512],
    });
    {
        let task = &mut buf.header.CurrentTaskFile;
        task[1] = 0xD0; // Features:SMART READ DATA 子命令
        task[2] = 0x01; // Sector Count:读取 1 页(512 字节)
        task[6] = 0xA0; // Device:主盘,LBA 位忽略
        task[7] = 0xB5; // Command:SMART READ DATA
    }
    let size = size_of::<PassThrough>() as u32;
    let ptr: *mut PassThrough = &mut *buf;
    let returned = unsafe {
        dev.ioctl(
            IOCTL_ATA_PASS_THROUGH,
            Some((ptr.cast_const().cast(), size)),
            (ptr.cast(), size),
        )
    }?;
    if returned as usize != size as usize {
        return None;
    }
    // 错误位:命令没执行完时的返回状态不可信
    if buf.header.CurrentTaskFile[0] & 0x01 != 0 || buf.header.CurrentTaskFile[7] & 0x01 != 0 {
        return None;
    }
    parse::ata_health(&buf.data, is_ssd)
}
