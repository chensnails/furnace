//! 启动失败时的提示。界面靠 WebView2 运行时显示:Win11 自带,大多数 Win10 也随 Edge 装好了。
//! 不在启动前拦:注册表检测有误判(精简系统、固定版本运行时),先照常启动,真起不来再看是不是缺它。

/// 启动失败:缺 WebView2 就提示去装(点"确定"用浏览器打开微软下载页),否则把错误原样弹出来
#[cfg(windows)]
pub fn report_startup_error(error: &str) {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::{
        IDOK, MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_OKCANCEL, MessageBoxW, SW_SHOWNORMAL,
    };
    use windows::core::{HSTRING, w};

    if installed() {
        let text = HSTRING::from(format!("炉大师启动失败:\n\n{error}"));
        unsafe {
            MessageBoxW(None, &text, w!("炉大师"), MB_OK | MB_ICONERROR);
        }
        return;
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
}

#[cfg(not(windows))]
pub fn report_startup_error(error: &str) {
    eprintln!("炉大师启动失败:{error}");
}

/// 注册表里有没有 WebView2 Evergreen 运行时(官方文档给的检测方法)
#[cfg(windows)]
fn installed() -> bool {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
    };
    use windows::core::{HSTRING, w};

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
        // 先看成功没有:失败(比如值太长)时 len 是需要的长度,拿它切片会越界
        if status.is_err() {
            return false;
        }
        let chars = (len as usize / 2).min(buf.len());
        let version = String::from_utf16_lossy(&buf[..chars]);
        let version = version.trim_end_matches('\0');
        !version.is_empty() && version != "0.0.0.0"
    };
    has(
        HKEY_LOCAL_MACHINE,
        format!(r"SOFTWARE\WOW6432Node\{CLIENT}"),
    ) || has(HKEY_LOCAL_MACHINE, format!(r"SOFTWARE\{CLIENT}"))
        || has(HKEY_CURRENT_USER, format!(r"Software\{CLIENT}"))
}
