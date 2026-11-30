//! 显卡:DXGI 为主(名称、厂商、专用显存),`Win32_VideoController` 按名称补驱动版本和日期。
//! `AdapterRAM` 是 32 位的,超过 4GB 会错,所以显存只认 DXGI 的 `DedicatedVideoMemory`。

use super::{SectionResult, util};
use crate::{Gpu, parse};
use serde::Deserialize;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct VideoController {
    name: Option<String>,
    driver_version: Option<String>,
    driver_date: Option<String>,
}

pub fn collect() -> SectionResult<Vec<Gpu>> {
    let factory: IDXGIFactory1 =
        unsafe { CreateDXGIFactory1() }.map_err(|e| format!("创建 DXGI 工厂失败:{e}"))?;

    // 驱动信息读不到不影响显卡本身
    let controllers: Vec<VideoController> = util::wmi("ROOT\\CIMV2")
        .and_then(|con| {
            util::query(
                &con,
                "SELECT Name, DriverVersion, DriverDate FROM Win32_VideoController",
            )
        })
        .unwrap_or_default();

    let mut gpus = Vec::new();
    // (厂商, 设备, 子系统, 修订) → 已列出几块
    let mut seen: Vec<((u32, u32, u32, u32), usize)> = Vec::new();
    for i in 0.. {
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(i) }) else {
            break;
        };
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };
        let name = util::wide(&desc.Description);
        let software = desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0;
        if !parse::is_real_gpu(&name, software) {
            continue;
        }
        let name = parse::clean(&name);
        // 虚拟显示器驱动(模拟器、远程桌面的 IDD)会让同一块卡以不同 LUID 再出现一次。
        // 同型号的卡最多列 WMI 里实际有几块,两块一样的独显仍会都列出来。
        let identity = (desc.VendorId, desc.DeviceId, desc.SubSysId, desc.Revision);
        let physical = name.as_deref().map_or(1, |n| {
            controllers
                .iter()
                .filter(|c| {
                    c.name
                        .as_deref()
                        .and_then(parse::clean)
                        .is_some_and(|cn| cn.eq_ignore_ascii_case(n))
                })
                .count()
                .max(1)
        });
        match seen.iter_mut().find(|(id, _)| *id == identity) {
            Some((_, listed)) if *listed >= physical => continue,
            Some((_, listed)) => *listed += 1,
            None => seen.push((identity, 1)),
        }

        let vendor = parse::pci_vendor(desc.VendorId).map(String::from);
        let controller = name.as_deref().and_then(|n| {
            controllers.iter().find(|c| {
                c.name
                    .as_deref()
                    .and_then(parse::clean)
                    .is_some_and(|cn| cn.eq_ignore_ascii_case(n))
            })
        });
        let raw_version = controller.and_then(|c| parse::clean_opt(c.driver_version.clone()));
        let driver_version = match (&vendor, &raw_version) {
            (Some(v), Some(raw)) if v == "NVIDIA" => Some(
                parse::nvidia_driver_version(raw)
                    .map(|nv| format!("{nv}({raw})"))
                    .unwrap_or_else(|| raw.clone()),
            ),
            _ => raw_version,
        };

        gpus.push(Gpu {
            name,
            vendor,
            vram_bytes: Some(desc.DedicatedVideoMemory as u64).filter(|&v| v > 0),
            driver_version,
            driver_date: controller
                .and_then(|c| c.driver_date.as_deref())
                .and_then(parse::cim_date),
        });
    }
    Ok(gpus)
}
