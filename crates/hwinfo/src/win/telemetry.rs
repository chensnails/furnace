//! 30 秒级遥测用的轻量 Windows 查询：GPU 引擎使用率与温度。
//! 这些值本来就不保证每台机器都能读到，读不到一律返回空/None。

use super::util;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct GpuEngineRow {
    name: Option<String>,
    utilization_percentage: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ThermalZoneRow {
    temperature: Option<u32>,
    high_precision_temperature: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct VideoControllerRow {
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AcpiThermalRow {
    current_temperature: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct OhwSensorRow {
    value: Option<f32>,
}

/// Windows GPU Engine 计数器按 LUID 聚合，返回 (显示名, 使用率 0~100)。
/// 多引擎（3D / Compute / Copy）相加后封顶 100，避免同一张卡重复算成 300%。
pub fn gpu_usage() -> Vec<(String, f32)> {
    let Ok(con) = util::wmi("ROOT\\CIMV2") else {
        return Vec::new();
    };
    let rows: Vec<GpuEngineRow> = util::query(
        &con,
        "SELECT Name, UtilizationPercentage FROM Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine",
    )
    .unwrap_or_default();

    let mut groups: Vec<(String, f64)> = Vec::new();
    for row in rows {
        let name = row.name.unwrap_or_default();
        let luid = luid_of(&name).unwrap_or(name.as_str()).to_string();
        let value = row.utilization_percentage.unwrap_or(0) as f64;
        match groups.iter_mut().find(|(key, _)| key == &luid) {
            Some((_, total)) => *total += value,
            None => groups.push((luid, value)),
        }
    }
    // 计数器分组数（含软件渲染器）和 Win32_VideoController 条数一致时才用真实型号，
    // 否则退回 GPU 序号，避免把型号标错卡。
    let names = adapter_names(&con);
    let use_names = names.len() == groups.len();
    groups
        .into_iter()
        .enumerate()
        .map(|(index, (_, total))| {
            let label = if use_names {
                names[index].clone()
            } else {
                format!("GPU {}", index + 1)
            };
            (label, total.clamp(0.0, 100.0) as f32)
        })
        .collect()
}

/// Win32_VideoController 的型号列表，只用来说明 GPU Engine 计数器属于哪张卡。
fn adapter_names(con: &wmi::WMIConnection) -> Vec<String> {
    let rows: Vec<VideoControllerRow> =
        util::query(con, "SELECT Name FROM Win32_VideoController").unwrap_or_default();
    rows.into_iter()
        .filter_map(|row| row.name)
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .collect()
}

/// 从 `luid_0x00000000_0x0000ADBD_phys_0_eng_0_engtype_3D` 里取 LUID。
fn luid_of(name: &str) -> Option<&str> {
    let start = name.find("luid_")? + 5;
    let rest = &name[start..];
    let end = rest.find("_phys")?;
    Some(&rest[..end])
}

/// CPU / GPU 温度。GPU 没有系统级 API，只有装了 OpenHardwareMonitor / HWiNFO 等
/// 把传感器写进 WMI 时才读得到；没装就返回 None，界面显示「—」。
pub fn temperatures() -> (Option<u8>, Option<u8>) {
    (cpu_temperature(), gpu_temperature())
}

fn gpu_temperature() -> Option<u8> {
    let con = util::wmi("ROOT\\OpenHardwareMonitor").ok()?;
    let rows: Vec<OhwSensorRow> =
        util::query(&con, "SELECT Value FROM Sensor WHERE Name = 'GPU Core'").ok()?;
    rows.into_iter()
        .filter_map(|row| row.value)
        .map(|value| value.round().clamp(0.0, 150.0) as u8)
        .max()
}

/// 读不到温度时返回 None；温标统一换成摄氏度。
pub fn cpu_temperature() -> Option<u8> {
    if let Some(value) = acpi_temperature() {
        return Some(value);
    }
    let con = util::wmi("ROOT\\CIMV2").ok()?;
    let rows: Vec<ThermalZoneRow> = util::query(
        &con,
        "SELECT Temperature, HighPrecisionTemperature FROM Win32_PerfFormattedData_Counters_ThermalZoneInformation",
    )
    .ok()?;
    rows.into_iter()
        .filter_map(|row| {
            let kelvin = row
                .high_precision_temperature
                .map(|v| v as f64 / 10.0)
                .or_else(|| row.temperature.map(f64::from))?;
            let celsius = kelvin - 273.15;
            if !(0.0..=150.0).contains(&celsius) {
                return None;
            }
            Some(celsius.round().clamp(0.0, 150.0) as u8)
        })
        .max()
}

/// ACPI 热区温度（ tenths of Kelvin ），部分机器不支持。
fn acpi_temperature() -> Option<u8> {
    let con = util::wmi("ROOT\\WMI").ok()?;
    let rows: Vec<AcpiThermalRow> = util::query(
        &con,
        "SELECT CurrentTemperature FROM MSAcpi_ThermalZoneTemperature",
    )
    .ok()?;
    rows.into_iter()
        .filter_map(|row| {
            let kelvin = row.current_temperature? as f64 / 10.0;
            let celsius = kelvin - 273.15;
            if !(0.0..=150.0).contains(&celsius) {
                return None;
            }
            Some(celsius.round().clamp(0.0, 150.0) as u8)
        })
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn luid提取() {
        assert_eq!(
            luid_of("pid_10288_luid_0x00000000_0x0000ADBD_phys_0_eng_0_engtype_3D"),
            Some("0x00000000_0x0000ADBD")
        );
        assert_eq!(luid_of("unknown"), None);
    }

    #[test]
    fn 采集接口不崩溃() {
        let _ = gpu_usage();
        let _ = cpu_temperature();
    }
}
