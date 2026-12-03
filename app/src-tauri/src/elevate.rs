//! 启动时按需请求管理员权限。
//!
//! 便携程序本身不需要安装，但读取 SATA SMART、部分主板信息需要管理员权限。
//! 这里在启动时检查一次：没有管理员权限就用 `runas` 重新启动自己，
//! 用户在 UAC 弹窗里拒绝时按普通权限继续跑，功能降级但不影响使用。

use std::ffi::OsStr;

/// 提权后的进程带这个参数：再次判断时直接放行，避免无限请求授权。
pub const ELEVATED_FLAG: &str = "--elevated";

#[derive(Debug)]
pub enum Elevation {
    /// 已经以管理员权限拉起新实例，当前进程应当退出
    Started,
    /// 用户在 UAC 弹窗中拒绝授权，或直接关掉了弹窗
    Cancelled,
    /// 其他原因失败（被组策略拦截、找不到程序等）
    Failed(String),
}

/// 当前进程是否具备管理员权限。
/// UAC 开启时，管理员账号的普通进程拿到的是过滤令牌，这里同样返回 false。
pub fn is_elevated() -> bool {
    #[cfg(windows)]
    unsafe {
        windows::Win32::UI::Shell::IsUserAnAdmin().as_bool()
    }
    #[cfg(not(windows))]
    false
}

/// 是否需要请求提权：已经是管理员、或这次就是提权拉起的那一份，都不再请求。
pub fn needed() -> bool {
    !is_elevated() && !std::env::args().any(|arg| arg.eq_ignore_ascii_case(ELEVATED_FLAG))
}

/// 用 UAC 重新启动自己，参数原样传递并追加 [`ELEVATED_FLAG`]。
#[cfg(windows)]
pub fn relaunch() -> Elevation {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::PCWSTR;

    let Ok(executable) = std::env::current_exe() else {
        return Elevation::Failed("取不到当前程序路径".into());
    };
    let verb = wide(OsStr::new("runas"));
    let file = wide(executable.as_os_str());
    let parameters = wide(OsStr::new(&relaunch_arguments()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(parameters.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    match unsafe { ShellExecuteExW(&mut info) } {
        Ok(()) => {
            if !info.hProcess.is_invalid() {
                unsafe {
                    let _ = CloseHandle(info.hProcess);
                }
            }
            log("已以管理员权限重新启动");
            Elevation::Started
        }
        Err(error) => {
            // ShellExecuteEx 失败时错误码在 last error，1223 表示用户取消了 UAC
            let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
            if code == 1223 {
                log("用户取消了管理员授权，按普通权限继续");
                Elevation::Cancelled
            } else {
                Elevation::Failed(format!("{error}（错误码 {code}）"))
            }
        }
    }
}

#[cfg(not(windows))]
pub fn relaunch() -> Elevation {
    Elevation::Failed("当前平台不支持自动提权".into())
}

/// 原参数（去掉可能重复的提权标记）加上提权标记，逐项加引号。
fn relaunch_arguments() -> String {
    let mut parts: Vec<String> = Vec::new();
    for argument in std::env::args().skip(1) {
        if argument.eq_ignore_ascii_case(ELEVATED_FLAG) {
            continue;
        }
        parts.push(quote(&argument));
    }
    parts.push(ELEVATED_FLAG.to_string());
    parts.join(" ")
}

fn quote(argument: &str) -> String {
    if !argument.is_empty() && !argument.chars().any(|c| c.is_whitespace() || c == '"') {
        return argument.to_string();
    }
    format!("\"{}\"", argument.replace('"', "\\\""))
}

#[cfg(windows)]
fn wide(value: &OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    value.encode_wide().chain(std::iter::once(0)).collect()
}

/// 提权过程写一行日志到 `%TEMP%\furnace-elevate.log`，现场排查用；超过 64KB 自动清空。
pub fn log(message: &str) {
    use std::io::Write;
    let path = std::env::temp_dir().join("furnace-elevate.log");
    if std::fs::metadata(&path)
        .map(|m| m.len() > 64 * 1024)
        .unwrap_or(false)
    {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(file, "[{}] {message}", chrono::Local::now().format("%F %T"));
    }
}
