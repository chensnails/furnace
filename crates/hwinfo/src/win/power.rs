//! 电池:`Win32_Battery` 判断有没有电池,容量从 `ROOT\WMI` 的
//! `BatteryStaticData`(设计容量)和 `BatteryFullChargedCapacity`(当前满充)读,单位 mWh。

use super::{SectionResult, util};
use crate::{Battery, parse};
use serde::Deserialize;
use wmi::WMIConnection;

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
    let design = capacity(
        wmi.as_ref(),
        "SELECT DesignedCapacity FROM BatteryStaticData",
        |r: StaticData| r.designed_capacity,
    );
    let full = capacity(
        wmi.as_ref(),
        "SELECT FullChargedCapacity FROM BatteryFullChargedCapacity",
        |r: FullCharged| r.full_charged_capacity,
    );

    Ok(Some(Battery {
        name: parse::clean_opt(first.name),
        design_mwh: design,
        full_mwh: full,
        wear_percent: design
            .zip(full)
            .and_then(|(d, f)| parse::battery_wear(d, f)),
    }))
}

/// 查第一块电池的某个容量值(mWh);连不上、查不到、为 0 都当未知。
fn capacity<T: serde::de::DeserializeOwned>(
    con: Option<&WMIConnection>,
    wql: &str,
    field: impl Fn(T) -> Option<u32>,
) -> Option<u32> {
    util::query::<T>(con?, wql)
        .ok()?
        .into_iter()
        .next()
        .and_then(field)
        .filter(|&v| v > 0)
}
