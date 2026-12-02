use furnace_protocol::{
    BatteryTelemetry, CpuTelemetry, DiskTelemetry, GpuTelemetry, MemoryTelemetry, NetworkTelemetry,
    TELEMETRY_SCHEMA_VERSION, TelemetryPayload, TemperatureTelemetry,
};
use std::collections::HashMap;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::time::Instant;

use windows::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_SUCCESS, FILETIME};
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
    GetAdaptersAddresses, GetIfTable2, IF_TYPE_SOFTWARE_LOOPBACK, IP_ADAPTER_ADDRESSES_LH,
    MIB_IF_TABLE2,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6};
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::core::PCWSTR;

#[derive(Clone, Copy)]
struct CpuTimes {
    idle: u64,
    kernel: u64,
    user: u64,
}

pub struct Sampler {
    last_cpu: Option<CpuTimes>,
    last_network: HashMap<String, (u64, u64, Instant)>,
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}

impl Sampler {
    pub fn new() -> Self {
        Self {
            last_cpu: None,
            last_network: HashMap::new(),
        }
    }

    pub fn collect(&mut self, client_id: &str, agent_version: &str) -> TelemetryPayload {
        let cpu = self.cpu();
        let (ip_addresses, mac_addresses) = adapter_addresses();
        let temperatures = hwinfo::sampling::temperatures();
        let gpus: Vec<GpuTelemetry> = hwinfo::sampling::gpu_samples()
            .into_iter()
            .map(|sample| GpuTelemetry {
                name: sample.name,
                usage_percent: sample.usage_percent,
                temperature_celsius: temperatures.gpu_celsius,
            })
            .collect();
        let battery = hwinfo::sampling::battery().map(|sample| BatteryTelemetry {
            state: Some(sample.state),
            charge_percent: sample.charge_percent,
            charge_power_w: sample.charge_power_w,
            discharge_power_w: sample.discharge_power_w,
        });
        TelemetryPayload {
            schema_version: TELEMETRY_SCHEMA_VERSION,
            client_id: client_id.into(),
            agent_version: agent_version.into(),
            collected_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            uptime_seconds: unsafe { windows::Win32::System::SystemInformation::GetTickCount64() }
                / 1000,
            cpu,
            memory: memory(),
            gpus,
            temperatures: TemperatureTelemetry {
                cpu_celsius: temperatures.cpu_celsius,
                gpu_celsius: temperatures.gpu_celsius,
                disk_celsius: temperatures.disk_celsius,
            },
            battery,
            sampling_interval_seconds: None,
            disks: disks(),
            network: self.network(),
            ip_addresses,
            mac_addresses,
        }
    }

    fn cpu(&mut self) -> CpuTelemetry {
        let Some(current) = cpu_times() else {
            return CpuTelemetry {
                usage_percent: 0.0,
                logical_cores: logical_cores(),
            };
        };
        let usage = self
            .last_cpu
            .map(|previous| {
                let idle = current.idle.saturating_sub(previous.idle);
                let kernel = current.kernel.saturating_sub(previous.kernel);
                let user = current.user.saturating_sub(previous.user);
                let total = kernel.saturating_add(user);
                if total == 0 {
                    0.0
                } else {
                    (((total.saturating_sub(idle)) as f64 / total as f64) * 100.0).clamp(0.0, 100.0)
                        as f32
                }
            })
            .unwrap_or(0.0);
        self.last_cpu = Some(current);
        CpuTelemetry {
            usage_percent: usage,
            logical_cores: logical_cores(),
        }
    }

    fn network(&mut self) -> Vec<NetworkTelemetry> {
        let now = Instant::now();
        let rows = network_rows();
        let mut next = HashMap::new();
        let mut result = Vec::with_capacity(rows.len());
        for row in rows {
            let key = format!("{}:{}", row.interface_index, row.name);
            let (receive_rate, send_rate) = self
                .last_network
                .get(&key)
                .map(|(rx, tx, previous)| {
                    let seconds = now.duration_since(*previous).as_secs_f64().max(0.001);
                    (
                        ((row.received_total.saturating_sub(*rx)) as f64 / seconds) as u64,
                        ((row.sent_total.saturating_sub(*tx)) as f64 / seconds) as u64,
                    )
                })
                .unwrap_or((0, 0));
            next.insert(key, (row.received_total, row.sent_total, now));
            result.push(NetworkTelemetry {
                name: row.name,
                interface_index: row.interface_index,
                received_bytes_total: row.received_total,
                sent_bytes_total: row.sent_total,
                receive_bytes_per_second: receive_rate,
                send_bytes_per_second: send_rate,
                link_speed_bps: row.link_speed,
            });
        }
        self.last_network = next;
        result
    }
}

fn logical_cores() -> u32 {
    std::thread::available_parallelism()
        .map(|value| value.get() as u32)
        .unwrap_or(1)
}

fn cpu_times() -> Option<CpuTimes> {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    Some(CpuTimes {
        idle: filetime(idle),
        kernel: filetime(kernel),
        user: filetime(user),
    })
}

fn filetime(value: FILETIME) -> u64 {
    ((value.dwHighDateTime as u64) << 32) | value.dwLowDateTime as u64
}

fn memory() -> MemoryTelemetry {
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    if unsafe { GlobalMemoryStatusEx(&mut status) }.is_err() {
        return MemoryTelemetry::default();
    }
    let used = status.ullTotalPhys.saturating_sub(status.ullAvailPhys);
    MemoryTelemetry {
        total_bytes: status.ullTotalPhys,
        used_bytes: used,
        available_bytes: status.ullAvailPhys,
        usage_percent: status.dwMemoryLoad as f32,
    }
}

fn disks() -> Vec<DiskTelemetry> {
    let mask = unsafe { windows::Win32::Storage::FileSystem::GetLogicalDrives() };
    let mut result = Vec::new();
    for index in 0..26_u32 {
        if mask & (1 << index) == 0 {
            continue;
        }
        let letter = (b'A' + index as u8) as char;
        let mount = format!("{letter}:\\");
        let wide: Vec<u16> = mount.encode_utf16().chain(std::iter::once(0)).collect();
        let drive_type = unsafe { GetDriveTypeW(PCWSTR(wide.as_ptr())) };
        // 只采集固定磁盘，跳过可移动设备、光驱和网络盘
        if drive_type != 3 {
            continue;
        }
        let mut free_to_caller = 0_u64;
        let mut total = 0_u64;
        let mut total_free = 0_u64;
        if unsafe {
            GetDiskFreeSpaceExW(
                PCWSTR(wide.as_ptr()),
                Some(&mut free_to_caller),
                Some(&mut total),
                Some(&mut total_free),
            )
        }
        .is_err()
            || total == 0
        {
            continue;
        }
        let used = total.saturating_sub(total_free);
        result.push(DiskTelemetry {
            mount,
            total_bytes: total,
            free_bytes: total_free,
            usage_percent: ((used as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32,
        });
    }
    result
}

struct NetworkRow {
    name: String,
    interface_index: u32,
    received_total: u64,
    sent_total: u64,
    link_speed: u64,
}

fn network_rows() -> Vec<NetworkRow> {
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    if unsafe { GetIfTable2(&mut table) } != ERROR_SUCCESS || table.is_null() {
        return Vec::new();
    }
    let count = unsafe { (*table).NumEntries as usize };
    let mut result = Vec::with_capacity(count);
    unsafe {
        for row in std::slice::from_raw_parts((*table).Table.as_ptr(), count) {
            if row.OperStatus != IfOperStatusUp {
                continue;
            }
            let name = wide_string(&row.Alias);
            if name.is_empty() || name.contains("Loopback") {
                continue;
            }
            let description = wide_string(&row.Description).to_ascii_lowercase();
            if description.contains("wfp")
                || description.contains("filter")
                || description.contains("packet scheduler")
                || description.contains("wi-fi direct")
            {
                continue;
            }
            if row.ReceiveLinkSpeed == 0 && row.InOctets == 0 && row.OutOctets == 0 {
                continue;
            }
            result.push(NetworkRow {
                name,
                interface_index: row.InterfaceIndex,
                received_total: row.InOctets,
                sent_total: row.OutOctets,
                link_speed: row.ReceiveLinkSpeed,
            });
        }
        FreeMibTable(table.cast());
    }
    result
}

fn wide_string(value: &[u16]) -> String {
    let length = value
        .iter()
        .position(|character| *character == 0)
        .unwrap_or(value.len());
    String::from_utf16_lossy(&value[..length])
}

/// 活动网卡的 IP / MAC，仅用于收集端检索。IP 会随 DHCP 回收变化，交给服务端只保留最新值。
fn adapter_addresses() -> (Vec<String>, Vec<String>) {
    let mut size: u32 = 15_000;
    for _ in 0..3 {
        // 用 u64 分配保证 IP_ADAPTER_ADDRESSES 所需的指针对齐
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        let result = unsafe {
            GetAdaptersAddresses(
                0,
                GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER,
                None,
                Some(buffer.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH),
                &mut size,
            )
        };
        if result == ERROR_BUFFER_OVERFLOW.0 {
            continue;
        }
        if result != ERROR_SUCCESS.0 {
            return (Vec::new(), Vec::new());
        }
        return unsafe { collect_addresses(buffer.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH) };
    }
    (Vec::new(), Vec::new())
}

unsafe fn collect_addresses(first: *const IP_ADAPTER_ADDRESSES_LH) -> (Vec<String>, Vec<String>) {
    let mut ips = Vec::new();
    let mut macs = Vec::new();
    let mut adapter = first;
    while let Some(current) = unsafe { adapter.as_ref() } {
        adapter = current.Next;
        if current.OperStatus != IfOperStatusUp || current.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
            continue;
        }
        if current.PhysicalAddressLength == 6 {
            let mac = current.PhysicalAddress[..6]
                .iter()
                .map(|byte| format!("{byte:02X}"))
                .collect::<Vec<_>>()
                .join(":");
            if !macs.contains(&mac) {
                macs.push(mac);
            }
        }
        let mut unicast = current.FirstUnicastAddress;
        while let Some(entry) = unsafe { unicast.as_ref() } {
            unicast = entry.Next;
            if let Some(ip) = unsafe { sockaddr_text(entry.Address.lpSockaddr) }
                && !ips.contains(&ip)
            {
                ips.push(ip);
            }
        }
    }
    // 优先列 IPv4，检索时更容易对上
    ips.sort_by_key(|ip| !ip.contains('.'));
    (ips, macs)
}

unsafe fn sockaddr_text(pointer: *const SOCKADDR) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    match unsafe { (*pointer).sa_family } {
        AF_INET => {
            let address = unsafe { (*pointer.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr };
            Some(Ipv4Addr::from(address.to_ne_bytes()).to_string())
        }
        AF_INET6 => {
            let address = unsafe { (*pointer.cast::<SOCKADDR_IN6>()).sin6_addr.u.Byte };
            Some(Ipv6Addr::from(address).to_string())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 采样结果范围合理() {
        let mut sampler = Sampler::new();
        let payload = sampler.collect("client-1", "0.1.1");
        assert_eq!(payload.client_id, "client-1");
        assert!(payload.cpu.usage_percent <= 100.0);
        assert!(!payload.collected_at.is_empty());
        assert!(payload.memory.usage_percent <= 100.0 || payload.memory.total_bytes == 0);
        assert!(payload.disks.iter().all(|disk| disk.usage_percent <= 100.0));
    }
}
