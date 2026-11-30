//! 炉大师命令行工具:`furnace-cli info` / `furnace-cli bench`。

use bench::{BenchOptions, CancelToken, Category, CategoryResult};
use std::io::Write;
use std::process::ExitCode;
use std::sync::OnceLock;

const USAGE: &str = "\
用法:
  furnace-cli info [--json]                 查看硬件配置
  furnace-cli bench [项目...] [选项]         跑分,项目可选 cpu memory disk gpu(默认全部)
      --disk <路径>    硬盘测试位置,如 D:\\(默认系统盘)
      --size <MB>      硬盘测试文件大小,默认 1024
      --gpu <序号>     用哪块显卡(见 --list)
      --quick          快速模式(每项时间缩短,只用来调试,分数不准)
      --json           结果输出 JSON
      --list           列出可测试的硬盘和显卡
  跑分中按 Ctrl+C 取消,硬盘测试文件会被删掉。";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("info") => info(&args[1..]),
        Some("bench") => bench_cmd(&args[1..]),
        _ => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
    }
}

fn info(args: &[String]) -> ExitCode {
    let info = hwinfo::collect();
    if args.iter().any(|a| a == "--json") {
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

static CANCEL: OnceLock<CancelToken> = OnceLock::new();

fn bench_cmd(args: &[String]) -> ExitCode {
    let mut opts = BenchOptions {
        categories: Vec::new(),
        ..Default::default()
    };
    let mut json = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--quick" => opts.quick = true,
            "--json" => json = true,
            "--list" => {
                list();
                return ExitCode::SUCCESS;
            }
            "--disk" => opts.disk_dir = it.next().map(Into::into),
            "--size" => match it.next().and_then(|s| s.parse().ok()) {
                Some(mb) => opts.disk_size_mb = mb,
                None => return usage_error("--size 后面要跟数字(MB)"),
            },
            "--gpu" => match it.next().and_then(|s| s.parse().ok()) {
                Some(i) => opts.gpu_index = Some(i),
                None => return usage_error("--gpu 后面要跟序号"),
            },
            "all" => opts.categories = Category::ALL.to_vec(),
            other => match Category::parse(other) {
                Some(c) if !opts.categories.contains(&c) => opts.categories.push(c),
                Some(_) => {}
                None => return usage_error(&format!("不认识的参数:{other}")),
            },
        }
    }
    if opts.categories.is_empty() {
        opts.categories = Category::ALL.to_vec();
    }

    let cancel = CANCEL.get_or_init(CancelToken::new).clone();
    install_ctrl_c();

    for w in bench::precheck::run() {
        eprintln!("提示:{w}");
    }
    let mut last_len = 0usize;
    let result = bench::run(&opts, &cancel, &mut |p| {
        let line = format!("[{:>3.0}%] {}", p.fraction * 100.0, p.stage);
        let pad = last_len.saturating_sub(line.chars().count());
        eprint!("\r{line}{}", " ".repeat(pad));
        last_len = line.chars().count();
        if let Some(s) = &p.finished {
            eprintln!(
                "\r  {:<22} {:>12.2} {}{}",
                s.name,
                s.value,
                s.unit,
                " ".repeat(pad)
            );
            last_len = 0;
        }
        let _ = std::io::stderr().flush();
    });
    eprintln!();

    let categories = match result {
        Ok(c) => c,
        Err(_) => {
            eprintln!("已取消,临时文件已清理。");
            return ExitCode::from(130);
        }
    };
    let (total, partial) = bench::score::total(&categories);

    if json {
        let out = serde_json::json!({
            "score_version": bench::score::score_version(),
            "categories": categories,
            "total": total,
            "partial": partial,
        });
        println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
    } else {
        print_summary(&categories, total, partial);
    }
    ExitCode::SUCCESS
}

fn print_summary(categories: &[CategoryResult], total: Option<f64>, partial: bool) {
    println!();
    for c in categories {
        match (&c.skipped, c.score) {
            (Some(reason), _) => println!("【{}】跳过:{reason}", c.name),
            (None, Some(s)) => println!("【{}】{:.0} 分", c.name, s),
            (None, None) => println!("【{}】(无参考值)", c.name),
        }
        if let Some(d) = &c.detail {
            println!("  {d}");
        }
        for s in &c.subtests {
            let rounds: Vec<String> = s.rounds.iter().map(|r| format!("{r:.2}")).collect();
            println!(
                "  {:<22} {:>12.2} {:<6} {:>7} 分   [{}]",
                s.name,
                s.value,
                s.unit,
                s.score.map_or("-".into(), |v| format!("{v:.0}")),
                rounds.join(", ")
            );
        }
    }
    match total {
        Some(t) if partial => println!("\n总分:{t:.0}(有大项被跳过,按其余大项计算)"),
        Some(t) => println!("\n总分:{t:.0}"),
        None => println!("\n只跑了部分大项,不计总分"),
    }
}

fn list() {
    println!("可测试的硬盘分区:");
    for v in bench::disk::list_volumes() {
        println!(
            "  {} {}  剩余 {} / 共 {}{}",
            v.root,
            v.label.as_deref().unwrap_or(""),
            hwinfo::parse::format_decimal(v.free_bytes),
            hwinfo::parse::format_decimal(v.total_bytes),
            if v.is_system { "  (系统盘)" } else { "" }
        );
    }
    println!("可用显卡:");
    for a in bench::gpu::list_adapters() {
        println!("  [{}] {}({})", a.index, a.name, a.kind);
    }
}

fn usage_error(msg: &str) -> ExitCode {
    eprintln!("{msg}\n\n{USAGE}");
    ExitCode::from(2)
}

/// Ctrl+C / 关窗口时只置取消标记,让跑分自己收尾(删测试文件)再退出
#[cfg(windows)]
fn install_ctrl_c() {
    use windows::Win32::System::Console::SetConsoleCtrlHandler;
    use windows::core::BOOL;
    unsafe extern "system" fn handler(_ctrl: u32) -> BOOL {
        if let Some(c) = CANCEL.get() {
            c.cancel();
        }
        BOOL::from(true)
    }
    unsafe {
        let _ = SetConsoleCtrlHandler(Some(handler), true);
    }
}

#[cfg(not(windows))]
fn install_ctrl_c() {}
