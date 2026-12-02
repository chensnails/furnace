use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const CONFIG_FILE: &str = "furnace-upload.json";
pub const CLIENT_ID_FILE: &str = "client-id.txt";

fn default_telemetry() -> u64 {
    30
}

fn default_inventory() -> u64 {
    6 * 60 * 60
}

fn default_adaptive() -> bool {
    true
}

fn default_telemetry_min() -> u64 {
    10
}

fn default_telemetry_max() -> u64 {
    120
}

/// 绿色客户端的收集端配置：只有地址和上传令牌。
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AgentSettings {
    pub server_url: String,
    pub token: String,
    #[serde(default = "default_telemetry")]
    pub telemetry_interval_seconds: u64,
    /// 自适应采样：活跃时缩短间隔，空闲时拉长，不再固定 30 秒
    #[serde(default = "default_adaptive")]
    pub adaptive_sampling: bool,
    #[serde(default = "default_telemetry_min")]
    pub telemetry_min_interval_seconds: u64,
    #[serde(default = "default_telemetry_max")]
    pub telemetry_max_interval_seconds: u64,
    #[serde(default = "default_inventory")]
    pub inventory_interval_seconds: u64,
}

impl AgentSettings {
    pub fn validate(&self) -> Result<(), String> {
        let url = self.server_url.trim();
        if url != self.server_url || url.chars().any(char::is_whitespace) {
            return Err("server_url 不能包含空白字符".into());
        }
        let parsed = reqwest::Url::parse(url)
            .map_err(|error| format!("server_url 不是有效 URL：{error}"))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err("server_url 只支持 http:// 或 https://".into());
        }
        if parsed.host_str().is_none() {
            return Err("server_url 缺少主机名".into());
        }
        let length = self.token.chars().count();
        if !(16..=256).contains(&length) {
            return Err("token 长度必须为 16–256 个字符".into());
        }
        if self.token.chars().any(char::is_whitespace) {
            return Err("token 不能包含空白字符".into());
        }
        for (name, value) in [
            (
                "telemetry_interval_seconds",
                self.telemetry_interval_seconds,
            ),
            (
                "inventory_interval_seconds",
                self.inventory_interval_seconds,
            ),
        ] {
            if !(10..=7 * 24 * 60 * 60).contains(&value) {
                return Err(format!("{name} 必须在 10 秒到 7 天之间"));
            }
        }
        if !(5..=3600).contains(&self.telemetry_min_interval_seconds) {
            return Err("telemetry_min_interval_seconds 必须在 5 秒到 1 小时之间".into());
        }
        if self.telemetry_max_interval_seconds < self.telemetry_interval_seconds
            || self.telemetry_max_interval_seconds > 7 * 24 * 60 * 60
        {
            return Err("telemetry_max_interval_seconds 不能小于基础间隔或大于 7 天".into());
        }
        if self.telemetry_min_interval_seconds > self.telemetry_interval_seconds {
            return Err("telemetry_min_interval_seconds 不能大于基础间隔".into());
        }
        Ok(())
    }
}

pub fn data_dir() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("FURNACE_AGENT_DATA_DIR") {
        return Ok(PathBuf::from(path));
    }
    let local = std::env::var_os("LOCALAPPDATA")
        .ok_or("找不到 LOCALAPPDATA 环境变量，无法确定客户端数据目录")?;
    Ok(PathBuf::from(local).join("FurnaceAgent"))
}

/// 配置查找顺序：程序同目录优先，其次用户数据目录；`agent.json` 为旧名兼容。
pub fn config_path() -> Result<PathBuf, String> {
    #[cfg(feature = "embedded-gl")]
    {
        // 固化版没有外部配置文件，给状态展示用一个固定的说明性路径
        return Ok(PathBuf::from("<内置配置>"));
    }
    #[cfg(not(feature = "embedded-gl"))]
    {
        for candidate in config_candidates()? {
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
        Ok(data_dir()?.join(CONFIG_FILE))
    }
}

/// 固化版在编译期把配置写进二进制；其余版本从外部 json 读取。
#[cfg(feature = "embedded-gl")]
pub fn load_settings() -> Result<AgentSettings, String> {
    let settings = AgentSettings {
        server_url: env!("FURNACE_GL_SERVER_URL").to_string(),
        token: env!("FURNACE_GL_TOKEN").to_string(),
        telemetry_interval_seconds: default_telemetry(),
        adaptive_sampling: default_adaptive(),
        telemetry_min_interval_seconds: default_telemetry_min(),
        telemetry_max_interval_seconds: default_telemetry_max(),
        inventory_interval_seconds: default_inventory(),
    };
    settings
        .validate()
        .map_err(|error| format!("内置配置无效：{error}"))?;
    Ok(settings)
}

#[cfg(not(feature = "embedded-gl"))]
fn config_candidates() -> Result<Vec<PathBuf>, String> {
    let data_dir = data_dir()?;
    let mut paths = Vec::new();
    if let Ok(executable) = std::env::current_exe()
        && let Some(directory) = executable.parent()
    {
        paths.push(directory.join(CONFIG_FILE));
        paths.push(directory.join("agent.json"));
    }
    paths.push(data_dir.join(CONFIG_FILE));
    paths.push(data_dir.join("agent.json"));
    Ok(paths)
}

#[cfg(not(feature = "embedded-gl"))]
pub fn load_settings() -> Result<AgentSettings, String> {
    let path = config_path()?;
    let raw = std::fs::read_to_string(&path)
        .map_err(|error| format!("读取配置 {} 失败：{error}", path.display()))?;
    let settings: AgentSettings = serde_json::from_str(&raw)
        .map_err(|error| format!("配置 {} 格式错误：{error}", path.display()))?;
    settings
        .validate()
        .map_err(|error| format!("配置 {} 无效：{error}", path.display()))?;
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> AgentSettings {
        AgentSettings {
            server_url: "http://127.0.0.1:8787".into(),
            token: "1234567890abcdef".into(),
            telemetry_interval_seconds: 30,
            adaptive_sampling: true,
            telemetry_min_interval_seconds: 5,
            telemetry_max_interval_seconds: 120,
            inventory_interval_seconds: 3600,
        }
    }

    #[test]
    fn 配置拒绝非_http_地址() {
        let mut config = settings();
        config.server_url = "file:///tmp/agent".into();
        assert!(config.validate().is_err());
        config.server_url = "http://127.0.0.1:8787".into();
        assert!(config.validate().is_ok());
    }

    #[test]
    fn 缺少可选项时使用默认间隔() {
        let parsed: AgentSettings = serde_json::from_str(
            r#"{"server_url":"http://127.0.0.1:8787","token":"1234567890abcdef"}"#,
        )
        .unwrap();
        parsed.validate().unwrap();
        assert_eq!(parsed.telemetry_interval_seconds, 30);
        assert_eq!(parsed.inventory_interval_seconds, 21_600);
    }

    #[test]
    fn 忽略旧配置里的签名与更新字段() {
        let parsed: AgentSettings = serde_json::from_str(
            r#"{"server_url":"http://127.0.0.1:8787","token":"1234567890abcdef","trusted_public_key":"x","update_interval_seconds":60}"#,
        )
        .unwrap();
        parsed.validate().unwrap();
    }
}
