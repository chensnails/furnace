//! 自适应遥测间隔。
//!
//! CPU / 内存 / GPU / 温度 / 硬盘 / 网卡 / 电池都在每次遥测里采样。
//! 用这些指标的「变化幅度」和「绝对活跃度」算一个 0~1 的分数：
//! 越活跃、变化越剧烈，间隔越短；越平稳，间隔越长。分数做 EWMA 平滑，
//! 避免某一次抖动就让采样频率来回跳。

use furnace_protocol::TelemetryPayload;
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Metrics {
    pub cpu: f32,
    pub memory: f32,
    pub gpu: f32,
    pub cpu_temp: f32,
    pub gpu_temp: f32,
    pub disk_temp: f32,
    pub net_in: f64,
    pub net_out: f64,
    pub battery_power: f32,
}

impl Metrics {
    pub fn from_payload(payload: &TelemetryPayload) -> Self {
        let gpu = payload
            .gpus
            .iter()
            .filter_map(|gpu| gpu.usage_percent)
            .fold(0.0_f32, f32::max);
        Self {
            cpu: payload.cpu.usage_percent,
            memory: payload.memory.usage_percent,
            gpu,
            cpu_temp: payload.temperatures.cpu_celsius.unwrap_or(0) as f32,
            gpu_temp: payload.temperatures.gpu_celsius.unwrap_or(0) as f32,
            disk_temp: payload.temperatures.disk_celsius.unwrap_or(0) as f32,
            net_in: payload
                .network
                .iter()
                .map(|nic| nic.receive_bytes_per_second as f64)
                .sum(),
            net_out: payload
                .network
                .iter()
                .map(|nic| nic.send_bytes_per_second as f64)
                .sum(),
            battery_power: payload
                .battery
                .as_ref()
                .and_then(|battery| battery.charge_power_w.or(battery.discharge_power_w))
                .unwrap_or(0.0),
        }
    }
}

/// 比较相邻两次采样，返回 0~1 的变化分数。第一次采样没有前值时只看活跃度。
pub fn change_score(previous: Option<Metrics>, current: Metrics) -> f32 {
    let activity = activity(&current);
    let Some(previous) = previous else {
        return activity;
    };
    let net_scale = previous
        .net_in
        .max(previous.net_out)
        .max(current.net_in)
        .max(current.net_out)
        .max(1024.0 * 1024.0);
    let delta =
        |before: f32, after: f32, scale: f32| -> f32 { ((before - after).abs() / scale).min(1.0) };
    let change = [
        delta(previous.cpu, current.cpu, 100.0),
        delta(previous.memory, current.memory, 100.0),
        delta(previous.gpu, current.gpu, 100.0),
        delta(previous.cpu_temp, current.cpu_temp, 30.0),
        delta(previous.gpu_temp, current.gpu_temp, 30.0),
        delta(previous.disk_temp, current.disk_temp, 30.0),
        delta(previous.battery_power, current.battery_power, 100.0),
        (((previous.net_in - current.net_in).abs() / net_scale) as f32).min(1.0),
        (((previous.net_out - current.net_out).abs() / net_scale) as f32).min(1.0),
    ]
    .into_iter()
    .fold(0.0_f32, f32::max);
    activity.max(change)
}

fn activity(m: &Metrics) -> f32 {
    let cpu = (m.cpu / 100.0).min(1.0);
    let memory = (m.memory / 100.0).min(1.0);
    let gpu = (m.gpu / 100.0).min(1.0);
    let temp = (m.cpu_temp.max(m.gpu_temp).max(m.disk_temp) / 80.0).min(1.0);
    let net = ((m.net_in + m.net_out) / (20.0 * 1024.0 * 1024.0)).min(1.0) as f32;
    let power = (m.battery_power / 200.0).min(1.0);
    [cpu, memory, gpu, temp, net, power]
        .into_iter()
        .fold(0.0_f32, f32::max)
}

/// 分数 → 实际间隔。min..=max 之间平滑插值，高分靠近 min，低分靠近 max。
pub fn next_interval(
    score: f32,
    base_seconds: u64,
    min_seconds: u64,
    max_seconds: u64,
) -> Duration {
    let min = min_seconds.min(base_seconds);
    let max = max_seconds.max(base_seconds).max(min);
    let score = score.clamp(0.0, 1.0);
    let seconds = max as f64 - (max - min) as f64 * f64::from(score.sqrt());
    Duration::from_secs(seconds.round().max(min as f64) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 空闲拉长活跃缩短() {
        let idle = next_interval(0.0, 30, 5, 120);
        let busy = next_interval(1.0, 30, 5, 120);
        assert_eq!(idle.as_secs(), 120);
        assert_eq!(busy.as_secs(), 5);
    }

    #[test]
    fn 基础间隔始终落在范围内() {
        for score in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let interval = next_interval(score, 30, 5, 120);
            assert!((5..=120).contains(&interval.as_secs()));
        }
    }

    #[test]
    fn 剧烈变化得分高于平稳() {
        let before = Metrics {
            cpu: 10.0,
            ..Default::default()
        };
        let steady = Metrics {
            cpu: 12.0,
            ..Default::default()
        };
        let burst = Metrics {
            cpu: 90.0,
            ..Default::default()
        };
        assert!(change_score(Some(before), burst) > change_score(Some(before), steady));
    }

    #[test]
    fn 网络速率变化按量级归一() {
        let before = Metrics {
            net_in: 100.0,
            ..Default::default()
        };
        let small = Metrics {
            net_in: 200.0,
            ..Default::default()
        };
        let huge = Metrics {
            net_in: 50_000_000.0,
            ..Default::default()
        };
        assert!(change_score(Some(before), huge) > change_score(Some(before), small));
    }
}
