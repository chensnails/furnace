//! 处理器:WMI `Win32_Processor` 给型号、核心数、标称最大频率、插槽;
//! CPUID 0x16 补 Intel 的基础频率(AMD 没有可靠的基础频率接口);缓存走 `GetLogicalProcessorInformationEx`;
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
    (cpu.base_mhz, cpu.max_mhz) = assign_frequencies(
        wmi_rows.first().and_then(|first| first.max_clock_speed),
        id.freq_mhz,
    );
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

/// WMI 的 `MaxClockSpeed` 是标称最大频率,不能当基础频率用;
/// CPUID 0x16 的基础/最大频率只对部分 Intel 有效,所以最大频率以 WMI 为主、CPUID 兜底。
fn assign_frequencies(
    wmi_max: Option<u32>,
    cpuid: Option<(u32, u32)>,
) -> (Option<u32>, Option<u32>) {
    let plausible = |value: u32| (1..=10_000).contains(&value);
    let wmi_max = wmi_max.filter(|&value| plausible(value));
    let base = cpuid.and_then(|(base, _)| plausible(base).then_some(base));
    let max = wmi_max.or_else(|| cpuid.and_then(|(_, max)| plausible(max).then_some(max)));
    (base, max)
}

/// 把读得到的加起来;一个都读不到为 None
fn sum(values: impl Iterator<Item = Option<u32>>) -> Option<u32> {
    values.flatten().reduce(|a, b| a + b)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 基础频率和最大频率各取各的来源() {
        // AMD / 老 Intel 只有 WMI 的标称最大频率,基础频率宁可留空也不冒充
        assert_eq!(assign_frequencies(Some(3600), None), (None, Some(3600)));
        // Intel:CPUID 0x16 给基础频率,最大频率仍以 WMI 为准
        assert_eq!(
            assign_frequencies(Some(3000), Some((2500, 5000))),
            (Some(2500), Some(3000))
        );
        // WMI 读不到时用 CPUID 兜底
        assert_eq!(
            assign_frequencies(None, Some((2500, 5000))),
            (Some(2500), Some(5000))
        );
        // 明显异常的值不当作有效频率
        assert_eq!(assign_frequencies(Some(0), Some((0, 0))), (None, None));
        assert_eq!(assign_frequencies(Some(99_999), None), (None, None));
    }
}
