// 发布版不弹控制台窗口
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod history;
mod webview2;

fn main() {
    // 便携版可能跑在没有 WebView2 的老 Win10 上,先查一下,没有就提示去装
    if !webview2::ensure_installed() {
        return;
    }
    tauri::Builder::default()
        .manage(commands::BenchState::default())
        .invoke_handler(tauri::generate_handler![
            commands::get_hardware_info,
            commands::hardware_text,
            commands::list_disks_for_bench,
            commands::list_gpus_for_bench,
            commands::precheck,
            commands::start_benchmark,
            commands::cancel_benchmark,
            commands::list_history,
            commands::delete_history,
            commands::export_result,
            commands::reveal_path,
            commands::app_info,
            commands::open_repository,
            commands::open_data_dir,
        ])
        .run(tauri::generate_context!())
        .expect("炉大师启动失败");
}
