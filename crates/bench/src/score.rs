//! 计分。规则公开在 `docs/scoring.md`:
//!
//! - 参考机每个子项 = 1000 分;子项分数 = 1000 × 本机 / 参考机(延迟类反过来)
//! - 大项分数 = 子项分数的几何平均
//! - 总分 = 四大项的加权几何平均(CPU 35%、显卡 35%、内存 15%、硬盘 15%)
//!
//! 参考值在 `reference.json`,带评分版本号;改规则就升版本,旧记录里存的分数不重算。

use crate::{Category, CategoryResult};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Deserialize, Debug)]
pub struct Reference {
    pub score_version: u32,
    /// 参考机配置
    pub machine: String,
    /// 子项 id → 参考机原始数据
    pub values: HashMap<String, f64>,
}

/// 内置的参考值
pub fn reference() -> &'static Reference {
    static REF: OnceLock<Reference> = OnceLock::new();
    REF.get_or_init(|| {
        serde_json::from_str(include_str!("reference.json")).expect("reference.json 格式错误")
    })
}

pub fn score_version() -> u32 {
    reference().score_version
}

/// 子项分数;参考值缺失或数据无效返回 None
pub fn sub_score(
    reference: &Reference,
    id: &str,
    value: f64,
    lower_is_better: bool,
) -> Option<f64> {
    let r = *reference.values.get(id)?;
    if r <= 0.0 || value <= 0.0 || !value.is_finite() {
        return None;
    }
    Some(if lower_is_better {
        1000.0 * r / value
    } else {
        1000.0 * value / r
    })
}

/// 加权几何平均;权重会按给出的项重新归一化
pub fn weighted_geomean(items: &[(f64, f64)]) -> Option<f64> {
    let total_w: f64 = items.iter().map(|(_, w)| w).sum();
    if items.is_empty() || total_w <= 0.0 || items.iter().any(|(s, _)| *s <= 0.0) {
        return None;
    }
    let log_sum: f64 = items.iter().map(|(s, w)| w * s.ln()).sum();
    Some((log_sum / total_w).exp())
}

/// 给一个大项的各子项和大项本身打分(用内置参考值)
pub fn score_category(result: &mut CategoryResult) {
    score_category_with(reference(), result);
}

pub fn score_category_with(reference: &Reference, result: &mut CategoryResult) {
    for sub in &mut result.subtests {
        sub.score = sub_score(reference, &sub.id, sub.value, sub.lower_is_better);
    }
    let scores: Option<Vec<(f64, f64)>> = result
        .subtests
        .iter()
        .map(|s| s.score.map(|v| (v, 1.0)))
        .collect();
    result.score = match scores {
        Some(s) if result.skipped.is_none() => weighted_geomean(&s),
        _ => None,
    };
}

/// 总分。四大项都跑了才算;其中有被跳过的(比如没显卡),按剩下的大项重新分配权重,
/// 并返回 `partial = true`。返回 (总分, 是否不完整)。
pub fn total(categories: &[CategoryResult]) -> (Option<f64>, bool) {
    let all_run = Category::ALL
        .iter()
        .all(|c| categories.iter().any(|r| r.category == *c));
    if !all_run {
        return (None, false);
    }
    let items: Vec<(f64, f64)> = categories
        .iter()
        .filter_map(|r| r.score.map(|s| (s, r.category.weight())))
        .collect();
    let partial = items.len() < Category::ALL.len();
    (weighted_geomean(&items), partial)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SubResult;

    fn reference() -> Reference {
        Reference {
            score_version: 1,
            machine: "测试".into(),
            values: [("a".to_string(), 100.0), ("lat".to_string(), 80.0)]
                .into_iter()
                .collect(),
        }
    }

    #[test]
    fn 子项分数() {
        let r = reference();
        assert_eq!(sub_score(&r, "a", 100.0, false), Some(1000.0));
        assert_eq!(sub_score(&r, "a", 150.0, false), Some(1500.0));
        // 延迟越低分越高
        assert_eq!(sub_score(&r, "lat", 40.0, true), Some(2000.0));
        assert_eq!(sub_score(&r, "缺失", 1.0, false), None);
        assert_eq!(sub_score(&r, "a", 0.0, false), None);
    }

    #[test]
    fn 几何平均() {
        let g = weighted_geomean(&[(1000.0, 1.0), (4000.0, 1.0)]).unwrap();
        assert!((g - 2000.0).abs() < 1e-9);
        // 权重归一化:只给两项时按它们自己的权重比例算
        let g = weighted_geomean(&[(1000.0, 0.35), (1000.0, 0.15)]).unwrap();
        assert!((g - 1000.0).abs() < 1e-9);
        assert_eq!(weighted_geomean(&[]), None);
        assert_eq!(weighted_geomean(&[(0.0, 1.0)]), None);
    }

    fn cat(c: Category, score: Option<f64>) -> CategoryResult {
        CategoryResult {
            category: c,
            name: c.name().into(),
            subtests: vec![],
            score,
            skipped: score.is_none().then(|| "跳过".into()),
            detail: None,
        }
    }

    #[test]
    fn 总分权重() {
        // 参考机自己:四项都是 1000,总分 1000
        let all: Vec<_> = Category::ALL
            .iter()
            .map(|&c| cat(c, Some(1000.0)))
            .collect();
        let (t, partial) = total(&all);
        assert!((t.unwrap() - 1000.0).abs() < 1e-9);
        assert!(!partial);

        // CPU 翻倍:2^0.35 ≈ 1.2746
        let mut v = all.clone();
        v[0].score = Some(2000.0);
        let (t, _) = total(&v);
        assert!((t.unwrap() - 1000.0 * 2f64.powf(0.35)).abs() < 1e-6);

        // 显卡被跳过:按剩下三项算,标记不完整
        let mut v = all.clone();
        v[3] = cat(Category::Gpu, None);
        let (t, partial) = total(&v);
        assert!((t.unwrap() - 1000.0).abs() < 1e-9);
        assert!(partial);

        // 只跑了一部分大项:没有总分
        let (t, _) = total(&all[..2]);
        assert_eq!(t, None);
    }

    #[test]
    fn 大项分数() {
        let r = reference();
        let mut c = CategoryResult {
            category: Category::Memory,
            name: "内存".into(),
            subtests: vec![
                SubResult {
                    id: "a".into(),
                    name: "a".into(),
                    value: 400.0,
                    unit: "".into(),
                    lower_is_better: false,
                    rounds: vec![],
                    score: None,
                },
                SubResult {
                    id: "lat".into(),
                    name: "lat".into(),
                    value: 80.0,
                    unit: "".into(),
                    lower_is_better: true,
                    rounds: vec![],
                    score: None,
                },
            ],
            score: None,
            skipped: None,
            detail: None,
        };
        score_category_with(&r, &mut c);
        // sqrt(4000 × 1000) = 2000
        assert!((c.score.unwrap() - 2000.0).abs() < 1e-6);
    }

    #[test]
    fn 内置参考值能解析() {
        let r = super::reference();
        assert!(r.score_version >= 1);
        for spec in crate::cpu::SUBTESTS
            .iter()
            .chain(&crate::memory::SUBTESTS)
            .chain(&crate::disk::SUBTESTS)
            .chain(&crate::gpu::SUBTESTS)
        {
            assert!(
                r.values.contains_key(spec.id),
                "reference.json 缺 {}",
                spec.id
            );
        }
    }
}
