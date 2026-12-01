//! 系统:注册表 `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion` + `GetNativeSystemInfo`。

use super::{SectionResult, util};
use crate::{Os, parse};
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::SystemInformation::{
    GetNativeSystemInfo, PROCESSOR_ARCHITECTURE_AMD64, PROCESSOR_ARCHITECTURE_ARM64,
    PROCESSOR_ARCHITECTURE_INTEL, SYSTEM_INFO,
};
use windows::Win32::System::Time::{
    FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
};

const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";

pub fn collect() -> SectionResult<Os> {
    let build_number: Option<u32> =
        util::reg_string(KEY, "CurrentBuild").and_then(|b| b.trim().parse().ok());
    let ubr = util::reg_dword(KEY, "UBR");
    let product = util::reg_string(KEY, "ProductName");
    if product.is_none() && build_number.is_none() {
        return Err("注册表里读不到系统版本".into());
    }

    let build = build_number.map(|b| match ubr {
        Some(u) => format!("{b}.{u}"),
        None => b.to_string(),
    });

    let mut info = SYSTEM_INFO::default();
    unsafe { GetNativeSystemInfo(&mut info) };
    let arch = match unsafe { info.Anonymous.Anonymous.wProcessorArchitecture } {
        PROCESSOR_ARCHITECTURE_AMD64 => Some("64 位"),
        PROCESSOR_ARCHITECTURE_ARM64 => Some("ARM64"),
        PROCESSOR_ARCHITECTURE_INTEL => Some("32 位"),
        _ => None,
    };

    Ok(Os {
        name: product.map(|p| parse::os_name(&p, build_number)),
        display_version: util::reg_string(KEY, "DisplayVersion")
            .or_else(|| util::reg_string(KEY, "ReleaseId"))
            .and_then(|v| parse::clean(&v)),
        build,
        // 注册表里是 UTC 的 Unix 秒,按安装那天的本地时区取日期(东八区 0~8 点装的不会早一天)
        install_date: util::reg_dword(KEY, "InstallDate")
            .filter(|&t| t > 0)
            .map(u64::from)
            .map(|t| parse::unix_to_local_date(t, local_offset_secs(t).unwrap_or(0))),
        arch: arch.map(Into::into),
        hostname: std::env::var("COMPUTERNAME")
            .ok()
            .and_then(|name| parse::clean_opt(Some(name))),
    })
}

/// 某个 Unix 时刻本地时间比 UTC 快多少秒(按当前时区规则,含夏令时)。
fn local_offset_secs(unix: u64) -> Option<i64> {
    // FILETIME 从 1601-01-01 起算,单位 100 纳秒
    const EPOCH_DIFF_SECS: u64 = 11_644_473_600;
    const TICKS_PER_SEC: u64 = 10_000_000;
    let ticks = (unix + EPOCH_DIFF_SECS) * TICKS_PER_SEC;
    let utc_ft = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    let mut local_ft = FILETIME::default();
    unsafe {
        FileTimeToSystemTime(&utc_ft, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).ok()?;
        SystemTimeToFileTime(&local, &mut local_ft).ok()?;
    }
    let local_ticks =
        (u64::from(local_ft.dwHighDateTime) << 32) | u64::from(local_ft.dwLowDateTime);
    Some((local_ticks as i64 - ticks as i64) / TICKS_PER_SEC as i64)
}
