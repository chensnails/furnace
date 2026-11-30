//! 处理器:WMI `Win32_Processor` 给型号、核心数、基础频率、插槽;
//! CPUID 补 Intel 的最大频率和型号兜底;缓存走 `GetLogicalProcessorInformationEx`;
//! 指令集用标准库的运行时检测。

use super::{SectionResult, util};
use crate::{Cpu, parse};
use serde::Deserialize;
use windows::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, RelationCache, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Win32Processor {
    name: Option<String>,
    manufacturer: Option<String>,
    number_of_cores: Option<u32>,
    number_of_logical_processors: Option<u32>,
    max_clock_speed: Option<u32>,
    socket_designation: Option<String>,
}

pub fn collect() -> SectionResult<Cpu> {
    let mut cpu = Cpu::default();

    // WMI 读不到不算整项失败,后面还有 CPUID 兜底
    let wmi_rows: Vec<Win32Processor> = util::wmi("ROOT\\CIMV2")
        .and_then(|con| {
            util::query(
                &con,
                "SELECT Name, Manufacturer, NumberOfCores, NumberOfLogicalProcessors, \
                 MaxClockSpeed, SocketDesignation FROM Win32_Processor",
            )
        })
        .unwrap_or_default();
    if let Some(first) = wmi_rows.first() {
        cpu.name = parse::clean_opt(first.name.clone());
        cpu.vendor = first.manufacturer.as_deref().and_then(parse::cpu_vendor);
        cpu.base_mhz = first.max_clock_speed.filter(|&v| v > 0);
        cpu.socket = parse::clean_opt(first.socket_designation.clone());
        // 多路服务器把每颗 CPU 的核心数加起来
        cpu.cores = sum(wmi_rows.iter().map(|r| r.number_of_cores));
        cpu.threads = sum(wmi_rows.iter().map(|r| r.number_of_logical_processors));
    }

    let id = cpuid::read();
    if cpu.name.is_none() {
        cpu.name = id.brand.as_deref().and_then(parse::clean);
    }
    if cpu.vendor.is_none() {
        cpu.vendor = id.vendor.as_deref().and_then(parse::cpu_vendor);
    }
    if let Some((base, max)) = id.freq_mhz {
        cpu.base_mhz = cpu.base_mhz.or(Some(base));
        cpu.max_mhz = Some(max);
    }
    if cpu.threads.is_none() {
        cpu.threads = std::thread::available_parallelism()
            .ok()
            .map(|n| n.get() as u32);
    }

    cpu.caches = caches().unwrap_or_default();
    cpu.features = features();

    if cpu.name.is_none() && cpu.threads.is_none() {
        return Err("WMI 和 CPUID 都读不到处理器信息".into());
    }
    Ok(cpu)
}

fn sum(values: impl Iterator<Item = Option<u32>>) -> Option<u32> {
    values.fold(None, |acc, v| match (acc, v) {
        (a, None) => a,
        (None, Some(v)) => Some(v),
        (Some(a), Some(v)) => Some(a + v),
    })
}

fn caches() -> Option<Vec<crate::Cache>> {
    let mut len = 0u32;
    // 第一次只问需要多大的缓冲区,返回"缓冲区不够"是预期的
    let _ = unsafe { GetLogicalProcessorInformationEx(RelationCache, None, &mut len) };
    if len == 0 {
        return None;
    }
    // 用 u64 数组保证 8 字节对齐,末尾多留一个结构体的余量,按结构体读最后一条也不越界
    let struct_size = size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>();
    let mut buf = vec![0u64; (len as usize + struct_size) / 8 + 1];
    unsafe {
        GetLogicalProcessorInformationEx(RelationCache, Some(buf.as_mut_ptr().cast()), &mut len)
    }
    .ok()?;

    let base = buf.as_ptr().cast::<u8>();
    let mut raw: Vec<parse::RawCache> = Vec::new();
    let mut offset = 0usize;
    while offset < len as usize {
        let rec = unsafe {
            &*base
                .add(offset)
                .cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>()
        };
        if rec.Relationship == RelationCache {
            let c = unsafe { rec.Anonymous.Cache };
            raw.push((c.Level, c.Type.0, c.CacheSize));
        }
        if rec.Size == 0 {
            break;
        }
        offset += rec.Size as usize;
    }
    Some(parse::aggregate_caches(&raw))
}

fn features() -> Vec<String> {
    let mut out = Vec::new();
    #[cfg(target_arch = "x86_64")]
    {
        macro_rules! check {
            ($($feat:tt => $label:expr),* $(,)?) => {
                $( if std::arch::is_x86_feature_detected!($feat) { out.push($label.to_string()); } )*
            };
        }
        check!(
            "sse4.2" => "SSE4.2",
            "avx" => "AVX",
            "avx2" => "AVX2",
            "fma" => "FMA3",
            "avx512f" => "AVX-512F",
            "avx512vnni" => "AVX-512 VNNI",
            "avxvnni" => "AVX-VNNI",
            "aes" => "AES-NI",
            "sha" => "SHA",
            "bmi2" => "BMI2",
        );
    }
    out
}

/// CPUID 读取。只在 x86_64 上有,其它架构全部返回空。
mod cpuid {
    #[derive(Default)]
    pub struct Info {
        pub vendor: Option<String>,
        pub brand: Option<String>,
        /// (基础, 最大) MHz,只有 Intel 的 0x16 叶子给
        pub freq_mhz: Option<(u32, u32)>,
    }

    #[cfg(target_arch = "x86_64")]
    pub fn read() -> Info {
        #[allow(unused_unsafe)]
        fn id(leaf: u32) -> [u32; 4] {
            let r = unsafe { std::arch::x86_64::__cpuid(leaf) };
            [r.eax, r.ebx, r.ecx, r.edx]
        }
        let bytes =
            |regs: &[u32]| -> Vec<u8> { regs.iter().flat_map(|r| r.to_le_bytes()).collect() };

        let leaf0 = id(0);
        let max_leaf = leaf0[0];
        let vendor = String::from_utf8_lossy(&bytes(&[leaf0[1], leaf0[3], leaf0[2]])).into_owned();

        let max_ext = id(0x8000_0000)[0];
        let brand = (max_ext >= 0x8000_0004).then(|| {
            let mut b = Vec::new();
            for leaf in 0x8000_0002..=0x8000_0004u32 {
                b.extend(bytes(&id(leaf)));
            }
            String::from_utf8_lossy(&b).trim_matches('\0').to_string()
        });

        let freq_mhz = (vendor == "GenuineIntel" && max_leaf >= 0x16)
            .then(|| id(0x16))
            .and_then(|r| {
                let (base, max) = (r[0] & 0xFFFF, r[1] & 0xFFFF);
                (base > 0 && max > 0).then_some((base, max))
            });

        Info {
            vendor: Some(vendor),
            brand,
            freq_mhz,
        }
    }

    #[cfg(not(target_arch = "x86_64"))]
    pub fn read() -> Info {
        Info::default()
    }
}
