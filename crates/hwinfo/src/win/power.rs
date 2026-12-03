//! 电池:`Win32_Battery` 判断有没有电池,容量从 `ROOT\WMI` 的
//! `BatteryStaticData`(设计容量)和 `BatteryFullChargedCapacity`(当前满充)读,单位 mWh。
//! 充放电状态从 `CallNtPowerInformation(SystemBatteryState)` 读,`Rate`(mW)只作兜底:
//! 部分机型它长期为 0 或明显偏离实际,优先用 `ROOT\WMI` 的 `BatteryStatus`
//! 电压(mV)×电流(mA)算出的电池端功率,方向仍由 Charging / Discharging 决定。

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

/// `ROOT\WMI` 的电池端电压/电流。电流在部分驱动里是有符号的(负=放电),这里只取绝对值。
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct BatteryStatusRow {
    battery_voltage: Option<u32>,
    battery_current: Option<i64>,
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
        battery_terminal_power(),
    ))
}

/// 从电池端电压(mV)×电流(mA)算功率(W),比 `SystemBatteryState.Rate` 可靠。
/// 读不到、为 0 或明显超出笔记本量程时返回 None,让调用方回退到 Rate。
fn battery_terminal_power() -> Option<f64> {
    let con = util::wmi("ROOT\\WMI").ok()?;
    let rows: Vec<BatteryStatusRow> = util::query(
        &con,
        "SELECT BatteryVoltage, BatteryCurrent FROM BatteryStatus",
    )
    .ok()?;
    let first = rows.first()?;
    terminal_watts(first.battery_voltage, first.battery_current)
}

fn terminal_watts(voltage: Option<u32>, current: Option<i64>) -> Option<f64> {
    let voltage = voltage.filter(|&value| value > 0)?;
    let current = current
        .filter(|&value| value != 0 && value.abs() < 1_000_000)?
        .unsigned_abs();
    let watts = f64::from(voltage) * current as f64 / 1_000_000.0;
    (watts > 0.0 && watts <= 500.0).then_some(watts)
}

/// 纯逻辑部分单独拆出来,方便用假数据验证 mW→W 和方向判断。
fn power_reading(
    charging: bool,
    discharging: bool,
    rate_mw: u32,
    max_capacity: u32,
    remaining_capacity: u32,
    terminal_w: Option<f64>,
) -> PowerReading {
    // 终端功率优先;Rate 有可能是 0 或残留值,只在合理区间内才用
    let rate_w = (rate_mw > 0 && rate_mw <= 500_000).then(|| f64::from(rate_mw) / 1000.0);
    let watts = terminal_w.or(rate_w);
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
            power_reading(true, false, 45_000, 100, 80, None),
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
            power_reading(false, true, 12_500, 100, 55, None),
            PowerReading {
                state: "discharging".into(),
                charge_percent: Some(55.0),
                charge: None,
                discharge: Some(12.5),
            }
        );
    }

    #[test]
    fn 电池端功率优先于系统速率() {
        let reading = power_reading(false, true, 12_500, 100, 55, Some(18.75));
        assert_eq!(reading.discharge, Some(18.75));
        assert_eq!(reading.charge, None);
        let reading = power_reading(true, false, 45_000, 100, 80, Some(62.5));
        assert_eq!(reading.charge, Some(62.5));
    }

    #[test]
    fn 异常系统速率不当作功率() {
        assert_eq!(power_reading(false, true, 0, 100, 55, None).discharge, None);
        assert_eq!(
            power_reading(false, true, 900_000, 100, 55, None).discharge,
            None
        );
    }

    #[test]
    fn 电压电流算出电池端功率() {
        // 电流符号在驱动间不统一,只取绝对值;11.4V × 1.8A = 20.52W
        assert_eq!(terminal_watts(Some(11_400), Some(-1_800)), Some(20.52));
        assert_eq!(terminal_watts(Some(11_400), Some(1_800)), Some(20.52));
        assert_eq!(terminal_watts(None, Some(1_800)), None);
        assert_eq!(terminal_watts(Some(0), Some(1_800)), None);
        assert_eq!(terminal_watts(Some(11_400), Some(0)), None);
        assert_eq!(terminal_watts(Some(11_400), Some(i64::MAX)), None);
    }

    #[test]
    fn 未充放电时功率是未知不是零() {
        let idle = power_reading(false, false, 0, 100, 100, None);
        assert_eq!(idle.state, "idle");
        assert_eq!(idle.charge, None);
        assert_eq!(idle.discharge, None);
        // 系统偶尔会报一个残留速率,没有方向时不猜
        let unknown = power_reading(false, false, 3_000, 100, 100, None);
        assert_eq!(unknown.charge, None);
        assert_eq!(unknown.discharge, None);
    }
}
