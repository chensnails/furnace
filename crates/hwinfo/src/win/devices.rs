//! 整机型号、网卡、声卡。都走 WMI;网络地址与 Wi-Fi 信息只保留在本机。

use super::{SectionResult, util};
use crate::{AudioDevice, Computer, NetAdapter, parse};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ComputerSystem {
    manufacturer: Option<String>,
    model: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct BaseBoard {
    product: Option<String>,
}

/// 组装机的型号是 "System Product Name" 之类的占位符,或者干脆填的主板型号,这时整项为 None
pub fn collect_computer() -> SectionResult<Option<Computer>> {
    let con = util::wmi("ROOT\\CIMV2")?;
    let rows: Vec<ComputerSystem> =
        util::query(&con, "SELECT Manufacturer, Model FROM Win32_ComputerSystem")?;
    // 主板型号读不到就不做比较
    let board = util::query::<BaseBoard>(&con, "SELECT Product FROM Win32_BaseBoard")
        .ok()
        .and_then(|rows| rows.into_iter().next())
        .and_then(|b| b.product);
    Ok(rows.into_iter().next().and_then(|r| {
        let model = parse::computer_model(r.model.as_deref()?, board.as_deref())?;
        Some(Computer {
            manufacturer: parse::clean_opt(r.manufacturer),
            model: Some(model),
        })
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct NetworkAdapter {
    name: Option<String>,
    #[serde(rename = "PNPDeviceID")]
    pnp_device_id: Option<String>,
    #[serde(rename = "GUID")]
    guid: Option<String>,
    index: Option<u32>,
    net_enabled: Option<bool>,
    net_connection_status: Option<u16>,
    speed: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct NetworkConfiguration {
    index: Option<u32>,
    mac_address: Option<String>,
    ip_address: Option<Vec<String>>,
    ip_enabled: Option<bool>,
}

pub fn collect_network() -> SectionResult<Vec<NetAdapter>> {
    let con = util::wmi("ROOT\\CIMV2")?;
    let rows: Vec<NetworkAdapter> = util::query(
        &con,
        "SELECT Name, PNPDeviceID, GUID, Index, NetEnabled, NetConnectionStatus, Speed \
         FROM Win32_NetworkAdapter WHERE PhysicalAdapter = TRUE",
    )?;
    let configurations: Vec<NetworkConfiguration> = util::query(
        &con,
        "SELECT Index, MACAddress, IPAddress, IPEnabled \
         FROM Win32_NetworkAdapterConfiguration",
    )
    .unwrap_or_default();
    let wifi = super::wifi::collect().unwrap_or_default();

    Ok(rows
        .into_iter()
        .filter(|r| {
            r.pnp_device_id
                .as_deref()
                .is_some_and(parse::is_physical_device)
        })
        .map(|r| {
            // NetConnectionStatus 2 = 已连接
            let connected = r.net_enabled == Some(true) && r.net_connection_status == Some(2);
            let config = r
                .index
                .and_then(|index| configurations.iter().find(|c| c.index == Some(index)));
            let mut ip_addresses = config
                .and_then(|c| c.ip_address.clone())
                .unwrap_or_default()
                .into_iter()
                .filter_map(|ip| parse::clean_opt(Some(ip)))
                .filter(|_| c_is_enabled(config))
                .collect::<Vec<_>>();
            ip_addresses.sort_by_key(|ip| !ip.contains('.'));
            NetAdapter {
                name: parse::clean_opt(r.name),
                connected,
                speed_mbps: r
                    .speed
                    .filter(|_| connected)
                    .and_then(parse::link_speed_mbps),
                mac_address: config.and_then(mac_address),
                ip_addresses,
                wifi: r
                    .guid
                    .as_deref()
                    .and_then(|guid| wifi.get(&guid_key(guid)).cloned()),
            }
        })
        .collect())
}

fn c_is_enabled(config: Option<&NetworkConfiguration>) -> bool {
    config.is_none_or(|c| c.ip_enabled != Some(false))
}

fn mac_address(config: &NetworkConfiguration) -> Option<String> {
    config.mac_address.as_deref().and_then(format_mac)
}

fn format_mac(raw: &str) -> Option<String> {
    let digits = raw
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect::<String>();
    if digits.len() != 12 {
        return parse::clean_opt(Some(raw.to_string()));
    }
    Some(
        digits
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                std::str::from_utf8(pair)
                    .unwrap_or_default()
                    .to_ascii_uppercase()
            })
            .collect::<Vec<_>>()
            .join(":"),
    )
}

fn guid_key(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SoundDevice {
    name: Option<String>,
    #[serde(rename = "PNPDeviceID")]
    pnp_device_id: Option<String>,
}

pub fn collect_audio() -> SectionResult<Vec<AudioDevice>> {
    let con = util::wmi("ROOT\\CIMV2")?;
    let rows: Vec<SoundDevice> =
        util::query(&con, "SELECT Name, PNPDeviceID FROM Win32_SoundDevice")?;
    Ok(rows
        .into_iter()
        .filter(|r| {
            r.pnp_device_id
                .as_deref()
                .is_some_and(parse::is_physical_device)
        })
        .map(|r| AudioDevice {
            name: parse::clean_opt(r.name),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 禁用网卡仍采集_mac() {
        let config = NetworkConfiguration {
            index: Some(3),
            mac_address: Some("10-6F-D9-75-D3-03".into()),
            ip_address: None,
            ip_enabled: Some(false),
        };
        assert!(!c_is_enabled(Some(&config)));
        assert_eq!(mac_address(&config).as_deref(), Some("10:6F:D9:75:D3:03"));
    }
}
