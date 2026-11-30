//! 单线程测试绑到"最好的那个核心"上。
//!
//! 不绑的话,系统会把线程在不同核心间挪来挪去;多 CCD 的锐龙、大小核的酷睿上各核心最高频率不一样,
//! 单核分数会在两三个档位之间跳(9950X 上实测差 6%)。绑核后测的就是这颗 CPU 最强单核的性能。
//!
//! "最好"按系统给的排序:先看效能等级(大小核里的大核更高),再看调度优先级(锐龙的 CPPC 优选核心更高),
//! 都一样就取编号最小的。

/// 把当前线程绑到最好的核心上。读不到信息就什么都不做。
#[cfg(windows)]
pub fn pin_current_thread_to_best_core() {
    if let Some(id) = best_cpu_set() {
        use windows::Win32::System::Threading::{GetCurrentThread, SetThreadSelectedCpuSets};
        unsafe {
            let _ = SetThreadSelectedCpuSets(GetCurrentThread(), &[id]);
        }
    }
}

#[cfg(not(windows))]
pub fn pin_current_thread_to_best_core() {}

/// 返回最好的那个逻辑处理器的 CPU Set 编号
#[cfg(windows)]
pub fn best_cpu_set() -> Option<u32> {
    use windows::Win32::System::SystemInformation::{
        CpuSetInformation, GetSystemCpuSetInformation, SYSTEM_CPU_SET_INFORMATION,
    };
    use windows::Win32::System::Threading::GetCurrentProcess;

    let mut len = 0u32;
    let process = unsafe { GetCurrentProcess() };
    let _ = unsafe { GetSystemCpuSetInformation(None, 0, &mut len, Some(process), None) };
    if len == 0 {
        return None;
    }
    // u64 数组保证对齐
    let mut buf = vec![0u64; (len as usize).div_ceil(8) + 1];
    let ok = unsafe {
        GetSystemCpuSetInformation(
            Some(buf.as_mut_ptr().cast()),
            len,
            &mut len,
            Some(process),
            None,
        )
    };
    if !ok.as_bool() {
        return None;
    }

    /// 排序键:(效能等级, 调度优先级, 编号倒序),越大越好
    type Rank = (u8, u8, std::cmp::Reverse<u32>);
    let base = buf.as_ptr().cast::<u8>();
    let mut best: Option<(Rank, u32)> = None;
    let mut offset = 0usize;
    // 剩下的字节放得下一整个结构体才读,不然最后一条会读出界
    while offset + size_of::<SYSTEM_CPU_SET_INFORMATION>() <= len as usize {
        let entry = unsafe { &*base.add(offset).cast::<SYSTEM_CPU_SET_INFORMATION>() };
        if entry.Size == 0 {
            break;
        }
        if entry.Type == CpuSetInformation {
            let cs = unsafe { entry.Anonymous.CpuSet };
            let scheduling = unsafe { cs.Anonymous2.SchedulingClass };
            let key = (cs.EfficiencyClass, scheduling, std::cmp::Reverse(cs.Id));
            if best.as_ref().is_none_or(|(k, _)| key > *k) {
                best = Some((key, cs.Id));
            }
        }
        offset += entry.Size as usize;
    }
    best.map(|(_, id)| id)
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn 能找到一个核心() {
        assert!(super::best_cpu_set().is_some());
    }
}
