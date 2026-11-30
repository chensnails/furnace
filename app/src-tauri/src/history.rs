//! 历史记录:每次跑分一个 JSON 文件。
//!
//! - 安装版存 `%APPDATA%\furnace\history\`
//! - 便携版(exe 旁边没有安装器生成的 `uninstall.exe`)存 exe 同目录的 `data\history\`

use bench::BenchRecord;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

fn dir(app: &AppHandle) -> Result<PathBuf, String> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from));
    let installed = exe_dir
        .as_ref()
        .is_some_and(|d| d.join("uninstall.exe").exists());
    let base = match exe_dir {
        Some(d) if !installed => d.join("data"),
        _ => app
            .path()
            .data_dir()
            .map_err(|e| format!("找不到 AppData 目录:{e}"))?
            .join("furnace"),
    };
    let dir = base.join("history");
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建历史目录失败:{e}"))?;
    Ok(dir)
}

/// 历史记录目录(给关于页显示用;建不出来返回 None)
pub fn dir_path(app: &AppHandle) -> Option<PathBuf> {
    dir(app).ok()
}

fn file(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    let safe: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    if safe.is_empty() {
        return Err("记录编号不对".into());
    }
    Ok(dir(app)?.join(format!("{safe}.json")))
}

pub fn save(app: &AppHandle, record: &BenchRecord) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(record).map_err(|e| e.to_string())?;
    std::fs::write(file(app, &record.id)?, json).map_err(|e| e.to_string())
}

pub fn load(app: &AppHandle, id: &str) -> Result<BenchRecord, String> {
    let bytes = std::fs::read(file(app, id)?).map_err(|e| format!("读记录失败:{e}"))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("记录文件损坏:{e}"))
}

/// 全部记录,新的在前。读不了的文件跳过。
pub fn list(app: &AppHandle) -> Result<Vec<BenchRecord>, String> {
    let mut records: Vec<BenchRecord> = std::fs::read_dir(dir(app)?)
        .map_err(|e| e.to_string())?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| std::fs::read(e.path()).ok())
        .filter_map(|b| serde_json::from_slice(&b).ok())
        .collect();
    records.sort_by(|a, b| b.id.cmp(&a.id));
    Ok(records)
}

pub fn delete(app: &AppHandle, id: &str) -> Result<(), String> {
    std::fs::remove_file(file(app, id)?).map_err(|e| format!("删除失败:{e}"))
}
