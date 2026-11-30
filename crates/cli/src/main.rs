//! 炉大师命令行工具:`furnace-cli info` / `furnace-cli bench`。

use std::process::ExitCode;

const USAGE: &str = "\
用法:
  furnace-cli info [--json]   查看硬件配置(M1 实现)
  furnace-cli bench <项目>     跑分(M3 起实现)";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("info") | Some("bench") => {
            eprintln!("尚未实现");
            ExitCode::FAILURE
        }
        _ => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
    }
}
