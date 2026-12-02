//! 历史记录:每次跑分一个 JSON 文件。
//!
//! - 默认存 `%APPDATA%\furnace\history\`:exe 放在"下载"之类的地方,旁边不会多出文件夹
//! - exe 旁边有 `furnace-data` 文件夹时改存 `furnace-data\history\`:想放 U 盘随身带、数据跟着走,
//!   手动建这个文件夹就行。名字特意不用 `data`,免得"下载"里本来就有的 data 文件夹被误用

use bench::BenchRecord;
use std::io::Write;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

/// exe 旁边有这个文件夹就存这里
const PORTABLE_DIR: &str = "furnace-data";

fn dir(app: &AppHandle) -> Result<PathBuf, String> {
    let portable = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(PORTABLE_DIR)))
        .filter(|d| d.is_dir());
    let base = match portable {
        Some(d) => d,
        None => app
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

fn safe(id: &str) -> Result<String, String> {
    let safe: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    if safe.is_empty() {
        return Err("记录编号不对".into());
    }
    Ok(safe)
}

fn file(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    Ok(dir(app)?.join(format!("{}.json", safe(id)?)))
}

/// 保存一条新记录。编号按开始时间到秒,同一秒跑了两次就在后面加 `-2`、`-3`,
/// 并把新编号写回记录;绝不覆盖已有的记录。
pub fn save(app: &AppHandle, record: &mut BenchRecord) -> Result<(), String> {
    let dir = dir(app)?;
    let base = safe(&record.id)?;
    for n in 1..100 {
        let id = if n == 1 {
            base.clone()
        } else {
            format!("{base}-{n}")
        };
        let mut f = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join(format!("{id}.json")))
        {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("写记录失败:{e}")),
        };
        record.id = id;
        let json = serde_json::to_vec_pretty(record).map_err(|e| e.to_string())?;
        return f.write_all(&json).map_err(|e| format!("写记录失败:{e}"));
    }
    Err("同一秒的记录太多".into())
}

/// 全部记录,新的在前。读不了的文件跳过，但会记录数量便于排查。
pub fn list(app: &AppHandle) -> Result<Vec<BenchRecord>, String> {
    let mut skipped = 0_usize;
    let mut records: Vec<BenchRecord> = std::fs::read_dir(dir(app)?)
        .map_err(|e| e.to_string())?
        .flatten()
        .filter(|e| {
            e.path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("json"))
        })
        .filter_map(|e| {
            let bytes = std::fs::read(e.path()).ok()?;
            match serde_json::from_slice(&bytes) {
                Ok(record) => Some(record),
                Err(_) => {
                    skipped += 1;
                    None
                }
            }
        })
        .collect();
    if skipped > 0 {
        eprintln!("警告：{skipped} 条历史记录无法解析，已跳过（文件仍在磁盘上）");
    }
    records.sort_by(|a, b| b.id.cmp(&a.id));
    Ok(records)
}

pub fn delete(app: &AppHandle, id: &str) -> Result<(), String> {
    std::fs::remove_file(file(app, id)?).map_err(|e| format!("删除失败:{e}"))
}
