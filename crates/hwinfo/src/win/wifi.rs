//! 当前 Wi-Fi 连接:WLAN 原生 API。只读当前连接,不扫描附近网络。

use super::SectionResult;
use crate::{WifiInfo, parse};
use std::collections::HashMap;
use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
use windows::Win32::NetworkManagement::WiFi::{
    DOT11_SSID, WLAN_API_VERSION, WLAN_BSS_ENTRY, WLAN_BSS_LIST, WLAN_CONNECTION_ATTRIBUTES,
    WLAN_INTERFACE_INFO, WLAN_INTERFACE_INFO_LIST, WlanCloseHandle, WlanEnumInterfaces,
    WlanFreeMemory, WlanGetNetworkBssList, WlanOpenHandle, WlanQueryInterface, dot11_BSS_type_any,
    wlan_interface_state_connected, wlan_intf_opcode_channel_number,
    wlan_intf_opcode_current_connection,
};
use windows::core::GUID;

pub fn collect() -> SectionResult<HashMap<String, WifiInfo>> {
    let mut negotiated = 0;
    let mut handle = HANDLE::default();
    let status = unsafe { WlanOpenHandle(WLAN_API_VERSION, None, &mut negotiated, &mut handle) };
    if status != ERROR_SUCCESS.0 {
        return Err(format!("打开 WLAN 服务失败:0x{:08X}", status));
    }

    let result = collect_interfaces(handle);
    unsafe { WlanCloseHandle(handle, None) };
    result
}

fn collect_interfaces(handle: HANDLE) -> SectionResult<HashMap<String, WifiInfo>> {
    let mut interfaces = std::ptr::null_mut::<WLAN_INTERFACE_INFO_LIST>();
    let status = unsafe { WlanEnumInterfaces(handle, None, &mut interfaces) };
    if status != ERROR_SUCCESS.0 || interfaces.is_null() {
        return Err(format!("枚举 WLAN 接口失败:0x{:08X}", status));
    }

    let mut result = HashMap::new();
    unsafe {
        let count = (*interfaces).dwNumberOfItems as usize;
        let first = std::ptr::addr_of!((*interfaces).InterfaceInfo[0]);
        for index in 0..count {
            let info = *first.cast::<WLAN_INTERFACE_INFO>().add(index);
            if info.isState == wlan_interface_state_connected
                && let Some(wifi) = read_connection(handle, &info.InterfaceGuid)
            {
                result.insert(guid_key(&format_guid(info.InterfaceGuid)), wifi);
            }
        }
        WlanFreeMemory(interfaces.cast());
    }
    Ok(result)
}

fn read_connection(handle: HANDLE, guid: &GUID) -> Option<WifiInfo> {
    let mut data = std::ptr::null_mut::<std::ffi::c_void>();
    let mut size = 0;
    let status = unsafe {
        WlanQueryInterface(
            handle,
            guid,
            wlan_intf_opcode_current_connection,
            None,
            &mut size,
            &mut data,
            None,
        )
    };
    if status != ERROR_SUCCESS.0
        || data.is_null()
        || (size as usize) < std::mem::size_of::<WLAN_CONNECTION_ATTRIBUTES>()
    {
        if !data.is_null() {
            unsafe { WlanFreeMemory(data) };
        }
        return None;
    }
    let connection = unsafe { *(data.cast::<WLAN_CONNECTION_ATTRIBUTES>()) };
    unsafe { WlanFreeMemory(data) };
    if connection.isState != wlan_interface_state_connected {
        return None;
    }

    let association = connection.wlanAssociationAttributes;
    let ssid = ssid_text(&association.dot11Ssid);
    let channel = query_channel(handle, guid).filter(|&channel| channel > 0);
    let frequency_mhz = query_frequency(handle, guid, &connection).filter(|&mhz| mhz > 0);

    Some(WifiInfo {
        ssid,
        channel,
        frequency_mhz,
        signal_percent: (association.wlanSignalQuality <= 100)
            .then_some(association.wlanSignalQuality),
        rx_mbps: rate_mbps(association.ulRxRate),
        tx_mbps: rate_mbps(association.ulTxRate),
    })
}

fn query_channel(handle: HANDLE, guid: &GUID) -> Option<u32> {
    let mut data = std::ptr::null_mut::<std::ffi::c_void>();
    let mut size = 0;
    let status = unsafe {
        WlanQueryInterface(
            handle,
            guid,
            wlan_intf_opcode_channel_number,
            None,
            &mut size,
            &mut data,
            None,
        )
    };
    if status != ERROR_SUCCESS.0 || data.is_null() || (size as usize) < std::mem::size_of::<u32>() {
        if !data.is_null() {
            unsafe { WlanFreeMemory(data) };
        }
        return None;
    }
    let channel = unsafe { *(data.cast::<u32>()) };
    unsafe { WlanFreeMemory(data) };
    Some(channel)
}

fn query_frequency(
    handle: HANDLE,
    guid: &GUID,
    connection: &WLAN_CONNECTION_ATTRIBUTES,
) -> Option<u32> {
    let association = &connection.wlanAssociationAttributes;
    let mut list = std::ptr::null_mut::<WLAN_BSS_LIST>();
    let status = unsafe {
        WlanGetNetworkBssList(
            handle,
            guid,
            Some(&association.dot11Ssid),
            dot11_BSS_type_any,
            connection.wlanSecurityAttributes.bSecurityEnabled.as_bool(),
            None,
            &mut list,
        )
    };
    if status != ERROR_SUCCESS.0 || list.is_null() {
        return None;
    }

    let count = unsafe { (*list).dwNumberOfItems as usize };
    let first = unsafe { std::ptr::addr_of!((*list).wlanBssEntries[0]) };
    let frequency = (0..count)
        .find_map(|index| {
            let entry = unsafe { &*first.cast::<WLAN_BSS_ENTRY>().add(index) };
            (entry.dot11Bssid == association.dot11Bssid).then_some(entry.ulChCenterFrequency)
        })
        .map(|khz| khz / 1000);
    unsafe { WlanFreeMemory(list.cast()) };
    frequency
}

fn ssid_text(ssid: &DOT11_SSID) -> Option<String> {
    let len = ssid.uSSIDLength.min(ssid.ucSSID.len() as u32) as usize;
    let bytes = &ssid.ucSSID[..len];
    // 优先按 UTF-8 解；老路由器常把中文 SSID 按 GBK 写，UTF-8 失败时再按 GBK 兜底
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => {
            let (decoded, _, _) = encoding_rs::GBK.decode(bytes);
            decoded.into_owned()
        }
    };
    parse::clean_opt(Some(text))
}

fn rate_mbps(kbps: u32) -> Option<f64> {
    (kbps > 0).then_some(f64::from(kbps) / 1000.0)
}

fn format_guid(guid: GUID) -> String {
    format!(
        "{:08X}{:04X}{:04X}{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
        guid.data1,
        guid.data2,
        guid.data3,
        guid.data4[0],
        guid.data4[1],
        guid.data4[2],
        guid.data4[3],
        guid.data4[4],
        guid.data4[5],
        guid.data4[6],
        guid.data4[7],
    )
}

fn guid_key(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guid_忽略大小写括号和连字符() {
        assert_eq!(guid_key("{1234-ABCD}"), "1234abcd");
    }

    #[test]
    fn wlan_速率从_kbps_转成_mbps() {
        assert_eq!(rate_mbps(866_667), Some(866.667));
        assert_eq!(rate_mbps(0), None);
    }
}
