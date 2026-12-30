// Copyright 2026 agwlvssainokuni
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! [`surfit`] の当てはめの過程と結果の可視化。
//!
//! - [`figure`] — 文書に貼るための静止図（SVG）
//! - [`report`] — 計算済みの結果を、ブラウザーで対話的に見るページ
//! - [`page`] — 同じビューアを使う、ほかのページを作るための土台

pub mod figure;
pub mod page;
pub mod report;

mod data;

pub use data::SceneData;

use std::time::Duration;
use surfit::Vec3;
use surfit::fit::{FitResult, Step};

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

    /// すべての段階の状態を、`(段階, 段階の中の反復回数)` を付けて順に並べる。
    fn frames(&self) -> impl Iterator<Item = ([usize; 2], &Step)> {
        self.stages.iter().enumerate().flat_map(|(stage, result)| {
            let steps = result.steps.iter().enumerate();
            steps.map(move |(iteration, step)| ([stage, iteration], step))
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
