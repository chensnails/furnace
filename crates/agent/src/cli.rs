#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub enum Entry {
    Exit(i32),
    Gui,
}

pub fn dispatch() -> Entry {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.first().map(String::as_str) {
        Some("--tray") => match crate::tray::run() {
            Ok(()) => Entry::Exit(0),
            Err(error) => {
                eprintln!("托盘启动失败：{error}");
                Entry::Exit(1)
            }
        },
        Some("version" | "--version" | "-V") => {
            println!("furnace-clinet {}", env!("CARGO_PKG_VERSION"));
            Entry::Exit(0)
        }
        Some("help" | "--help" | "-h") => {
            print_help();
            Entry::Exit(0)
        }
        None => {
            // 已有窗口（包括收进托盘的）时直接还原并退出，避免重复实例
            if focus_existing_window() {
                return Entry::Exit(0);
            }
            spawn_tray();
            Entry::Gui
        }
        _ => {
            print_help();
            Entry::Exit(2)
        }
    }
}

fn print_help() {
    println!(
        "炉大师 {}\n\
         用法：\n\
         \x20 furnace-clinet            打开界面并在后台按配置上传（即开即用，无需安装）\n\
         \x20 furnace-clinet --tray     仅启动通知区域图标\n\
         \x20 furnace-clinet version\n\
         关闭窗口只会收进托盘；从托盘退出会结束程序。不安装服务、默认不需要管理员权限。
         可选开机自启（管理员权限）请在界面“关于”页开启，仅需授权一次。",
        env!("CARGO_PKG_VERSION")
    );
}

#[cfg(windows)]
fn spawn_tray() {
    let Ok(executable) = std::env::current_exe() else {
        return;
    };
    let _ = Command::new(executable)
        .arg("--tray")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

#[cfg(not(windows))]
fn spawn_tray() {}

#[cfg(windows)]
struct WindowSearch {
    found: Option<windows::Win32::Foundation::HWND>,
}

#[cfg(windows)]
unsafe extern "system" fn find_window_proc(
    window: windows::Win32::Foundation::HWND,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::core::BOOL {
    use windows::Win32::UI::WindowsAndMessaging::GetWindowTextW;
    use windows::core::BOOL;

    let search = unsafe { &mut *(lparam.0 as *mut WindowSearch) };
    let mut buffer = [0u16; 128];
    let length = unsafe { GetWindowTextW(window, &mut buffer) };
    if length > 0 && String::from_utf16_lossy(&buffer[..length as usize]) == "炉大师" {
        search.found = Some(window);
        return BOOL(0);
    }
    BOOL(1)
}

#[cfg(windows)]
fn find_main_window() -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::UI::WindowsAndMessaging::EnumWindows;

    let mut search = WindowSearch { found: None };
    unsafe {
        let _ = EnumWindows(
            Some(find_window_proc),
            LPARAM(&mut search as *mut WindowSearch as isize),
        );
    }
    search.found
}

/// 找到并还原主窗口（包括已收进托盘、不可见的窗口）。
#[cfg(windows)]
pub fn focus_existing_window() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
    };

    let Some(window) = find_main_window() else {
        return false;
    };
    unsafe {
        // hide() 收进托盘的窗口不是最小化状态，先 SW_SHOW 保证重新可见，再还原窗口
        let _ = ShowWindow(window, SW_SHOW);
        let _ = ShowWindow(window, SW_RESTORE);
        let _ = SetForegroundWindow(window);
    }
    true
}

#[cfg(not(windows))]
pub fn focus_existing_window() -> bool {
    false
}

/// 托盘“退出”：直接结束界面进程（没有服务需要停止）。
#[cfg(windows)]
pub fn terminate_gui() {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

    let Some(window) = find_main_window() else {
        return;
    };
    let mut process_id = 0u32;
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut process_id));
    }
    if process_id == 0 || process_id == std::process::id() {
        return;
    }
    if let Ok(process) = unsafe { OpenProcess(PROCESS_TERMINATE, false, process_id) } {
        unsafe {
            let _ = TerminateProcess(process, 0);
            let _ = CloseHandle(process);
        }
    }
}

#[cfg(not(windows))]
pub fn terminate_gui() {}
