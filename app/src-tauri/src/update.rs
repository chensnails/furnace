//! 桌面端一键更新：只从项目 GitHub Releases 取版本与安装包。
//! 正式绿色包可自更新；固化配置测试包（-gl）固定地址与令牌，禁止被普通包覆盖。

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

const LATEST_RELEASE: &str = "https://api.github.com/repos/chensnails/furnace/releases/latest";
const USER_AGENT: &str = "furnace-desktop-updater";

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
    /// 固化配置测试包，不能自动更新成普通包
    pub test_build: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DownloadedUpdate {
    pub version: String,
    pub path: String,
    pub size: u64,
}

fn is_test_build() -> bool {
    cfg!(feature = "embedded-gl")
}

fn version_parts(version: &str) -> Vec<u64> {
    version
        .trim_start_matches(['v', 'V'])
        .split(['.', '-', '+'])
        .map(|part| part.parse::<u64>().unwrap_or(0))
        .collect()
}

fn version_newer(latest: &str, current: &str) -> bool {
    let mut latest = version_parts(latest);
    let mut current = version_parts(current);
    let len = latest.len().max(current.len());
    latest.resize(len, 0);
    current.resize(len, 0);
    latest > current
}

fn client_asset(asset: &GitHubAsset) -> bool {
    asset.name.starts_with("furnace-clinet_")
        && asset.name.ends_with(".exe")
        && !asset.name.contains("-gl")
}

async fn latest_release() -> Result<GitHubRelease, String> {
    let client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .build()
        .map_err(|e| format!("创建更新客户端失败：{e}"))?;
    let response = client
        .get(LATEST_RELEASE)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("查询 GitHub 更新失败：{e}"))?;
    if !response.status().is_success() {
        return Err(format!("查询 GitHub 更新失败：HTTP {}", response.status()));
    }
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
        .text()
        .await
        .map_err(|e| format!("读取校验文件失败：{e}"))?;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        if let (Some(hash), Some(name)) = (parts.next(), parts.next())
            && name == asset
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
    let test_build = is_test_build();
    Ok(UpdateInfo {
        current_version: current.clone(),
        latest_version: latest.clone(),
        update_available: !test_build && version_newer(&latest, &current),
        published_at: release.published_at,
        notes: release.body,
        asset_name: asset.map(|item| item.name.clone()),
        asset_size: asset.map(|item| item.size),
        test_build,
    })
}

#[tauri::command]
pub async fn download_update(app: AppHandle) -> Result<DownloadedUpdate, String> {
    if is_test_build() {
        return Err("当前是固化配置测试包（-gl），不支持自动更新；请从 GitHub 下载正式版".into());
    }
    let release = latest_release().await?;
    let asset = pick_client_asset(&release)?;
    let version = release.tag_name.trim_start_matches(['v', 'V']).to_string();

    let client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .build()
        .map_err(|e| format!("创建更新客户端失败：{e}"))?;
    let expected = expected_sha256(&client, &release, &asset.name).await?;
    let bytes = client
        .get(&asset.browser_download_url)
        .send()
        .await
        .map_err(|e| format!("下载安装包失败：{e}"))?
        .bytes()
        .await
        .map_err(|e| format!("读取安装包失败：{e}"))?;
    let actual = sha256_hex(&bytes);
    if actual != expected {
        return Err(format!("安装包校验失败：期望 {expected}，实际 {actual}"));
    }

    let path = update_dir(&app)?.join(&asset.name);
    std::fs::write(&path, &bytes).map_err(|e| format!("保存安装包失败：{e}"))?;
    Ok(DownloadedUpdate {
        version,
        path: path.to_string_lossy().into_owned(),
        size: bytes.len() as u64,
    })
}

#[tauri::command]
pub async fn install_update(app: AppHandle, path: String) -> Result<(), String> {
    if is_test_build() {
        return Err("当前是固化配置测试包（-gl），不支持自动更新；请从 GitHub 下载正式版".into());
    }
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
        let current = std::env::current_exe().map_err(|e| format!("读取当前程序路径失败：{e}"))?;
        let batch = std::env::temp_dir().join("furnace-update.bat");
        let script = format!(
            "@echo off\r\ntimeout /t 1 /nobreak >nul\r\nmove /Y \"{new}\" \"{current}\" >nul\r\nif errorlevel 1 goto :fail\r\nstart \"\" \"{current}\"\r\nexit /b 0\r\n:fail\r\necho furnace update failed > \"%TEMP%\\furnace-update-error.txt\"\r\nexit /b 1\r\n",
            new = path.display(),
            current = current.display(),
        );
        std::fs::write(&batch, script).map_err(|e| format!("写入更新脚本失败：{e}"))?;
        Command::new("cmd")
            .args(["/C", "start", "furnace-update", "/min"])
            .arg(&batch)
            .spawn()
            .map_err(|e| format!("启动更新程序失败：{e}"))?;
        app.exit(0);
        Ok(())
    }
}
