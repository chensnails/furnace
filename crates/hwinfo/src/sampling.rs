//! 高频遥测用的轻量采样接口。
//! 与 `collect()` 的完整硬件采集分开：这里只读会变化的值，不读序列号、分区历史等。

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GpuSample {
    pub name: String,
    pub usage_percent: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TemperatureSample {
    pub cpu_celsius: Option<u8>,
    pub gpu_celsius: Option<u8>,
    /// 所有硬盘中的最高温度
    pub disk_celsius: Option<u8>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BatterySample {
    pub state: String,
    pub charge_percent: Option<f32>,
    pub charge_power_w: Option<f32>,
    pub discharge_power_w: Option<f32>,
}

pub fn gpu_samples() -> Vec<GpuSample> {
    #[cfg(windows)]
    {
        crate::win::telemetry::gpu_usage()
            .into_iter()
            .map(|(name, usage)| GpuSample {
                name,
                usage_percent: Some(usage),
            })
            .collect()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

pub fn temperatures() -> TemperatureSample {
    #[cfg(windows)]
    {
        let (cpu, gpu) = crate::win::telemetry::temperatures();
        TemperatureSample {
            cpu_celsius: cpu,
            gpu_celsius: gpu,
            disk_celsius: disk_temperatures().into_iter().map(|(_, temp)| temp).max(),
        }
    }
    #[cfg(not(windows))]
    {
        TemperatureSample::default()
    }
}

pub fn disk_temperatures() -> Vec<(String, u8)> {
    #[cfg(windows)]
    {
        crate::win::disk::sample_temperatures()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

pub fn battery() -> Option<BatterySample> {
    #[cfg(windows)]
    {
        crate::win::power::power_state().map(|p| BatterySample {
            state: p.state,
            charge_percent: p.charge_percent,
            charge_power_w: p.charge.map(|v| v as f32),
            discharge_power_w: p.discharge.map(|v| v as f32),
        })
    }
    #[cfg(not(windows))]
    {
        None
    }
}
