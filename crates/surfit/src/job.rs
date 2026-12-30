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

//! 設定にもとづく当てはめ。
//!
//! 初期曲面の用意、分割、境界の固定、当てはめまでの一連の手順。コマンドや画面のように、
//! 利用者が条件を選ぶ入口は、どれもここを通る。

use crate::fit::{self, FitOptions, FitResult};
use crate::reparam::Domain;
use crate::shapes::Enclosure;
use crate::surface::Surface;
use crate::{Error, Vec3};
use serde::Deserialize;
use std::time::Duration;

/// 当てはめの条件一式。
#[derive(Debug, Clone, Deserialize)]
pub struct Job {
    pub initial: Initial,
    /// 当てはめの前に、`u` 方向のパッチを分割する位置。`(パッチ番号, 局所パラメータ)` を
    /// 並べた順に適用する。
    #[serde(default)]
    pub split_u: Vec<(usize, f64)>,
    /// `v` 方向についての同じ指定。
    #[serde(default)]
    pub split_v: Vec<(usize, f64)>,
    /// 開いた境界を初期曲面の位置に固定する。
    pub fix_boundary: bool,
    pub domain: Domain,
    pub tolerance: f64,
    pub max_iterations: usize,
}

/// 初期曲面の与え方。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Initial {
    /// 点群に合わせて置く。
    Shape(Enclosure),
    /// 以前の当てはめで得た曲面などを、そのまま使う。
    Surface(Surface),
}

impl Job {
    /// 分割も固定もしない、既定の条件。
    pub fn new(initial: Initial) -> Self {
        let options = FitOptions::default();
        Self {
            initial,
            split_u: Vec::new(),
            split_v: Vec::new(),
            fix_boundary: false,
            domain: options.domain,
            tolerance: options.tolerance,
            max_iterations: options.max_iterations,
        }
    }

    /// 点群に当てはめる。`clock` は [`fit::fit_timed`] に渡す時計。
    ///
    /// 分割を済ませた初期曲面は、結果の 0 番目の状態に入っている。
    pub fn run(&self, points: &[Vec3], clock: &dyn Fn() -> Duration) -> Result<FitResult, Error> {
        let mut initial = match &self.initial {
            Initial::Shape(enclosure) => enclosure.surface(points)?,
            Initial::Surface(surface) => surface.clone(),
        };
        for &(k, t) in &self.split_u {
            initial = initial.split_u(k, t)?;
        }
        for &(l, t) in &self.split_v {
            initial = initial.split_v(l, t)?;
        }
        let options = FitOptions {
            tolerance: self.tolerance,
            max_iterations: self.max_iterations,
            fixed: if self.fix_boundary {
                initial.boundary()
            } else {
                Vec::new()
            },
            domain: self.domain,
            ..FitOptions::default()
        };
        fit::fit_timed(points, initial, &options, clock)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{samples, shapes};

    #[test]
    fn splits_before_fixing_the_boundary() {
        let points = samples::sine_product(16);
        let pi = std::f64::consts::PI;
        let plane = shapes::plane([-pi, pi], [-pi, pi], 0.0, 3, [1, 1]).unwrap();
        let job = Job {
            split_u: vec![(0, 0.5), (1, 0.5)],
            split_v: vec![(0, 0.25)],
            fix_boundary: true,
            ..Job::new(Initial::Surface(plane))
        };
        let result = job.run(&points, &|| Duration::ZERO).unwrap();
        let surface = &result.last().surface;
        assert_eq!(surface.u_axis().spans(), [0.5, 0.25, 0.25]);
        assert_eq!(surface.v_axis().spans(), [0.25, 0.75]);
        assert!(result.last().error.mean < result.steps[0].error.mean);
        for i in 0..=8 {
            let edge = surface.point(i as f64 / 8.0, 0.0);
            assert!(edge.z.abs() < 1e-12, "{edge:?}");
        }
    }
}
