//! 跑分调度:按大项顺序跑,统一计时口径,推进度。

use crate::{
    BenchOptions, CancelToken, Category, CategoryResult, Progress, SubResult, Timing, cpu, disk,
    gpu, memory, score,
};
use std::time::{Duration, Instant};

/// 被用户取消
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("已取消")
    }
}

/// 一个子项的定义:标识、名称、单位、方向
#[derive(Clone, Copy, Debug)]
pub struct SubSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub unit: &'static str,
    pub lower_is_better: bool,
}

/// 进度上报器:知道一共有多少个子项、现在做到第几个,换算整体进度
pub struct Reporter<'a> {
    category: Category,
    total_subs: usize,
    done_subs: usize,
    callback: &'a mut dyn FnMut(Progress),
}

impl<'a> Reporter<'a> {
    /// 单元测试用:进度丢给一个空回调
    #[cfg(test)]
    pub fn for_test(callback: &'a mut dyn FnMut(Progress)) -> Self {
        Self {
            category: Category::Disk,
            total_subs: 1,
            done_subs: 0,
            callback,
        }
    }

    /// 子项内部的阶段进度,`part` 是这个子项完成了多少(0~1)
    pub fn stage(&mut self, stage: impl Into<String>, part: f64) {
        let fraction = (self.done_subs as f64 + part.clamp(0.0, 1.0)) / self.total_subs as f64;
        (self.callback)(Progress {
            category: self.category,
            stage: stage.into(),
            fraction: fraction.min(1.0),
            finished: None,
        });
    }

    fn finish(&mut self, sub: &SubResult) {
        self.done_subs += 1;
        (self.callback)(Progress {
            category: self.category,
            stage: format!("{} 完成", sub.name),
            fraction: (self.done_subs as f64 / self.total_subs as f64).min(1.0),
            finished: Some(sub.clone()),
        });
    }

    /// 某一大项被跳过,把它的子项算作完成,进度条照常往前走
    fn skip(&mut self, count: usize) {
        self.done_subs += count;
    }
}

/// 按"预热一次 + 跑 N 轮取中位数"测一个子项。
///
/// `run_for(时长)` 跑大约这么久的负载,返回这段时间的速率(越大越好的量,
/// 延迟类也由调用方自己返回原始值)。
pub fn measure(
    spec: SubSpec,
    timing: Timing,
    cancel: &CancelToken,
    rep: &mut Reporter<'_>,
    mut run_for: impl FnMut(Duration) -> Result<f64, Cancelled>,
) -> Result<SubResult, Cancelled> {
    let phases = (timing.rounds + 1) as f64;
    rep.stage(format!("{} · 预热", spec.name), 0.0);
    run_for(timing.warmup)?;
    let mut rounds = Vec::with_capacity(timing.rounds);
    for i in 0..timing.rounds {
        cancel.check()?;
        rep.stage(
            format!("{} · 第 {} 轮", spec.name, i + 1),
            (i + 1) as f64 / phases,
        );
        rounds.push(run_for(timing.round)?);
    }
    let value = median(&rounds);
    let sub = SubResult {
        id: spec.id.into(),
        name: spec.name.into(),
        value,
        unit: spec.unit.into(),
        lower_is_better: spec.lower_is_better,
        rounds,
        // 跑完一项当场出分,界面能实时显示;大项跑完会再统一算一遍
        score: score::sub_score(score::reference(), spec.id, value, spec.lower_is_better),
    };
    rep.finish(&sub);
    Ok(sub)
}

pub fn median(values: &[f64]) -> f64 {
    let mut v = values.to_vec();
    v.sort_by(|a, b| a.total_cmp(b));
    match v.len() {
        0 => 0.0,
        n if n % 2 == 1 => v[n / 2],
        n => (v[n / 2 - 1] + v[n / 2]) / 2.0,
    }
}

/// 一直跑到截止时间或被取消:`step` 每次做一小块活(几毫秒),返回这一块的工作量。
/// 返回(总工作量, 实际用时秒)。
pub fn run_until(
    duration: Duration,
    cancel: &CancelToken,
    mut step: impl FnMut() -> f64,
) -> Result<(f64, f64), Cancelled> {
    let start = Instant::now();
    let mut work = 0.0;
    loop {
        cancel.check()?;
        work += step();
        let elapsed = start.elapsed();
        if elapsed >= duration {
            return Ok((work, elapsed.as_secs_f64()));
        }
    }
}

/// 跑一整套。返回各大项结果(已计分);被取消返回 `Err(Cancelled)`,
/// 硬盘测试文件在任何情况下都会被删掉。
pub fn run(
    opts: &BenchOptions,
    cancel: &CancelToken,
    on_progress: &mut dyn FnMut(Progress),
) -> Result<Vec<CategoryResult>, Cancelled> {
    let timing = Timing::for_options(opts);
    let total_subs: usize = opts.categories.iter().map(|c| sub_count(*c)).sum();
    let mut done_subs = 0;
    let mut results = Vec::new();

    for &category in &opts.categories {
        let mut rep = Reporter {
            category,
            total_subs: total_subs.max(1),
            done_subs,
            callback: on_progress,
        };
        let mut result = match category {
            Category::Cpu => cpu::run(timing, cancel, &mut rep),
            Category::Memory => memory::run(timing, cancel, &mut rep),
            Category::Disk => disk::run(opts, timing, cancel, &mut rep),
            Category::Gpu => gpu::run(opts, timing, cancel, &mut rep),
        }?;
        if result.skipped.is_some() {
            rep.skip(sub_count(category) - result.subtests.len());
        }
        done_subs = rep.done_subs;
        score::score_category(&mut result);
        results.push(result);
    }
    Ok(results)
}

fn sub_count(c: Category) -> usize {
    match c {
        Category::Cpu => cpu::SUBTESTS.len(),
        Category::Memory => memory::SUBTESTS.len(),
        Category::Disk => disk::SUBTESTS.len(),
        Category::Gpu => gpu::SUBTESTS.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::median;

    #[test]
    fn 中位数() {
        assert_eq!(median(&[3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(&[4.0, 1.0, 3.0, 2.0]), 2.5);
        assert_eq!(median(&[]), 0.0);
    }
}
