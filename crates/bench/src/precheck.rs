//! 跑分前检测:笔记本没插电、后台占用高时给出提示(只提示,不拦着)。

/// 返回要提示给用户的话;没问题返回空列表。会花约 0.5 秒采样 CPU 占用。
pub fn run() -> Vec<String> {
    let mut out = Vec::new();
    if on_battery() {
        out.push("笔记本正在用电池供电,建议插上电源再跑分".into());
    }
    if let Some(load) = cpu_load()
        && load > 0.20
    {
        out.push(format!(
            "后台 CPU 占用 {:.0}%,关闭其他程序结果更准",
            load * 100.0
        ));
    }
    out
}

#[cfg(windows)]
fn on_battery() -> bool {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut s = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut s) }.is_err() {
        return false;
    }
    // ACLineStatus 0 = 没插电;BatteryFlag 128 = 没有电池
    s.ACLineStatus == 0 && s.BatteryFlag != 128
}

#[cfg(windows)]
fn cpu_load() -> Option<f64> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::GetSystemTimes;
    let sample = || -> Option<(u64, u64)> {
        let (mut idle, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
        let v = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
        // 内核时间里包含了空闲时间
        Some((v(idle), v(kernel) + v(user)))
    };
    let (idle0, total0) = sample()?;
    std::thread::sleep(std::time::Duration::from_millis(500));
    let (idle1, total1) = sample()?;
    let total = total1.saturating_sub(total0);
    if total == 0 {
        return None;
    }
    Some(1.0 - idle1.saturating_sub(idle0) as f64 / total as f64)
}

#[cfg(not(windows))]
fn on_battery() -> bool {
    false
}

#[cfg(not(windows))]
fn cpu_load() -> Option<f64> {
    None
}
