//! 当てはめの過程と結果の可視化。
//!
//! - [`html`] — ブラウザーで開く対話的なビューア（1 つの HTML ファイルで完結する）
//! - [`figure`] — 文書に貼るための静止図（SVG）

pub mod figure;
pub mod html;

use crate::Vec3;
use crate::fit::{FitResult, Step};
use std::time::Duration;

/// 1 つの点群と、それに対する当てはめの経過。
#[derive(Debug, Clone)]
pub struct Scene {
    pub title: String,
    pub description: String,
    pub points: Vec<Vec3>,
    /// 当てはめの結果。曲面を分割して当てはめ直した場合は、段階ごとに並べる。
    pub stages: Vec<FitResult>,
}

impl Scene {
    /// 分割なしの、1 段階だけの場面。
    pub fn new(
        title: impl Into<String>,
        description: impl Into<String>,
        points: Vec<Vec3>,
        result: FitResult,
    ) -> Self {
        Self {
            title: title.into(),
            description: description.into(),
            points,
            stages: vec![result],
        }
    }

    /// すべての段階の状態を、見出しを付けて順に並べる。
    fn frames(&self) -> impl Iterator<Item = (String, &Step)> {
        self.stages.iter().enumerate().flat_map(|(stage, result)| {
            result.steps.iter().enumerate().map(move |(i, step)| {
                let label = match (stage, i) {
                    (0, 0) => "初期曲面".to_string(),
                    (_, 0) => format!("{stage} 回目の分割"),
                    (0, _) => format!("反復 {i}"),
                    _ => format!("分割後の反復 {i}"),
                };
                (label, step)
            })
        })
    }
}

/// 条件を変えた当てはめの比較。
#[derive(Debug, Clone)]
pub struct Comparison {
    pub title: String,
    pub description: String,
    /// 系列が大小の順序を持つ量（パッチ数など）なら `true`。色を濃淡で割り当てる。
    pub ordered: bool,
    pub runs: Vec<Run>,
}

/// 比較の 1 系列。
#[derive(Debug, Clone)]
pub struct Run {
    pub label: String,
    pub points: usize,
    pub patches: [usize; 2],
    pub result: FitResult,
}

impl Run {
    /// 制御点の計算 1 回あたりの平均時間。
    fn mean_fit_time(&self) -> Duration {
        self.mean_time(|s| s.fit_time)
    }

    /// 再パラメータ化 1 回あたりの平均時間。
    fn mean_reparam_time(&self) -> Duration {
        self.mean_time(|s| s.reparam_time)
    }

    fn mean_time(&self, time: impl Fn(&Step) -> Duration) -> Duration {
        let steps = &self.result.steps[1..];
        steps.iter().map(time).sum::<Duration>() / (steps.len().max(1) as u32)
    }
}
