// 发布版不弹控制台窗口
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod history;
mod webview2;

fn main() {
    let result = tauri::Builder::default()
        .manage(commands::BenchState::default())
        .invoke_handler(tauri::generate_handler![
            commands::get_hardware_info,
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
            commands::export_png,
            commands::reveal_path,
            commands::app_info,
            commands::open_repository,
            commands::open_driver_page,
            commands::open_data_dir,
        ])
        .run(tauri::generate_context!());
    // 没有控制台,出错不能无声闪退:弹窗说明。缺 WebView2 是最常见的原因,单独提示去装
    if let Err(e) = result {
        webview2::report_startup_error(&e.to_string());
    }
}
