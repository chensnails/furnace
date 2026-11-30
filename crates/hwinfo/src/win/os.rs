//! 系统:注册表 `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion` + `GetNativeSystemInfo`。

use super::{SectionResult, util};
use crate::{Os, parse};
use windows::Win32::System::SystemInformation::{
    GetNativeSystemInfo, PROCESSOR_ARCHITECTURE_AMD64, PROCESSOR_ARCHITECTURE_ARM64,
    PROCESSOR_ARCHITECTURE_INTEL, SYSTEM_INFO,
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
        install_date: util::reg_dword(KEY, "InstallDate")
            .filter(|&t| t > 0)
            .map(|t| parse::unix_to_date(u64::from(t))),
        arch: arch.map(Into::into),
    })
}
