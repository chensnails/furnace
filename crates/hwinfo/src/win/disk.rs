//! 硬盘:`ROOT\Microsoft\Windows\Storage` 的 `MSFT_PhysicalDisk`,再用 `MSFT_Partition`
//! 查出每块盘上有哪些盘符。不取序列号。

use super::device::Device;
use super::{SectionResult, ata, nvme, util};
use crate::{Disk, PartitionSpace, parse};
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PhysicalDisk {
    device_id: Option<String>,
    friendly_name: Option<String>,
    model: Option<String>,
    size: Option<u64>,
    media_type: Option<u16>,
    bus_type: Option<u16>,
    health_status: Option<u16>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Partition {
    disk_number: Option<u32>,
    // WMI 的 char16,wmi crate 转成单字符字符串;没盘符的分区是 NUL 字符
    drive_letter: Option<String>,
}

/// 只读取每块盘 SMART 里的当前温度，供 30 秒级遥测使用。
/// 不取分区、序列号和健康详情；休眠的 SATA 盘仍由 ATA 直通的超时逻辑跳过。
pub fn sample_temperatures() -> Vec<(String, u8)> {
    let Ok(con) = util::wmi("ROOT\\Microsoft\\Windows\\Storage") else {
        return Vec::new();
    };
    let rows: Vec<PhysicalDisk> = util::query(
        &con,
        "SELECT DeviceId, MediaType, BusType FROM MSFT_PhysicalDisk",
    )
    .unwrap_or_default();
    let mut result = Vec::new();
    for row in rows {
        let Some(number) = row
            .device_id
            .as_deref()
            .and_then(|d| d.trim().parse::<u32>().ok())
        else {
            continue;
        };
        let bus = parse::disk_bus(row.bus_type);
        let media = parse::disk_media(row.media_type, row.bus_type);
        let health = match bus {
            Some("NVMe") => Device::physical_drive(number).and_then(|dev| nvme::health(&dev)),
            Some("SATA") | Some("ATA") | Some("RAID")
                if media == Some("SSD") || media == Some("HDD") =>
            {
                Device::physical_drive_rw(number)
                    .and_then(|dev| ata::health(&dev, media == Some("SSD")))
            }
            _ => None,
        };
        if let Some(temp) = health.and_then(|h| h.temperature_celsius) {
            result.push((format!("Disk {number}"), temp));
        }
    }
    result
}

pub fn collect() -> SectionResult<Vec<Disk>> {
    let con = util::wmi("ROOT\\Microsoft\\Windows\\Storage")?;
    let rows: Vec<PhysicalDisk> = util::query(
        &con,
        "SELECT DeviceId, FriendlyName, Model, Size, MediaType, BusType, HealthStatus \
         FROM MSFT_PhysicalDisk",
    )?;
    // 盘符查不到只是少了这一栏
    let partitions: Vec<Partition> =
        util::query(&con, "SELECT DiskNumber, DriveLetter FROM MSFT_Partition").unwrap_or_default();

    let mut disks: Vec<(Option<u32>, Disk)> = rows
        .into_iter()
        .map(|r| {
            let number = r.device_id.as_deref().and_then(|d| d.trim().parse().ok());
            let mut letters: Vec<String> = partitions
                .iter()
                .filter(|p| number.is_some() && p.disk_number == number)
                .filter_map(|p| p.drive_letter.as_deref().and_then(|s| s.chars().next()))
                .filter(char::is_ascii_alphabetic)
                .map(|c| format!("{}:", c.to_ascii_uppercase()))
                .collect();
            letters.sort();
            let media = parse::disk_media(r.media_type, r.bus_type);
            let bus = parse::disk_bus(r.bus_type);
            // NVMe 日志页不需要额外权限;SATA SSD 和机械盘的 SMART 需要管理员权限。
            // ATA 直通带 DRDY_REQUIRED + 2 秒超时,休眠盘直接跳过,不会被查询唤醒。
            let health_detail = number.and_then(|n| match bus {
                Some("NVMe") => Device::physical_drive(n).and_then(|dev| nvme::health(&dev)),
                Some("SATA") | Some("ATA") | Some("RAID")
                    if media == Some("SSD") || media == Some("HDD") =>
                {
                    Device::physical_drive_rw(n)
                        .and_then(|dev| ata::health(&dev, media == Some("SSD")))
                }
                _ => None,
            });
            let partitions = letters
                .iter()
                .filter_map(|l| {
                    let (free, total) = util::disk_space(Path::new(&format!("{l}\\")))?;
                    Some(PartitionSpace {
                        letter: l.clone(),
                        total_bytes: total,
                        free_bytes: free,
                    })
                })
                .collect();
            let disk = Disk {
                model: parse::clean_opt(r.friendly_name).or_else(|| parse::clean_opt(r.model)),
                size_bytes: r.size.filter(|&s| s > 0),
                media: media.map(Into::into),
                bus: bus.map(Into::into),
                health: parse::disk_health(r.health_status).map(Into::into),
                letters,
                partitions,
                health_detail,
            };
            (number, disk)
        })
        .collect();
    // 按磁盘编号排,系统盘通常是 0 号
    disks.sort_by_key(|(n, _)| n.unwrap_or(u32::MAX));
    Ok(disks.into_iter().map(|(_, d)| d).collect())
}
