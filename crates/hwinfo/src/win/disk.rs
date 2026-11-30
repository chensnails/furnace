//! 硬盘:`ROOT\Microsoft\Windows\Storage` 的 `MSFT_PhysicalDisk`。不取序列号。

use super::{SectionResult, util};
use crate::{Disk, parse};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PhysicalDisk {
    friendly_name: Option<String>,
    model: Option<String>,
    size: Option<u64>,
    media_type: Option<u16>,
    bus_type: Option<u16>,
    health_status: Option<u16>,
}

pub fn collect() -> SectionResult<Vec<Disk>> {
    let con = util::wmi("ROOT\\Microsoft\\Windows\\Storage")?;
    let rows: Vec<PhysicalDisk> = util::query(
        &con,
        "SELECT FriendlyName, Model, Size, MediaType, BusType, HealthStatus FROM MSFT_PhysicalDisk",
    )?;
    Ok(rows
        .into_iter()
        .map(|r| Disk {
            model: parse::clean_opt(r.friendly_name).or_else(|| parse::clean_opt(r.model)),
            size_bytes: r.size.filter(|&s| s > 0),
            media: parse::disk_media(r.media_type, r.bus_type).map(Into::into),
            bus: parse::disk_bus(r.bus_type).map(Into::into),
            health: parse::disk_health(r.health_status).map(Into::into),
        })
        .collect())
}
