//! 收集端一键更新：只从项目 GitHub Releases 取版本与服务端安装包。
//! Docker 镜像用 entrypoint 监管进程；这里替换 /data/furnace-server 后退出，
//! 监管进程检测到重启标记后会用新二进制重新启动。

use crate::error::ApiError;
use axum::Json;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const LATEST_RELEASE: &str = "https://api.github.com/repos/chensnails/furnace/releases/latest";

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

#[derive(Debug, Serialize)]
pub struct ServerUpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub published_at: Option<String>,
    pub notes: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: Option<u64>,
    pub supported: bool,
}

#[derive(Debug, Serialize)]
pub struct InstallResult {
    pub version: String,
    pub message: String,
}

fn server_asset(asset: &GitHubAsset) -> bool {
    asset.name.starts_with("furnace-server_") && asset.name.contains("linux-x64")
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

fn update_dir() -> Result<PathBuf, ApiError> {
    let dir = std::env::var_os("FURNACE_UPDATE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/data"));
    std::fs::create_dir_all(&dir)
        .map_err(|e| ApiError::internal(format!("更新目录 {} 不可写：{e}", dir.display())))?;
    Ok(dir)
}

async fn client() -> Result<reqwest::Client, ApiError> {
    reqwest::Client::builder()
        .user_agent("furnace-server-updater")
        .build()
        .map_err(|e| ApiError::internal(format!("创建更新客户端失败：{e}")))
}

async fn latest_release(http: &reqwest::Client) -> Result<GitHubRelease, ApiError> {
    let response = http
        .get(LATEST_RELEASE)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| ApiError::bad_request(format!("查询 GitHub 更新失败：{e}")))?;
    if !response.status().is_success() {
        return Err(ApiError::bad_request(format!(
            "查询 GitHub 更新失败：HTTP {}",
            response.status()
        )));
    }
    response
        .json::<GitHubRelease>()
        .await
        .map_err(|e| ApiError::bad_request(format!("解析 GitHub 发布信息失败：{e}")))
}

async fn expected_sha256(
    http: &reqwest::Client,
    release: &GitHubRelease,
    asset: &str,
) -> Result<String, ApiError> {
    let sums = release
        .assets
        .iter()
        .find(|item| item.name == "SHA256SUMS.txt")
        .ok_or_else(|| ApiError::bad_request("最新发布缺少 SHA256SUMS.txt，无法校验安装包"))?;
    let text = http
        .get(&sums.browser_download_url)
        .send()
        .await
        .map_err(|e| ApiError::bad_request(format!("下载校验文件失败：{e}")))?
        .text()
        .await
        .map_err(|e| ApiError::bad_request(format!("读取校验文件失败：{e}")))?;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        if let (Some(hash), Some(name)) = (parts.next(), parts.next())
            && name == asset
        {
            return Ok(hash.to_ascii_lowercase());
        }
    }
    Err(ApiError::bad_request(format!(
        "SHA256SUMS.txt 中没有 {asset} 的校验值"
    )))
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

pub async fn check() -> Result<Json<ServerUpdateInfo>, ApiError> {
    let http = client().await?;
    let release = latest_release(&http).await?;
    let current = env!("CARGO_PKG_VERSION").to_string();
    let latest = release.tag_name.trim_start_matches(['v', 'V']).to_string();
    let asset = release.assets.iter().find(|asset| server_asset(asset));
    let supported = update_dir().is_ok();
    Ok(Json(ServerUpdateInfo {
        current_version: current.clone(),
        latest_version: latest.clone(),
        update_available: version_newer(&latest, &current),
        published_at: release.published_at,
        notes: release.body,
        asset_name: asset.map(|item| item.name.clone()),
        asset_size: asset.map(|item| item.size),
        supported,
    }))
}

pub async fn install() -> Result<Json<InstallResult>, ApiError> {
    let dir = update_dir()?;
    let http = client().await?;
    let release = latest_release(&http).await?;
    let asset = release
        .assets
        .iter()
        .find(|asset| server_asset(asset))
        .ok_or_else(|| ApiError::bad_request("最新发布中没有收集端安装包"))?;
    let version = release.tag_name.trim_start_matches(['v', 'V']).to_string();

    let expected = expected_sha256(&http, &release, &asset.name).await?;
    let bytes = http
        .get(&asset.browser_download_url)
        .send()
        .await
        .map_err(|e| ApiError::bad_request(format!("下载收集端安装包失败：{e}")))?
        .bytes()
        .await
        .map_err(|e| ApiError::bad_request(format!("读取收集端安装包失败：{e}")))?;
    if sha256_hex(&bytes) != expected {
        return Err(ApiError::bad_request("安装包校验失败，已取消更新"));
    }
    if !bytes.starts_with(&[0x7f, b'E', b'L', b'F']) {
        return Err(ApiError::bad_request(
            "安装包不是 Linux 可执行文件，已取消更新",
        ));
    }

    let next = dir.join("furnace-server.next");
    let target = dir.join("furnace-server");
    std::fs::write(&next, &bytes)
        .map_err(|e| ApiError::internal(format!("写入安装包失败：{e}")))?;
    set_executable(&next)?;
    std::fs::write(dir.join("furnace-server.restart"), version.as_bytes())
        .map_err(|e| ApiError::internal(format!("写入重启标记失败：{e}")))?;
    std::fs::rename(&next, &target)
        .map_err(|e| ApiError::internal(format!("替换服务端程序失败：{e}")))?;

    // 先让 axum 把响应发出去，再退出；entrypoint 看到重启标记会拉起新二进制。
    tokio::spawn(async {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        std::process::exit(0);
    });

    Ok(Json(InstallResult {
        version,
        message: "安装包已替换，收集端正在重启".into(),
    }))
}

#[cfg(unix)]
fn set_executable(path: &Path) -> Result<(), ApiError> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| ApiError::internal(format!("设置执行权限失败：{e}")))
}

#[cfg(not(unix))]
fn set_executable(_path: &Path) -> Result<(), ApiError> {
    Err(ApiError::bad_request("当前平台不支持收集端自动更新"))
}
