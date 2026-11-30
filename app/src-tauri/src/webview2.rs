//! 启动前检查 WebView2 运行时。Win11 自带;老的 Win10 可能没有,
//! 便携版在这种机器上会打不开窗口,所以先弹系统对话框告诉用户去装。

/// 装了返回 true;没装弹提示并返回 false(用户点"确定"会用浏览器打开下载页)。
#[cfg(windows)]
pub fn ensure_installed() -> bool {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
    };
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::{
        IDOK, MB_ICONWARNING, MB_OKCANCEL, MessageBoxW, SW_SHOWNORMAL,
    };
    use windows::core::{HSTRING, w};

    // WebView2 Evergreen 运行时在注册表里的位置(官方文档给的检测方法)
    const CLIENT: &str = r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    let has = |root: HKEY, sub: String| -> bool {
        let sub = HSTRING::from(sub);
        let mut buf = [0u16; 64];
        let mut len = (buf.len() * 2) as u32;
        let status = unsafe {
            RegGetValueW(
                root,
                &sub,
                w!("pv"),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut len),
            )
        };
        let version = String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]);
        status.is_ok() && !version.is_empty() && version != "0.0.0.0"
    };
    let installed = has(
        HKEY_LOCAL_MACHINE,
        format!(r"SOFTWARE\WOW6432Node\{CLIENT}"),
    ) || has(HKEY_LOCAL_MACHINE, format!(r"SOFTWARE\{CLIENT}"))
        || has(HKEY_CURRENT_USER, format!(r"Software\{CLIENT}"));
    if installed {
        return true;
    }

    let answer = unsafe {
        MessageBoxW(
            None,
            w!(
                "这台电脑缺少 Microsoft Edge WebView2 运行时,炉大师需要它来显示界面。\n\n点“确定”打开微软官方下载页,装好后再打开炉大师。"
            ),
            w!("炉大师"),
            MB_OKCANCEL | MB_ICONWARNING,
        )
    };
    if answer == IDOK {
        unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                w!("https://developer.microsoft.com/microsoft-edge/webview2/"),
                None,
                None,
                SW_SHOWNORMAL,
            );
        }
    }
    false
}

#[cfg(not(windows))]
pub fn ensure_installed() -> bool {
    true
}
