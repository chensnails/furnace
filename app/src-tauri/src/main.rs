// 发布版不弹控制台窗口
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod commands;
mod history;
mod update;
mod upload;
mod webview2;

fn main() {
    // 开机自启的提权子进程：改完计划任务就退出，不走界面
    if let Some(code) = autostart::handle_elevated_arg() {
        std::process::exit(code);
    }
    match furnace_agent::cli::dispatch() {
        furnace_agent::cli::Entry::Exit(0) => return,
        furnace_agent::cli::Entry::Exit(code) => std::process::exit(code),
        furnace_agent::cli::Entry::Gui => {}
    }
    // 关窗口只是收进托盘,程序还在跑;用户再双击一次就会开出第二个实例。
    // 多开会同时锁住 exe 导致自动更新替换失败,也会重复采集/上传,这里直接拦掉。
    if already_running() {
        notify_already_running();
        return;
    }
    start_uploader();
    // 自启统一走计划任务：清掉历史遗留的注册表自启项，任务指向的旧 exe 已被删时自动改指当前程序
    autostart::normalize_at_startup();
    run_gui();
}

/// 用命名互斥体判断是否已有实例。先用 OpenMutex 探测,没有再创建并一直持有,
/// 进程退出时由系统回收。不用 GetLastError 判断,避免不同封装层清空 last error 的差异。
fn already_running() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{
            CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE,
        };
        use windows::core::HSTRING;

        // Local\ 作用域是当前登录会话,不需要额外权限;Global\ 会要求管理员特权。
        let name = HSTRING::from("Local\\furnace-clinet-single-instance");
        let existing = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &name) };
        if let Ok(handle) = existing {
            // 只用来探测,拿到就关掉,真正的持有者是第一个实例。
            unsafe { CloseHandle(handle) }.ok();
            return true;
        }
        if let Ok(handle) = unsafe { CreateMutexW(None, false, &name) } {
            // HANDLE 是 Copy,离开作用域不会 CloseHandle,互斥体自然活到进程退出。
            let _ = handle;
        }
        false
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn notify_already_running() {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{
            MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MessageBoxW,
        };
        use windows::core::HSTRING;
        let text = HSTRING::from("炉大师已经在运行，请在任务栏右下角的系统托盘中打开。");
        let title = HSTRING::from("炉大师");
        unsafe {
            MessageBoxW(
                None,
                &text,
                &title,
                MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND,
            );
        }
    }
}

/// 绿色客户端：打开程序就在后台按配置上传，关闭程序即停止。
fn start_uploader() {
    let Ok(settings) = furnace_agent::config::load_settings() else {
        return;
    };
    std::thread::spawn(move || {
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return;
        };
        runtime.block_on(furnace_agent::runtime::run_agent(
            settings,
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        ));
    });
}

/// 收进托盘：先走 Tauri 的 hide 同步内部状态，再补一次原生隐藏。
/// 托盘进程用 ShowWindow 还原窗口后 tao 仍记为“已隐藏”，此时 hide() 会判定无差异直接跳过，
/// 导致从托盘再次打开后关闭按钮失效。
fn hide_to_tray(window: &tauri::Window) {
    let _ = window.hide();
    #[cfg(windows)]
    if let Ok(hwnd) = window.hwnd() {
        use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

fn run_gui() {
    let result = tauri::Builder::default()
        .manage(commands::BenchState::default())
        // 最小化或点关闭都收进托盘；从托盘菜单退出即结束程序
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                hide_to_tray(window);
            }
            tauri::WindowEvent::Resized(size) => {
                // 最小化时客户区变为 0×0；用 is_minimized 区分启动/还原时的尺寸事件
                if (size.width == 0 || size.height == 0) && window.is_minimized().unwrap_or(false) {
                    hide_to_tray(window);
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_hardware_info,
            commands::get_serial_info,
            commands::upload_status,
            commands::upload_inventory,
            commands::hardware_text,
            commands::list_disks_for_bench,
            commands::list_gpus_for_bench,
            commands::precheck,
            commands::start_benchmark,
            commands::cancel_benchmark,
            commands::bench_status,
            commands::list_history,
            commands::delete_history,
            commands::export_json,
            commands::export_serial_json,
            commands::export_png,
            commands::reveal_path,
            commands::app_info,
            commands::open_repository,
            commands::open_driver_page,
            commands::open_data_dir,
            update::check_update,
            update::download_update,
            update::install_update,
            autostart::autostart_status,
            autostart::set_autostart,
        ])
        .run(tauri::generate_context!());
    // 没有控制台,出错不能无声闪退:弹窗说明。缺 WebView2 是最常见的原因,单独提示去装
    if let Err(e) = result {
        webview2::report_startup_error(&e.to_string());
    }
}
