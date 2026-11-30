//! 炉大师命令行工具:`furnace-cli info` / `furnace-cli bench`。

use std::process::ExitCode;

const USAGE: &str = "\
用法:
  furnace-cli info [--json]   查看硬件配置
  furnace-cli bench <项目>     跑分";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().any(|a| a == name);
    match args.first().map(String::as_str) {
        Some("info") => {
            let info = hwinfo::collect();
            if flag("--json") {
                match serde_json::to_string_pretty(&info) {
                    Ok(json) => println!("{json}"),
                    Err(e) => {
                        eprintln!("序列化失败:{e}");
                        return ExitCode::FAILURE;
                    }
                }
            } else {
                print!("{}", hwinfo::to_text(&info));
                eprintln!("采集耗时 {} ms", info.elapsed_ms);
            }
            ExitCode::SUCCESS
        }
        _ => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
    }
}
