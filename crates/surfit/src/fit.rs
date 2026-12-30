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

//! 制御点の計算と、全体の反復。

use crate::reparam::{self, Domain, Param};
use crate::surface::Surface;
use crate::{Error, Vec3};
use nalgebra::{DMatrix, Dyn, OMatrix, U3};
use serde::Serialize;
use std::time::Duration;

/// 当てはめの設定。
#[derive(Debug, Clone)]
pub struct FitOptions {
    /// 平均二乗誤差の変化がこの値より小さくなったら収束とみなす。
    pub tolerance: f64,
    /// 反復回数の上限。
    pub max_iterations: usize,
    /// 初期曲面の位置から動かさない自由制御点の番号。
    ///
    /// 境界を固定するには [`Surface::boundary`] を渡す。
    pub fixed: Vec<usize>,
    /// 開いた境界の外側にはみ出す点の扱い。
    pub domain: Domain,
    /// 最大特異値に対する比がこの値以下の特異値を 0 とみなす。
    pub singular_cutoff: f64,
}

impl Default for FitOptions {
    fn default() -> Self {
        Self {
            tolerance: 1e-5,
            max_iterations: 100,
            fixed: Vec::new(),
            domain: Domain::default(),
            singular_cutoff: 1e-8,
        }
    }
}

/// データ点と曲面との二乗距離の集計。
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SquaredError {
    pub mean: f64,
    pub max: f64,
}

impl SquaredError {
    /// 各点と、そのパラメータに対応する曲面上の点との二乗距離を集計する。
    pub fn measure(surface: &Surface, points: &[Vec3], params: &[Param]) -> Self {
        let (mut sum, mut max) = (0.0, 0.0_f64);
        for (x, &[u, v]) in points.iter().zip(params) {
            let d = (surface.point(u, v) - x).norm_squared();
            sum += d;
            max = max.max(d);
        }
        Self {
            mean: sum / points.len() as f64,
            max,
        }
    }
}

/// 1 回の反復（制御点の計算 → 再パラメータ化）が終わった時点の状態。
#[derive(Debug, Clone)]
pub struct Step {
    pub surface: Surface,
    pub params: Vec<Param>,
    pub error: SquaredError,
    /// 特異値を打ち切った数。0 でなければ、点が足りず決めきれない自由度が残っている。
    pub truncated: usize,
    pub fit_time: Duration,
    pub reparam_time: Duration,
}

/// 当てはめの結果。
#[derive(Debug, Clone)]
pub struct FitResult {
    /// 0 番目は初期曲面とその初期パラメータ化。以降は各反復の結果。
    pub steps: Vec<Step>,
    pub converged: bool,
}

impl FitResult {
    /// 最後の反復の結果。
    pub fn last(&self) -> &Step {
        self.steps.last().expect("初期状態が必ず含まれる")
    }

    /// 反復回数。
    pub fn iterations(&self) -> usize {
        self.steps.len() - 1
    }

    /// 当てはめと再パラメータ化に要した時間の合計。
    pub fn elapsed(&self) -> Duration {
        self.steps.iter().map(|s| s.fit_time + s.reparam_time).sum()
    }
}

/// 点群に曲面を当てはめる。
///
/// `initial` に対して初期パラメータ化を行い、以後は制御点の計算と再パラメータ化を
/// 平均二乗誤差が変化しなくなるまで繰り返す。所要時間は測らない（0 になる）。
pub fn fit(points: &[Vec3], initial: Surface, options: &FitOptions) -> Result<FitResult, Error> {
    fit_timed(points, initial, options, &|| Duration::ZERO)
}

/// 段階ごとの所要時間も測りながら、[`fit`] と同じ当てはめを行う。
///
/// `clock` は、決まった時点からの経過時間を返す関数。使える時計は動かす環境によって違う
/// ので、呼び出し側が用意する。
pub fn fit_timed(
    points: &[Vec3],
    initial: Surface,
    options: &FitOptions,
    clock: &dyn Fn() -> Duration,
) -> Result<FitResult, Error> {
    if points.is_empty() {
        return Err(Error::invalid("データ点がありません"));
    }
    if !points.iter().all(|p| p.iter().all(|x| x.is_finite())) {
        return Err(Error::invalid("データ点に有限でない値が含まれています"));
    }

    let start = clock();
    let params = reparam::initial_parameters(&initial, points, options.domain);
    let error = SquaredError::measure(&initial, points, &params);
    let mut steps = vec![Step {
        surface: initial,
        params,
        error,
        truncated: 0,
        fit_time: Duration::ZERO,
        reparam_time: clock().saturating_sub(start),
    }];

    let mut converged = false;
    while steps.len() <= options.max_iterations && !converged {
        let previous = &steps[steps.len() - 1];

        let start = clock();
        let solution = fit_controls(
            &previous.surface,
            points,
            &previous.params,
            &options.fixed,
            options.singular_cutoff,
        )?;
        let fit_time = clock().saturating_sub(start);

        let start = clock();
        let params =
            reparam::reparameterize(&solution.surface, points, &previous.params, options.domain);
        let reparam_time = clock().saturating_sub(start);

        let error = SquaredError::measure(&solution.surface, points, &params);
        converged = (error.mean - previous.error.mean).abs() < options.tolerance;
        steps.push(Step {
            surface: solution.surface,
            params,
            error,
            truncated: solution.truncated,
            fit_time,
            reparam_time,
        });
    }
    Ok(FitResult { steps, converged })
}

/// [`fit_controls`] の結果。
#[derive(Debug, Clone)]
pub struct ControlSolution {
    pub surface: Surface,
    /// 0 とみなして打ち切った特異値の数。
    pub truncated: usize,
}

/// パラメータを固定し、二乗距離の和 `Σ|x_r - S(u_r)|²` を最小にする制御点を求める。
///
/// 重み関数の値を並べた計画行列 `A` を特異値分解し、`x, y, z` 成分を同時に解く。
/// `fixed` に挙げた自由制御点は `current` の値のまま動かさない。
///
/// 解くのは制御点そのものではなく、`current` からの変位 `ΔC` についての
/// `A ΔC ≈ X - A C` である。`A` の階数が足りていれば最小二乗解は変わらない。足りない
/// ときは、決めきれない自由度が原点へ引き寄せられる代わりに、直前の形を保つ。
pub fn fit_controls(
    current: &Surface,
    points: &[Vec3],
    params: &[Param],
    fixed: &[usize],
    singular_cutoff: f64,
) -> Result<ControlSolution, Error> {
    if points.len() != params.len() {
        return Err(Error::invalid("データ点とパラメータの数が一致しません"));
    }
    let coefficients = current.coefficients();
    let mut column_of = vec![None; coefficients.len()];
    let mut unknowns = Vec::new();
    for (index, slot) in column_of.iter_mut().enumerate() {
        if !fixed.contains(&index) {
            *slot = Some(unknowns.len());
            unknowns.push(index);
        }
    }
    if let Some(index) = fixed.iter().find(|&&i| i >= coefficients.len()) {
        return Err(Error::invalid(format!(
            "固定する制御点の番号 {index} が範囲外です"
        )));
    }
    if unknowns.is_empty() {
        return Ok(ControlSolution {
            surface: current.clone(),
            truncated: 0,
        });
    }

    let (u_axis, v_axis) = (current.u_axis(), current.v_axis());
    let stride = v_axis.free_count();
    let mut design = DMatrix::<f64>::zeros(points.len(), unknowns.len());
    let mut residual = OMatrix::<f64, Dyn, U3>::zeros(points.len());
    for (row, (x, &[u, v])) in points.iter().zip(params).enumerate() {
        let v_weights = v_axis.weights(v);
        for &(a, wa) in &u_axis.weights(u) {
            for &(b, wb) in &v_weights {
                if let Some(column) = column_of[a * stride + b] {
                    design[(row, column)] += wa * wb;
                }
            }
        }
        residual.set_row(row, &(x - current.point(u, v)).transpose());
    }

    let (delta, truncated) = least_squares(design, residual, singular_cutoff);
    let mut updated = coefficients.to_vec();
    for (column, &index) in unknowns.iter().enumerate() {
        updated[index] += delta.row(column).transpose();
    }
    Ok(ControlSolution {
        surface: current.with_coefficients(updated)?,
        truncated,
    })
}

/// 特異値分解による線形最小二乗解と、打ち切った特異値の数。
///
/// `A = U W Vᵀ` として `X = V W⁻¹ Uᵀ B` を求める。`cutoff × 最大特異値` 以下の
/// 特異値については、逆数を無限大ではなく 0 とする。
fn least_squares(
    a: DMatrix<f64>,
    b: OMatrix<f64, Dyn, U3>,
    cutoff: f64,
) -> (OMatrix<f64, Dyn, U3>, usize) {
    // 行数が多いときは、先に QR 分解で正方行列に縮めておくと速い。特異値は変わらない。
    let (a, b) = if a.nrows() > a.ncols() {
        let qr = a.qr();
        (qr.r(), qr.q().tr_mul(&b))
    } else {
        (a, b)
    };
    let svd = a.svd(true, true);
    let (u, vt) = (svd.u.expect("U を要求した"), svd.v_t.expect("V を要求した"));
    let threshold = cutoff * svd.singular_values.max();
    let mut projected = u.tr_mul(&b);
    let mut truncated = 0;
    for (mut row, &w) in projected.row_iter_mut().zip(&svd.singular_values) {
        if w > threshold {
            row /= w;
        } else {
            row.fill(0.0);
            truncated += 1;
        }
    }
    (vt.tr_mul(&projected), truncated)
}

/// 関数 `f(u, v)` を近似する曲面を最小二乗法で作る。
///
/// 円筒のように式で書ける形から初期曲面を作るのに使う。
pub fn approximate(
    u: crate::Axis,
    v: crate::Axis,
    f: impl Fn(f64, f64) -> Vec3,
) -> Result<Surface, Error> {
    let samples = |axis: &crate::Axis| -> Vec<f64> {
        let count = 2 * axis.degree() + 1;
        axis.knots()
            .windows(2)
            .flat_map(|w| {
                let (start, span) = (w[0], w[1] - w[0]);
                (0..=count).map(move |i| start + span * i as f64 / count as f64)
            })
            .collect()
    };
    let vs = samples(&v);
    let params: Vec<Param> = samples(&u)
        .into_iter()
        .flat_map(|s| vs.iter().map(move |&t| [s, t]))
        .collect();
    let points: Vec<Vec3> = params.iter().map(|&[s, t]| f(s, t)).collect();
    let zero = vec![Vec3::zeros(); u.free_count() * v.free_count()];
    let blank = Surface::new(u, v, zero)?;
    Ok(fit_controls(&blank, &points, &params, &[], 1e-12)?.surface)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{samples, shapes};
    use std::f64::consts::PI;

    #[test]
    fn recovers_a_surface_from_exact_samples() {
        let base = shapes::plane([0.0, 2.0], [0.0, 3.0], 0.0, 3, [2, 2]).unwrap();
        let mut random = samples::Random::new(1);
        let target = base
            .with_coefficients(
                base.coefficients()
                    .iter()
                    .map(|c| c + Vec3::from_fn(|_, _| random.uniform(-0.3, 0.3)))
                    .collect(),
            )
            .unwrap();
        let params: Vec<Param> = (0..300)
            .map(|_| [random.uniform(0.0, 2.0), random.uniform(0.0, 2.0)])
            .collect();
        let points: Vec<Vec3> = params.iter().map(|&[u, v]| target.point(u, v)).collect();
        let solution = fit_controls(&base, &points, &params, &[], 1e-10).unwrap();
        assert_eq!(solution.truncated, 0);
        for (a, b) in solution
            .surface
            .coefficients()
            .iter()
            .zip(target.coefficients())
        {
            assert!((a - b).norm() < 1e-9);
        }
    }

    #[test]
    fn solution_satisfies_the_normal_equations_with_fixed_controls() {
        let base = shapes::plane([-PI, PI], [-PI, PI], 0.0, 3, [2, 2]).unwrap();
        let points = samples::sine_product(12);
        let params = reparam::initial_parameters(&base, &points, Domain::Extend);
        let fixed = base.boundary();
        let fitted = fit_controls(&base, &points, &params, &fixed, 1e-10)
            .unwrap()
            .surface;
        for &index in &fixed {
            assert_eq!(fitted.coefficients()[index], base.coefficients()[index]);
        }
        // 未知の制御点については残差が重み関数と直交する。
        let stride = base.v_axis().free_count();
        let mut projection = vec![Vec3::zeros(); base.coefficients().len()];
        for (x, &[u, v]) in points.iter().zip(&params) {
            let r = x - fitted.point(u, v);
            for &(a, wa) in &base.u_axis().weights(u) {
                for &(b, wb) in &base.v_axis().weights(v) {
                    projection[a * stride + b] += r * (wa * wb);
                }
            }
        }
        for (index, p) in projection.iter().enumerate() {
            assert!(fixed.contains(&index) || p.norm() < 1e-9);
        }
    }

    #[test]
    fn underdetermined_problems_keep_the_previous_shape() {
        let base = shapes::plane([0.0, 1.0], [0.0, 1.0], 5.0, 3, [2, 2]).unwrap();
        // 1 枚のパッチの中だけに点がある。
        let points = [Vec3::new(0.1, 0.1, 5.2), Vec3::new(0.2, 0.3, 5.1)];
        let params = reparam::initial_parameters(&base, &points, Domain::Extend);
        let solution = fit_controls(&base, &points, &params, &[], 1e-8).unwrap();
        for (x, &[u, v]) in points.iter().zip(&params) {
            assert!((solution.surface.point(u, v) - x).norm() < 1e-9);
        }
        assert!((solution.surface.point(2.0, 2.0) - Vec3::new(1.0, 1.0, 5.0)).norm() < 1e-9);
    }

    #[test]
    fn invalid_input_is_rejected() {
        let base = || shapes::plane([0.0, 1.0], [0.0, 1.0], 0.0, 3, [1, 1]).unwrap();
        let options = FitOptions::default();
        assert!(fit(&[], base(), &options).is_err());
        assert!(fit(&[Vec3::new(f64::NAN, 0.0, 0.0)], base(), &options).is_err());
        let options = FitOptions {
            fixed: vec![99],
            ..FitOptions::default()
        };
        assert!(fit(&[Vec3::zeros()], base(), &options).is_err());
    }
}
