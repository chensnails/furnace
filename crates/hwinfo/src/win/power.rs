//! 电池:`Win32_Battery` 判断有没有电池,容量从 `ROOT\WMI` 的
//! `BatteryStaticData`(设计容量)和 `BatteryFullChargedCapacity`(当前满充)读,单位 mWh。

use super::{SectionResult, util};
use crate::{Battery, parse};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Win32Battery {
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct StaticData {
    designed_capacity: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FullCharged {
    full_charged_capacity: Option<u32>,
}

/// 没电池(台式机)返回 `Ok(None)`。
pub fn collect_battery() -> SectionResult<Option<Battery>> {
    let con = util::wmi("ROOT\\CIMV2")?;
    let batteries: Vec<Win32Battery> = util::query(&con, "SELECT Name FROM Win32_Battery")?;
    let Some(first) = batteries.into_iter().next() else {
        return Ok(None);
    };

    // 容量读不到只是这两项未知,电池本身还在
    let wmi = util::wmi("ROOT\\WMI").ok();
    let design = wmi
        .as_ref()
        .and_then(|c| {
            util::query::<StaticData>(c, "SELECT DesignedCapacity FROM BatteryStaticData").ok()
        })
        .and_then(|rows| rows.into_iter().next())
        .and_then(|r| r.designed_capacity)
        .filter(|&v| v > 0);
    let full = wmi
        .as_ref()
        .and_then(|c| {
            util::query::<FullCharged>(
                c,
                "SELECT FullChargedCapacity FROM BatteryFullChargedCapacity",
            )
            .ok()
        })
        .and_then(|rows| rows.into_iter().next())
        .and_then(|r| r.full_charged_capacity)
        .filter(|&v| v > 0);

    Ok(Some(Battery {
        name: parse::clean_opt(first.name),
        design_mwh: design,
        full_mwh: full,
        wear_percent: design
            .zip(full)
            .and_then(|(d, f)| parse::battery_wear(d, f)),
    }))
}
