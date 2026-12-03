//! 桌面端一键更新：只从项目 GitHub Releases 取版本与安装包。
//! 仓库只产出一个客户端 exe，正式包可自更新。

use furnace_protocol::version_newer;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::time::Duration;
use tauri::{AppHandle, Manager};

const LATEST_RELEASE: &str = "https://api.github.com/repos/chensnails/furnace/releases/latest";
const USER_AGENT: &str = "furnace-desktop-updater";
/// 安装包体积上限，防止异常响应把内存打满。
const MAX_ASSET_BYTES: u64 = 100 * 1024 * 1024;

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    published_at: Option<String>,
    body: Option<String>,
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub published_at: Option<String>,
    pub notes: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DownloadedUpdate {
    pub version: String,
    pub path: String,
    pub size: u64,
}

/// 安装包文件名只允许字母、数字、下划线、点和短横线，杜绝路径穿越与批处理注入。
fn safe_asset_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
        && !name.contains("..")
}

fn client_asset(asset: &GitHubAsset) -> bool {
    asset.name.starts_with("furnace-clinet_")
        && asset.name.ends_with(".exe")
        && !asset.name.contains("-gl")
        && safe_asset_name(&asset.name)
}

/// 统一带超时的 HTTP 客户端：GitHub 不可达时不会无限挂起。
fn http_client(timeout: Duration) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(10))
        .timeout(timeout)
        .build()
        .map_err(|e| format!("创建更新客户端失败：{e}"))
}

async fn latest_release() -> Result<GitHubRelease, String> {
    let client = http_client(Duration::from_secs(30))?;
    let response = client
        .get(LATEST_RELEASE)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("查询 GitHub 更新失败：{e}"))?
        .error_for_status()
        .map_err(|e| format!("查询 GitHub 更新失败：{e}"))?;
    response
        .json::<GitHubRelease>()
        .await
        .map_err(|e| format!("解析 GitHub 发布信息失败：{e}"))
}

fn pick_client_asset(release: &GitHubRelease) -> Result<&GitHubAsset, String> {
    release
        .assets
        .iter()
        .find(|asset| client_asset(asset))
        .ok_or_else(|| "最新发布中没有桌面客户端安装包".into())
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

async fn expected_sha256(
    client: &reqwest::Client,
    release: &GitHubRelease,
    asset: &str,
) -> Result<String, String> {
    let sums = release
        .assets
        .iter()
        .find(|item| item.name == "SHA256SUMS.txt")
        .ok_or_else(|| "最新发布缺少 SHA256SUMS.txt，无法校验安装包".to_string())?;
    let text = client
        .get(&sums.browser_download_url)
        .send()
        .await
        .map_err(|e| format!("下载校验文件失败：{e}"))?
        .error_for_status()
        .map_err(|e| format!("下载校验文件失败：{e}"))?
        .text()
        .await
        .map_err(|e| format!("读取校验文件失败：{e}"))?;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        if let (Some(hash), Some(name)) = (parts.next(), parts.next())
            // sha256sum 可能输出 `*name`（二进制模式），去掉前导 *
            && name.trim_start_matches('*') == asset
        {
            return Ok(hash.to_ascii_lowercase());
        }
    }
    Err(format!("SHA256SUMS.txt 中没有 {asset} 的校验值"))
}

fn update_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("找不到应用数据目录：{e}"))?
        .join("updates");
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建更新目录失败：{e}"))?;
    Ok(dir)
}

#[tauri::command]
pub async fn check_update() -> Result<UpdateInfo, String> {
    let release = latest_release().await?;
    let current = env!("CARGO_PKG_VERSION").to_string();
    let latest = release.tag_name.trim_start_matches(['v', 'V']).to_string();
    let asset = release.assets.iter().find(|asset| client_asset(asset));
    Ok(UpdateInfo {
        current_version: current.clone(),
        latest_version: latest.clone(),
        update_available: version_newer(&latest, &current),
        published_at: release.published_at,
        notes: release.body,
        asset_name: asset.map(|item| item.name.clone()),
        asset_size: asset.map(|item| item.size),
    })
}

#[tauri::command]
pub async fn download_update(app: AppHandle) -> Result<DownloadedUpdate, String> {
    let release = latest_release().await?;
    let asset = pick_client_asset(&release)?;
    let version = release.tag_name.trim_start_matches(['v', 'V']).to_string();

    if asset.size > MAX_ASSET_BYTES {
        return Err(format!("安装包体积异常（{} 字节），已取消下载", asset.size));
    }
    // 下载可能比检查慢，单独给更长的整体超时
    let client = http_client(Duration::from_secs(300))?;
    let expected = expected_sha256(&client, &release, &asset.name).await?;
    let response = client
        .get(&asset.browser_download_url)
        .send()
        .await
        .map_err(|e| format!("下载安装包失败：{e}"))?
        .error_for_status()
        .map_err(|e| format!("下载安装包失败：{e}"))?;
    if let Some(length) = response.content_length()
        && length > MAX_ASSET_BYTES
    {
        return Err("安装包体积异常，已取消下载".into());
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|e| format!("读取安装包失败：{e}"))?;
    if bytes.len() as u64 > MAX_ASSET_BYTES {
        return Err("安装包体积异常，已取消保存".into());
    }
    let actual = sha256_hex(&bytes);
    if actual != expected {
        return Err(format!("安装包校验失败：期望 {expected}，实际 {actual}"));
    }

    let path = update_dir(&app)?.join(&asset.name);
    // 旧的安装包没必要留着:每个约 20 MB,攒几次就白占空间。
    if let Ok(entries) = std::fs::read_dir(update_dir(&app)?) {
        for entry in entries.flatten() {
            let stale = entry.path();
            if stale != path {
                let _ = std::fs::remove_file(&stale);
            }
        }
    }
    std::fs::write(&path, &bytes).map_err(|e| format!("保存安装包失败：{e}"))?;
    Ok(DownloadedUpdate {
        version,
        path: path.to_string_lossy().into_owned(),
        size: bytes.len() as u64,
    })
}

#[tauri::command]
pub async fn install_update(app: AppHandle, path: String) -> Result<(), String> {
    #[cfg(not(windows))]
    {
        let _ = (app, path);
        return Err("当前平台暂不支持自动替换，请手动下载安装包".into());
    }
    #[cfg(windows)]
    {
        use std::process::Command;

        let path = PathBuf::from(path);
        if !path.is_file() {
            return Err("安装包不存在，请重新下载".into());
        }
        // 只允许替换本程序更新目录里的安装包，拒绝前端传入任意路径。
        let updates = update_dir(&app)?;
        let canonical = std::fs::canonicalize(&path).map_err(|_| "安装包不存在")?;
        let updates = std::fs::canonicalize(&updates).map_err(|e| e.to_string())?;
        if canonical.parent() != Some(updates.as_path()) {
            return Err("安装包不在更新目录中，已拒绝执行".into());
        }
        let current = std::env::current_exe().map_err(|e| format!("读取当前程序路径失败：{e}"))?;
        // 安装包和正在运行的程序是同一个文件时,后台脚本替换的其实是自己,
        // 只会一直撞占用;这种情形直接拒绝并提示手动处理。
        if canonical == current {
            return Err("安装包与当前程序是同一个文件，请重新检查更新".into());
        }

        // 直接 move 正在运行的 exe 会“拒绝访问”；cmd 的 start 在 GUI 进程里
        // 偶发“内存资源不足”还会闪黑框。交给后台脚本等待退出后重试替换。
        let script =
            std::env::temp_dir().join(format!("furnace-update-{}.ps1", std::process::id()));
        // PowerShell 5.1 把无 BOM 的 UTF-8 当 ANSI 读，中文提示会乱码甚至语法错。
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(UPDATE_SCRIPT.as_bytes());
        std::fs::write(&script, bytes).map_err(|e| format!("写入更新脚本失败：{e}"))?;
        Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(&script)
            .arg("-OldPid")
            .arg(std::process::id().to_string())
            .arg("-Source")
            .arg(&canonical)
            .arg("-Target")
            .arg(&current)
            .spawn()
            .map_err(|e| format!("启动更新程序失败：{e}"))?;
        app.exit(0);
        Ok(())
    }
}

/// 后台替换脚本：等旧进程退出 → 主动结束仍占用目标的进程 → 覆盖 exe → 启动新版本。
/// 每一步都写日志，失败时弹窗提示手动兜底。
#[cfg(windows)]
const UPDATE_SCRIPT: &str = r#"param([int]$OldPid, [string]$Source, [string]$Target)
$ErrorActionPreference = 'Continue'
$log = Join-Path $env:TEMP 'furnace-update.log'
function Log($message) {
    Add-Content -LiteralPath $log -Value ("[{0}] {1}" -f (Get-Date -Format s), $message) -Encoding UTF8
}
Log "update start pid=$OldPid"
Log "source=$Source"
Log "target=$Target"
# 日志只留最近一轮，超过 256KB 就清空，避免长期累积
if ((Test-Path -LiteralPath $log) -and ((Get-Item -LiteralPath $log).Length -gt 262144)) {
    Remove-Item -LiteralPath $log -Force -ErrorAction SilentlyContinue
}

# 只结束“正在跑目标这个 exe”的进程：按可执行文件路径精确匹配，
# 同名但不同目录（比如别处另装的旧版本）不动。旧进程 PID 一并算进来。
function Stop-TargetProcesses {
    $killed = 0
    $leaf = [System.IO.Path]::GetFileNameWithoutExtension($Target)
    foreach ($p in @(Get-Process -ErrorAction SilentlyContinue)) {
        if ($p.Id -le 4) { continue }
        if ($p.Id -eq $PID) { continue }
        $path = $null
        try { $path = $p.Path } catch { $path = $null }
        $samePath = $path -and ($path -ieq $Target)
        # 读不到路径（权限不足）时按进程名兜底，避免漏掉占用者
        $sameName = (-not $path) -and ($p.ProcessName -ieq $leaf)
        $hit = (($OldPid -gt 0) -and ($p.Id -eq $OldPid)) -or $samePath -or $sameName
        if (-not $hit) { continue }
        try {
            Stop-Process -Id $p.Id -Force -ErrorAction Stop
            Log ("killed pid={0} name={1} path={2}" -f $p.Id, $p.ProcessName, $path)
            $killed++
        } catch {
            Log ("kill failed pid={0}: {1}" -f $p.Id, $_.Exception.Message)
        }
    }
    return $killed
}

# 1) 先给旧进程一点体面退出的时间，最多等 10 秒
if ($OldPid -gt 0) {
    for ($i = 0; $i -lt 40; $i++) {
        if (-not (Get-Process -Id $OldPid -ErrorAction SilentlyContinue)) { break }
        Start-Sleep -Milliseconds 250
    }
}
Start-Sleep -Milliseconds 500

# 2) 仍占着目标 exe 的一律强制结束（多开实例、无响应残留等）
for ($round = 0; $round -lt 4; $round++) {
    $killed = [int](Stop-TargetProcesses)
    Start-Sleep -Milliseconds 400
    if ($killed -eq 0) { break }
}

# 3) 覆盖；失败就再清一次占用进程后重试
$expectedBytes = (Get-Item -LiteralPath $Source).Length
$lastError = ''
$done = $false
for ($i = 0; $i -lt 20; $i++) {
    try {
        [System.IO.File]::Copy($Source, $Target, $true)
        $written = (Get-Item -LiteralPath $Target).Length
        if ($written -ne $expectedBytes) { throw "写入不完整($written/$expectedBytes 字节)" }
        $done = $true
        break
    } catch {
        $lastError = $_.Exception.Message
        [void](Stop-TargetProcesses)
        Start-Sleep -Milliseconds 500
    }
}

# 4) 兜底：运行中的 exe 虽然不能覆盖，但可以改名；改名后把新文件写到原路径
if (-not $done) {
    try {
        $stale = "$Target.old"
        if (Test-Path -LiteralPath $stale) {
            Remove-Item -LiteralPath $stale -Force -ErrorAction SilentlyContinue
        }
        Move-Item -LiteralPath $Target -Destination $stale -Force -ErrorAction Stop
        [System.IO.File]::Copy($Source, $Target, $true)
        $written = (Get-Item -LiteralPath $Target).Length
        if ($written -ne $expectedBytes) { throw "写入不完整($written/$expectedBytes 字节)" }
        $done = $true
        Log 'replaced by rename fallback'
        Remove-Item -LiteralPath $stale -Force -ErrorAction SilentlyContinue
    } catch {
        $lastError = $_.Exception.Message
    }
}

if (-not $done) {
    Log "replace failed: $lastError"
    try {
        Add-Type -AssemblyName System.Windows.Forms
        [System.Windows.Forms.MessageBox]::Show(
            "自动替换失败。请先在系统托盘右键退出炉大师（若开了多个请全部关闭）后重试，`n或手动下载安装包覆盖原程序。`n`n日志：$log`n$lastError",
            '炉大师更新失败', 'OK', 'Exclamation')
    } catch {}
    exit 1
}
Log 'replaced'
try {
    Start-Process -FilePath $Target
    Log 'started'
} catch {
    Log ("start failed: " + $_.Exception.Message)
    exit 1
}
"#;
