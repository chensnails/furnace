//! 电池:`Win32_Battery` 判断有没有电池,容量从 `ROOT\WMI` 的
//! `BatteryStaticData`(设计容量)和 `BatteryFullChargedCapacity`(当前满充)读,单位 mWh。
//! 充放电状态与功率从 `CallNtPowerInformation(SystemBatteryState)` 读:`Rate` 单位 mW,
//! 方向由 `Charging` / `Discharging` 判断(Rate 本身是无符号的)。

use super::{SectionResult, util};
use crate::{Battery, parse};
use serde::Deserialize;
use windows::Win32::System::Power::{
    CallNtPowerInformation, SYSTEM_BATTERY_STATE, SystemBatteryState,
};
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

    // 功率读不到只是这三项未知,电池本身和容量照常显示
    let power = power_state();

    Ok(Some(Battery {
        name: parse::clean_opt(first.name),
        design_mwh: design,
        full_mwh: full,
        wear_percent: design
            .zip(full)
            .and_then(|(d, f)| parse::battery_wear(d, f)),
        state: power.as_ref().map(|p| p.state.clone()),
        charge_power_w: power.as_ref().and_then(|p| p.charge),
        discharge_power_w: power.as_ref().and_then(|p| p.discharge),
    }))
}

#[derive(Clone, Debug, PartialEq)]
pub struct PowerReading {
    pub state: String,
    /// 电量百分比 0~100
    pub charge_percent: Option<f32>,
    /// 充电功率(W),只有充电中才有值
    pub charge: Option<f64>,
    /// 放电功率(W),只有放电中才有值
    pub discharge: Option<f64>,
}

/// 读当前充放电状态与功率。没有电池或系统 API 失败返回 None。
pub fn power_state() -> Option<PowerReading> {
    let mut raw = SYSTEM_BATTERY_STATE::default();
    let status = unsafe {
        CallNtPowerInformation(
            SystemBatteryState,
            None,
            0,
            Some(&mut raw as *mut SYSTEM_BATTERY_STATE as *mut std::ffi::c_void),
            std::mem::size_of::<SYSTEM_BATTERY_STATE>() as u32,
        )
    };
    if status.0 != 0 || !raw.BatteryPresent {
        return None;
    }
    Some(power_reading(
        raw.Charging,
        raw.Discharging,
        raw.Rate,
        raw.MaxCapacity,
        raw.RemainingCapacity,
    ))
}

/// 纯逻辑部分单独拆出来,方便用假数据验证 mW→W 和方向判断。
fn power_reading(
    charging: bool,
    discharging: bool,
    rate_mw: u32,
    max_capacity: u32,
    remaining_capacity: u32,
) -> PowerReading {
    let watts = (rate_mw > 0).then(|| f64::from(rate_mw) / 1000.0);
    let charge_percent = (max_capacity > 0).then(|| {
        (remaining_capacity as f64 / max_capacity as f64 * 100.0).clamp(0.0, 100.0) as f32
    });
    if charging {
        PowerReading {
            state: "charging".into(),
            charge_percent,
            charge: watts,
            discharge: None,
        }
    } else if discharging {
        PowerReading {
            state: "discharging".into(),
            charge_percent,
            charge: None,
            discharge: watts,
        }
    } else {
        PowerReading {
            state: "idle".into(),
            charge_percent,
            charge: None,
            discharge: None,
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 系统电源接口调用不崩溃() {
        // 台式机没电池时返回 None,笔记本上应该能读到状态;两种结果都合法
        let _ = power_state();
    }

    #[test]
    fn 充电功率按方向归档() {
        assert_eq!(
            power_reading(true, false, 45_000, 100, 80),
            PowerReading {
                state: "charging".into(),
                charge_percent: Some(80.0),
                charge: Some(45.0),
                discharge: None,
            }
        );
    }

    #[test]
    fn 放电功率按方向归档() {
        assert_eq!(
            power_reading(false, true, 12_500, 100, 55),
            PowerReading {
                state: "discharging".into(),
                charge_percent: Some(55.0),
                charge: None,
                discharge: Some(12.5),
            }
        );
    }

    #[test]
    fn 未充放电时功率是未知不是零() {
        let idle = power_reading(false, false, 0, 100, 100);
        assert_eq!(idle.state, "idle");
        assert_eq!(idle.charge, None);
        assert_eq!(idle.discharge, None);
        // 系统偶尔会报一个残留速率,没有方向时不猜
        let unknown = power_reading(false, false, 3_000, 100, 100);
        assert_eq!(unknown.charge, None);
        assert_eq!(unknown.discharge, None);
    }
}
