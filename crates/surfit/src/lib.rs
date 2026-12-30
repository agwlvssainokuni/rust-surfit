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

//! 順序も隣接関係も分からない 3 次元点群に、連続に接続したテンソル積 Bézier 曲面を当てはめる。
//!
//! 点の並び順の代わりに、大まかな形と位相を表す**初期曲面**を与える。処理は次の 3 つ
//! からなる。
//!
//! 1. **パラメータ化** ([`reparam`]) — 各点に、曲面上で最も近い点のパラメータを割り当てる。
//!    最初の 1 回は初期曲面に対して行う。
//! 2. **制御点の計算** ([`fit`]) — パラメータを固定し、二乗距離の和を最小にする制御点を
//!    特異値分解による線形最小二乗法で求める。パッチ間の連続条件はあらかじめ重み関数に
//!    織り込む ([`axis`]) ので、全パッチを同時に解ける。
//! 3. **曲面の分割** ([`Surface::split_u`], [`Surface::split_v`]) — 表現力が足りないときに
//!    パッチを増やす。
//!
//! 1 と 2 を、平均二乗誤差が変化しなくなるまで繰り返す。
//!
//! 計算だけを行い、ファイルや時計などの環境には触れない。初期曲面の用意から当てはめまでを
//! まとめて行うには [`Job`] を使う。
//!
//! ```
//! use surfit::{FitOptions, fit, samples, shapes};
//!
//! let points = samples::sine_product(24);
//! let pi = std::f64::consts::PI;
//! let initial = shapes::plane([-pi, pi], [-pi, pi], 0.0, 3, [2, 2])?;
//! let result = fit::fit(&points, initial, &FitOptions::default())?;
//! assert!(result.converged);
//! assert!(result.last().error.mean < 1e-4);
//! # Ok::<(), surfit::Error>(())
//! ```

pub mod axis;
pub mod bernstein;
pub mod fit;
pub mod job;
pub mod points;
pub mod reparam;
pub mod samples;
pub mod shapes;
pub mod surface;

pub use axis::{Axis, Continuity};
pub use fit::{FitOptions, FitResult};
pub use job::Job;
pub use reparam::Domain;
pub use surface::Surface;

/// 3 次元の点・ベクトル。
pub type Vec3 = nalgebra::Vector3<f64>;

/// 引数や入力データの内容が不正であることを、言葉で伝えるエラー。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(String);

impl Error {
    pub(crate) fn invalid(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}
