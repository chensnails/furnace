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
    start_uploader();
    run_gui();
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
