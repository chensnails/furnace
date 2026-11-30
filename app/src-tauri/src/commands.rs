//! 前端能调用的命令。这里只做胶水:采集交给 hwinfo,跑分交给 bench,存取交给 history。

use crate::history;
use bench::{BenchOptions, BenchRecord, CancelToken, MachineSummary};
use hwinfo::HardwareInfo;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

/// 正在进行的跑分(同一时间只允许一个)
#[derive(Default)]
pub struct BenchState {
    running: Mutex<Option<CancelToken>>,
}

/// 跑分结束事件 `bench://done` 的内容
#[derive(Serialize, Clone)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum BenchDone {
    Finished { record: Box<BenchRecord> },
    Cancelled,
    Failed { message: String },
}

#[tauri::command]
pub async fn get_hardware_info() -> Result<HardwareInfo, String> {
    tauri::async_runtime::spawn_blocking(hwinfo::collect)
        .await
        .map_err(|e| format!("采集线程出错:{e}"))
}

/// 一键复制用的纯文本配置单(和命令行输出同一份代码)
#[tauri::command]
pub fn hardware_text(info: HardwareInfo) -> String {
    hwinfo::to_text(&info)
}

#[tauri::command]
pub async fn list_disks_for_bench() -> Vec<bench::disk::Volume> {
    tauri::async_runtime::spawn_blocking(bench::disk::list_volumes)
        .await
        .unwrap_or_default()
}

#[tauri::command]
pub async fn list_gpus_for_bench() -> Vec<bench::gpu::Adapter> {
    tauri::async_runtime::spawn_blocking(bench::gpu::list_adapters)
        .await
        .unwrap_or_default()
}

/// 跑分前检测(没插电、后台占用高),约 0.5 秒
#[tauri::command]
pub async fn precheck() -> Vec<String> {
    tauri::async_runtime::spawn_blocking(bench::precheck::run)
        .await
        .unwrap_or_default()
}

/// 开始跑分:立即返回,进度走 `bench://progress` 事件,结束走 `bench://done`
#[tauri::command]
pub fn start_benchmark(
    app: AppHandle,
    state: State<'_, BenchState>,
    options: BenchOptions,
) -> Result<(), String> {
    let cancel = {
        let mut running = state.running.lock().map_err(|_| "状态锁损坏")?;
        if running.is_some() {
            return Err("已经在跑分了".into());
        }
        let token = CancelToken::new();
        *running = Some(token.clone());
        token
    };

    std::thread::spawn(move || {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run_benchmark(&app, &options, &cancel)
        }));
        let done = match outcome {
            Ok(done) => done,
            Err(_) => BenchDone::Failed {
                message: "跑分过程中程序出错".into(),
            },
        };
        if let Some(state) = app.try_state::<BenchState>()
            && let Ok(mut running) = state.running.lock()
        {
            *running = None;
        }
        let _ = app.emit("bench://done", done);
    });
    Ok(())
}

fn run_benchmark(app: &AppHandle, options: &BenchOptions, cancel: &CancelToken) -> BenchDone {
    let started_at = hwinfo::now_text();
    let info = hwinfo::collect();
    let warnings = bench::precheck::run();

    let result = bench::run(options, cancel, &mut |p| {
        let _ = app.emit("bench://progress", &p);
    });
    let categories = match result {
        Ok(c) => c,
        Err(_) => return BenchDone::Cancelled,
    };
    let gpu_detail = categories
        .iter()
        .find(|c| c.category == bench::Category::Gpu && c.skipped.is_none())
        .and_then(|c| c.detail.clone());
    let record = BenchRecord {
        id: record_id(&started_at),
        app_version: env!("CARGO_PKG_VERSION").into(),
        bench_version: bench::BENCH_VERSION,
        started_at,
        finished_at: hwinfo::now_text(),
        machine: summarize(&info, options, gpu_detail),
        categories,
        warnings,
    };
    if let Err(e) = history::save(app, &record) {
        return BenchDone::Failed {
            message: format!("跑完了,但保存历史记录失败:{e}"),
        };
    }
    BenchDone::Finished {
        record: Box::new(record),
    }
}

/// `2026-11-30 10:56:56` → `20261130-105656`
fn record_id(time: &str) -> String {
    let digits: String = time.chars().filter(char::is_ascii_digit).collect();
    if digits.len() >= 14 {
        format!("{}-{}", &digits[..8], &digits[8..14])
    } else {
        digits
    }
}

/// 配置摘要:分享图和历史记录里显示,不含任何序列号
fn summarize(info: &HardwareInfo, options: &BenchOptions, gpu: Option<String>) -> MachineSummary {
    use hwinfo::parse::{format_binary, format_decimal};
    let memory = info.memory.as_ref().map(|m| {
        let size = m.total_bytes.map(format_binary).unwrap_or_default();
        let first = m.modules.first();
        let kind = first.and_then(|x| x.kind.clone()).unwrap_or_default();
        let speed = first
            .and_then(|x| x.configured_mts.or(x.rated_mts))
            .map(|s| format!("-{s}"))
            .unwrap_or_default();
        format!("{size} {kind}{speed}").trim().to_string()
    });
    // 测的是哪个盘就写哪块硬盘;没指定就是系统盘
    let letter = options
        .disk_dir
        .as_ref()
        .and_then(|p| p.to_string_lossy().chars().next())
        .or_else(|| std::env::var("SystemDrive").ok()?.chars().next())
        .map(|c| format!("{}:", c.to_ascii_uppercase()));
    let disk = info
        .disks
        .iter()
        .find(|d| letter.as_ref().is_some_and(|l| d.letters.contains(l)))
        .or(info.disks.first())
        .map(|d| {
            let model = d.model.clone().unwrap_or_default();
            let size = d.size_bytes.map(format_decimal).unwrap_or_default();
            // 型号里已经带容量(如 "990 PRO 2TB")就不再重复写一遍
            let squash = |s: &str| s.replace(' ', "").to_ascii_uppercase();
            if !size.is_empty() && squash(&model).contains(&squash(&size)) {
                return model;
            }
            format!("{model} {size}").trim().to_string()
        });
    MachineSummary {
        cpu: info.cpu.as_ref().and_then(|c| c.name.clone()),
        gpu: gpu.or_else(|| info.gpus.first().and_then(|g| g.name.clone())),
        memory: memory.filter(|s| !s.is_empty()),
        disk: disk.filter(|s| !s.is_empty()),
        os: info.os.as_ref().and_then(|o| {
            o.name
                .clone()
                .map(|n| format!("{n} {}", o.display_version.clone().unwrap_or_default()))
                .map(|s| s.trim().to_string())
        }),
    }
}

#[tauri::command]
pub fn cancel_benchmark(state: State<'_, BenchState>) {
    if let Ok(running) = state.running.lock()
        && let Some(token) = running.as_ref()
    {
        token.cancel();
    }
}

#[tauri::command]
pub fn list_history(app: AppHandle) -> Result<Vec<BenchRecord>, String> {
    history::list(&app)
}

#[tauri::command]
pub fn delete_history(app: AppHandle, id: String) -> Result<(), String> {
    history::delete(&app, &id)
}

/// 导出到"下载"文件夹,返回文件路径。
/// `format` 为 `json` 时导出记录;为 `png` 时把前端画好的图(base64)写成文件。
#[tauri::command]
pub fn export_result(
    app: AppHandle,
    id: String,
    format: String,
    png_base64: Option<String>,
) -> Result<String, String> {
    let dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().desktop_dir())
        .map_err(|e| format!("找不到下载文件夹:{e}"))?;
    let safe_id: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    let (path, bytes): (PathBuf, Vec<u8>) = match format.as_str() {
        "json" => {
            let record = history::load(&app, &safe_id)?;
            let json = serde_json::to_vec_pretty(&record).map_err(|e| e.to_string())?;
            (dir.join(format!("炉大师-跑分-{safe_id}.json")), json)
        }
        "png" => {
            let data = png_base64.ok_or("缺少图片数据")?;
            let data = data.split_once(',').map_or(data.as_str(), |(_, b)| b);
            (
                dir.join(format!("炉大师-跑分-{safe_id}.png")),
                decode_base64(data).ok_or("图片数据格式不对")?,
            )
        }
        other => return Err(format!("不支持的导出格式:{other}")),
    };
    std::fs::write(&path, bytes).map_err(|e| format!("写文件失败:{e}"))?;
    Ok(path.to_string_lossy().into_owned())
}

/// 关于页的版本和项目地址
#[derive(Serialize)]
pub struct AppInfo {
    pub version: String,
    pub repository: String,
    /// 历史记录存放目录
    pub data_dir: Option<String>,
}

#[tauri::command]
pub fn app_info(app: AppHandle) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION").into(),
        repository: env!("CARGO_PKG_REPOSITORY").into(),
        data_dir: history::dir_path(&app).map(|p| p.to_string_lossy().into_owned()),
    }
}

/// 用浏览器打开项目主页。只开这一个固定地址,前端传不了别的网址进来;
/// 程序自己不发任何网络请求。
#[tauri::command]
pub fn open_repository() -> Result<(), String> {
    std::process::Command::new("explorer")
        .arg(env!("CARGO_PKG_REPOSITORY"))
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// 在资源管理器里打开历史记录目录
#[tauri::command]
pub fn open_data_dir(app: AppHandle) -> Result<(), String> {
    let dir = history::dir_path(&app).ok_or("找不到数据目录")?;
    std::process::Command::new("explorer")
        .arg(dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// 在资源管理器里选中这个文件
#[tauri::command]
pub fn reveal_path(path: String) -> Result<(), String> {
    std::process::Command::new("explorer")
        .arg(format!("/select,{path}"))
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// 标准 base64 解码(只给导出图片用,不为这点功能加依赖)
fn decode_base64(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let clean: Vec<u8> = s
        .bytes()
        .filter(|b| !b.is_ascii_whitespace() && *b != b'=')
        .collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for chunk in clean.chunks(4) {
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            n |= val(c)? << (18 - 6 * i);
        }
        let bytes = n.to_be_bytes();
        out.extend_from_slice(&bytes[1..chunk.len()]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_解码() {
        assert_eq!(decode_base64("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(decode_base64("aGVsbG8gd29ybGQ=").unwrap(), b"hello world");
        assert_eq!(decode_base64("YWJj").unwrap(), b"abc");
        assert_eq!(decode_base64("YQ==").unwrap(), b"a");
        assert!(decode_base64("@@@@").is_none());
    }

    #[test]
    fn 记录编号() {
        assert_eq!(record_id("2026-11-30 10:56:56"), "20261130-105656");
    }
}
