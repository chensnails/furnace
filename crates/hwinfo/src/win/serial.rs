use serde::Deserialize;

use super::{SectionResult, spawn, take, util};
use crate::{DeviceSerial, SerialInfo, parse};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SystemEnclosure {
    manufacturer: Option<String>,
    model: Option<String>,
    serial_number: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct BaseBoard {
    manufacturer: Option<String>,
    product: Option<String>,
    serial_number: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Bios {
    manufacturer: Option<String>,
    serial_number: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PhysicalDisk {
    friendly_name: Option<String>,
    model: Option<String>,
    serial_number: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PhysicalMemory {
    device_locator: Option<String>,
    bank_label: Option<String>,
    part_number: Option<String>,
    serial_number: Option<String>,
}

pub fn collect() -> SerialInfo {
    let start = Instant::now();
    let deadline = start + TIMEOUT;
    let mut info = SerialInfo {
        collected_at: util::local_time_text(),
        ..Default::default()
    };
    let mut errors = Vec::new();

    let computer = spawn(collect_computer);
    let motherboard = spawn(collect_motherboard);
    let bios = spawn(collect_bios);
    let disks = spawn(collect_disks);
    let memory = spawn(collect_memory);
    let displays = spawn(super::display::collect_serials);

    info.computer = take("整机序列号", computer, deadline, &mut errors).flatten();
    info.motherboard = take("主板序列号", motherboard, deadline, &mut errors).flatten();
    info.bios = take("BIOS 序列号", bios, deadline, &mut errors).flatten();
    info.disks = take("硬盘序列号", disks, deadline, &mut errors).unwrap_or_default();
    info.memory = take("内存序列号", memory, deadline, &mut errors).unwrap_or_default();
    info.displays = take("显示器序列号", displays, deadline, &mut errors).unwrap_or_default();
    info.errors = errors;
    info.elapsed_ms = start.elapsed().as_millis() as u64;
    info
}

fn collect_computer() -> SectionResult<Option<DeviceSerial>> {
    let con = util::wmi("ROOT\\CIMV2")?;
    let rows: Vec<SystemEnclosure> = util::query(
        &con,
        "SELECT Manufacturer, Model, SerialNumber FROM Win32_SystemEnclosure",
    )?;
    Ok(rows.into_iter().next().map(|row| DeviceSerial {
        name: join_name(row.manufacturer, row.model),
        serial: row.serial_number.as_deref().and_then(parse::clean_serial),
    }))
}

fn collect_motherboard() -> SectionResult<Option<DeviceSerial>> {
    let con = util::wmi("ROOT\\CIMV2")?;
    let rows: Vec<BaseBoard> = util::query(
        &con,
        "SELECT Manufacturer, Product, SerialNumber FROM Win32_BaseBoard",
    )?;
    Ok(rows.into_iter().next().map(|row| DeviceSerial {
        name: join_name(row.manufacturer, row.product),
        serial: row.serial_number.as_deref().and_then(parse::clean_serial),
    }))
}

fn collect_bios() -> SectionResult<Option<DeviceSerial>> {
    let con = util::wmi("ROOT\\CIMV2")?;
    let rows: Vec<Bios> = util::query(&con, "SELECT Manufacturer, SerialNumber FROM Win32_BIOS")?;
    Ok(rows.into_iter().next().map(|row| DeviceSerial {
        name: parse::clean_opt(row.manufacturer),
        serial: row.serial_number.as_deref().and_then(parse::clean_serial),
    }))
}

fn collect_disks() -> SectionResult<Vec<DeviceSerial>> {
    let con = util::wmi("ROOT\\Microsoft\\Windows\\Storage")?;
    let rows: Vec<PhysicalDisk> = util::query(
        &con,
        "SELECT FriendlyName, Model, SerialNumber FROM MSFT_PhysicalDisk",
    )?;
    Ok(rows
        .into_iter()
        .map(|row| DeviceSerial {
            name: parse::clean_opt(row.friendly_name).or_else(|| parse::clean_opt(row.model)),
            serial: row.serial_number.as_deref().and_then(parse::clean_serial),
        })
        .collect())
}

fn collect_memory() -> SectionResult<Vec<DeviceSerial>> {
    let con = util::wmi("ROOT\\CIMV2")?;
    let rows: Vec<PhysicalMemory> = util::query(
        &con,
        "SELECT DeviceLocator, BankLabel, PartNumber, SerialNumber FROM Win32_PhysicalMemory",
    )?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let slot = join_name(row.bank_label, row.device_locator);
            let part = parse::clean_opt(row.part_number);
            let name = match (slot, part) {
                (Some(slot), Some(part)) => Some(format!("{slot} · {part}")),
                (slot, part) => slot.or(part),
            };
            DeviceSerial {
                name,
                serial: row.serial_number.as_deref().and_then(parse::clean_serial),
            }
        })
        .collect())
}

fn join_name(first: Option<String>, second: Option<String>) -> Option<String> {
    match (
        first.as_deref().and_then(parse::clean),
        second.as_deref().and_then(parse::clean),
    ) {
        (Some(first), Some(second)) => Some(format!("{first} {second}")),
        (first, second) => first.or(second),
    }
}
