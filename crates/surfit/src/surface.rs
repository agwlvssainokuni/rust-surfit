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

//! 連続に接続した複数枚のテンソル積 Bézier 曲面。

use crate::axis::Axis;
use crate::bernstein;
use crate::{Error, Vec3};
use serde::{Deserialize, Serialize};

/// `K × L` 枚のパッチからなる曲面。
///
/// 全体を 1 つの一般化パラメトリック曲面 `S(u, v) = Σ c_i N_i(u, v)` として扱う。
/// `c_i` は自由制御点、`N_i` は連続条件を織り込んだ重み関数である。継ぎ目の制御点は
/// 自由制御点から計算するので、どのような `c_i` を与えても連続条件は必ず満たされる。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "SurfaceSpec", into = "SurfaceSpec")]
pub struct Surface {
    u: Axis,
    v: Axis,
    /// 自由制御点。`(a, b)` 番目は添字 `a * v.free_count() + b`。
    coefficients: Vec<Vec3>,
    /// 継ぎ目も含めた全パッチの制御点。評価用に展開しておく。
    net: Vec<Vec3>,
}

#[derive(Serialize, Deserialize)]
struct SurfaceSpec {
    u: Axis,
    v: Axis,
    coefficients: Vec<Vec3>,
}

impl TryFrom<SurfaceSpec> for Surface {
    type Error = Error;

    fn try_from(spec: SurfaceSpec) -> Result<Self, Error> {
        Surface::new(spec.u, spec.v, spec.coefficients)
    }
}

impl From<Surface> for SurfaceSpec {
    fn from(surface: Surface) -> Self {
        SurfaceSpec {
            u: surface.u,
            v: surface.v,
            coefficients: surface.coefficients,
        }
    }
}

/// 曲面上の点と、大域パラメータについての偏導関数。
#[derive(Debug, Clone, Copy)]
pub struct Derivatives {
    pub point: Vec3,
    pub du: Vec3,
    pub dv: Vec3,
    pub duu: Vec3,
    pub duv: Vec3,
    pub dvv: Vec3,
}

impl Surface {
    /// 自由制御点から曲面を作る。
    pub fn new(u: Axis, v: Axis, coefficients: Vec<Vec3>) -> Result<Self, Error> {
        let expected = u.free_count() * v.free_count();
        if coefficients.len() != expected {
            return Err(Error::invalid(format!(
                "自由制御点は {expected} 個必要です（指定: {} 個）",
                coefficients.len()
            )));
        }
        if !coefficients.iter().all(|c| c.iter().all(|x| x.is_finite())) {
            return Err(Error::invalid("制御点に有限でない値が含まれています"));
        }
        let mut surface = Self {
            u,
            v,
            coefficients,
            net: Vec::new(),
        };
        surface.expand();
        Ok(surface)
    }

    /// 自由制御点だけを置き換えた曲面を返す。
    pub fn with_coefficients(&self, coefficients: Vec<Vec3>) -> Result<Self, Error> {
        Self::new(self.u.clone(), self.v.clone(), coefficients)
    }

    /// すべての制御点を写した曲面を返す。
    ///
    /// Bézier 曲面はアフィン不変なので、`f` が回転・平行移動・拡大縮小などのアフィン変換
    /// なら、曲面そのものを `f` で写した結果と一致する。
    pub fn transformed(&self, f: impl Fn(&Vec3) -> Vec3) -> Result<Self, Error> {
        self.with_coefficients(self.coefficients.iter().map(f).collect())
    }

    fn expand(&mut self) {
        let (m, n) = (self.u.degree(), self.v.degree());
        let columns = self.v.free_count();
        let mut net = Vec::with_capacity(self.patch_count() * (m + 1) * (n + 1));
        for k in 0..self.u.patches() {
            for l in 0..self.v.patches() {
                for i in 0..=m {
                    for j in 0..=n {
                        let mut point = Vec3::zeros();
                        for &(a, wa) in self.u.control(k, i) {
                            for &(b, wb) in self.v.control(l, j) {
                                point += self.coefficients[a * columns + b] * (wa * wb);
                            }
                        }
                        net.push(point);
                    }
                }
            }
        }
        self.net = net;
    }

    pub fn u_axis(&self) -> &Axis {
        &self.u
    }

    pub fn v_axis(&self) -> &Axis {
        &self.v
    }

    pub fn patch_count(&self) -> usize {
        self.u.patches() * self.v.patches()
    }

    /// 自由制御点。
    pub fn coefficients(&self) -> &[Vec3] {
        &self.coefficients
    }

    /// パッチ `(k, l)` の制御点 `c_{i,j}` を `i * (n + 1) + j` の順に並べたもの。
    pub fn patch(&self, k: usize, l: usize) -> &[Vec3] {
        let size = (self.u.degree() + 1) * (self.v.degree() + 1);
        let start = (k * self.v.patches() + l) * size;
        &self.net[start..start + size]
    }

    /// 開いた境界の上にある自由制御点の番号（昇順）。
    ///
    /// これらを固定すると、境界曲線を保ったまま内側だけを当てはめられる。
    pub fn boundary(&self) -> Vec<usize> {
        let (rows, columns) = (self.u.free_count(), self.v.free_count());
        (0..rows * columns)
            .filter(|index| {
                let (a, b) = (index / columns, index % columns);
                (!self.u.is_closed() && (a == 0 || a == rows - 1))
                    || (!self.v.is_closed() && (b == 0 || b == columns - 1))
            })
            .collect()
    }

    /// 曲面上の点 `S(u, v)`。
    pub fn point(&self, u: f64, v: f64) -> Vec3 {
        let (k, s) = self.u.locate(u);
        let (l, t) = self.v.locate(v);
        let bu = bernstein::basis(self.u.degree(), s);
        let bv = bernstein::basis(self.v.degree(), t);
        combine(self.patch(k, l), &bu, &bv)
    }

    /// 曲面上の点と 2 階までの偏導関数。
    pub fn derivatives(&self, u: f64, v: f64) -> Derivatives {
        let (k, s) = self.u.locate(u);
        let (l, t) = self.v.locate(v);
        let [u0, u1, u2] = bernstein::basis_derivatives(self.u.degree(), s);
        let [v0, v1, v2] = bernstein::basis_derivatives(self.v.degree(), t);
        // 局所パラメータでの微分を大域パラメータでの微分に直す。
        let (hu, hv) = (self.u.spans()[k], self.v.spans()[l]);
        let patch = self.patch(k, l);
        Derivatives {
            point: combine(patch, &u0, &v0),
            du: combine(patch, &u1, &v0) / hu,
            dv: combine(patch, &u0, &v1) / hv,
            duu: combine(patch, &u2, &v0) / (hu * hu),
            duv: combine(patch, &u1, &v1) / (hu * hv),
            dvv: combine(patch, &u0, &v2) / (hv * hv),
        }
    }

    /// 単位法線。退化した点（偏導関数が平行または 0）では `None`。
    pub fn normal(&self, u: f64, v: f64) -> Option<Vec3> {
        let d = self.derivatives(u, v);
        d.du.cross(&d.dv).try_normalize(1e-12)
    }

    /// `u` 方向の `k` 番目のパッチ列を、局所パラメータ `t` で 2 つに分割する。
    ///
    /// 曲面の形は変わらず、自由制御点だけが増える。分割した位置に合わせてスパンも
    /// 分けるので、連続条件は分割後もそのまま成り立つ。
    pub fn split_u(&self, k: usize, t: f64) -> Result<Self, Error> {
        let axis = self.u.split(k, t)?;
        let columns = self.v.free_count();
        let coefficients = split_curves(&self.u, &axis, k, t, columns, |a, b| {
            self.coefficients[a * columns + b]
        });
        Self::new(axis, self.v.clone(), coefficients)
    }

    /// `v` 方向の `l` 番目のパッチ列を、局所パラメータ `t` で 2 つに分割する。
    pub fn split_v(&self, l: usize, t: f64) -> Result<Self, Error> {
        let axis = self.v.split(l, t)?;
        let (rows, columns) = (self.u.free_count(), self.v.free_count());
        let transposed = split_curves(&self.v, &axis, l, t, rows, |b, a| {
            self.coefficients[a * columns + b]
        });
        let coefficients = (0..rows * axis.free_count())
            .map(|index| {
                let (a, b) = (index / axis.free_count(), index % axis.free_count());
                transposed[b * rows + a]
            })
            .collect();
        Self::new(self.u.clone(), axis, coefficients)
    }
}

/// 制御点と、各方向の基底関数の値との積和。
fn combine(patch: &[Vec3], bu: &[f64], bv: &[f64]) -> Vec3 {
    let mut sum = Vec3::zeros();
    for (row, wu) in patch.chunks_exact(bv.len()).zip(bu) {
        for (c, wv) in row.iter().zip(bv) {
            sum += c * (wu * wv);
        }
    }
    sum
}

/// 分割前の軸 `before` に沿った `count` 本の曲線を細分割し、分割後の軸 `after` の
/// 自由制御点を `(a, 曲線番号)` の順に並べて返す。
fn split_curves(
    before: &Axis,
    after: &Axis,
    k: usize,
    t: f64,
    count: usize,
    coefficient: impl Fn(usize, usize) -> Vec3,
) -> Vec<Vec3> {
    let mut result = vec![Vec3::zeros(); after.free_count() * count];
    for curve in 0..count {
        let polygon = |patch: usize| -> Vec<Vec3> {
            (0..=before.degree())
                .map(|i| {
                    before
                        .control(patch, i)
                        .iter()
                        .map(|&(a, w)| coefficient(a, curve) * w)
                        .sum()
                })
                .collect()
        };
        let mut polygons: Vec<Vec<Vec3>> = (0..before.patches()).map(polygon).collect();
        let (left, right) = bernstein::subdivide(&polygons[k], t);
        polygons.splice(k..=k, [left, right]);
        for (a, &(patch, i)) in after.free_controls().iter().enumerate() {
            result[a * count + curve] = polygons[patch][i];
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::axis::Continuity;
    use crate::samples::Random;

    fn random_surface(u: Axis, v: Axis, seed: u64) -> Surface {
        let mut random = Random::new(seed);
        let coefficients = (0..u.free_count() * v.free_count())
            .map(|_| Vec3::from_fn(|_, _| random.uniform(-1.0, 1.0)))
            .collect();
        Surface::new(u, v, coefficients).unwrap()
    }

    fn axis(spans: &[f64], closed: bool) -> Axis {
        Axis::new(3, spans.to_vec(), closed, Continuity::G1).unwrap()
    }

    #[test]
    fn weights_agree_with_patch_evaluation() {
        let surface = random_surface(axis(&[1.0, 4.0, 2.0], true), axis(&[2.0, 1.0], false), 1);
        let columns = surface.v_axis().free_count();
        for (u, v) in [(0.3, 0.1), (1.0, 2.0), (6.9, 2.9), (3.3, 3.4), (-1.0, -0.2)] {
            let mut sum = Vec3::zeros();
            for &(a, wa) in &surface.u_axis().weights(u) {
                for &(b, wb) in &surface.v_axis().weights(v) {
                    sum += surface.coefficients()[a * columns + b] * (wa * wb);
                }
            }
            assert!((sum - surface.point(u, v)).norm() < 1e-10);
        }
    }

    #[test]
    fn joints_are_smooth_in_the_global_parameter() {
        let surface = random_surface(axis(&[1.0, 4.0, 2.0], true), axis(&[2.0, 1.0], false), 2);
        let e = 1e-9;
        // 閉じた継ぎ目 (u = 0) と、4 枚のパッチが集まる角 (1, 2) も含める。
        for (u, v) in [(0.0, 0.7), (1.0, 0.7), (5.0, 2.5), (0.4, 2.0), (1.0, 2.0)] {
            let a = surface.derivatives(u - e, v - e);
            let b = surface.derivatives(u + e, v + e);
            assert!((a.point - b.point).norm() < 1e-6);
            assert!((a.du - b.du).norm() < 1e-6);
            assert!((a.dv - b.dv).norm() < 1e-6);
        }
    }

    #[test]
    fn corner_control_is_the_mean_of_its_four_neighbours() {
        let surface = random_surface(axis(&[1.0, 1.0], false), axis(&[1.0, 1.0], false), 3);
        let at = |k, l, i: usize, j: usize| surface.patch(k, l)[i * 4 + j];
        let mean = (at(0, 0, 2, 2) + at(0, 1, 2, 1) + at(1, 0, 1, 2) + at(1, 1, 1, 1)) / 4.0;
        for corner in [
            at(0, 0, 3, 3),
            at(0, 1, 3, 0),
            at(1, 0, 0, 3),
            at(1, 1, 0, 0),
        ] {
            assert!((corner - mean).norm() < 1e-12);
        }
    }

    #[test]
    fn derivatives_match_finite_differences() {
        let surface = random_surface(axis(&[1.0, 4.0], true), axis(&[2.0, 1.0], false), 4);
        let h = 1e-5;
        for (u, v) in [(0.3, 0.4), (2.0, 2.5), (4.0, -0.1)] {
            let d = surface.derivatives(u, v);
            let (up, un) = (surface.derivatives(u + h, v), surface.derivatives(u - h, v));
            let (vp, vn) = (surface.derivatives(u, v + h), surface.derivatives(u, v - h));
            assert!((d.du - (up.point - un.point) / (2.0 * h)).norm() < 1e-6);
            assert!((d.dv - (vp.point - vn.point) / (2.0 * h)).norm() < 1e-6);
            assert!((d.duu - (up.du - un.du) / (2.0 * h)).norm() < 1e-6);
            assert!((d.duv - (vp.du - vn.du) / (2.0 * h)).norm() < 1e-6);
            assert!((d.dvv - (vp.dv - vn.dv) / (2.0 * h)).norm() < 1e-6);
        }
    }

    #[test]
    fn splitting_does_not_change_the_shape() {
        for closed in [false, true] {
            let surface = random_surface(axis(&[1.0, 4.0], closed), axis(&[2.0, 1.0], false), 5);
            let split = surface
                .split_u(1, 0.3)
                .and_then(|s| s.split_u(0, 0.5))
                .and_then(|s| s.split_v(1, 0.6))
                .unwrap();
            assert_eq!(split.patch_count(), 4 * 3);
            for step in 0..200 {
                let u = 5.0 * (step as f64 * 0.377).fract();
                let v = 3.0 * (step as f64 * 0.619).fract();
                assert!((surface.point(u, v) - split.point(u, v)).norm() < 1e-12);
            }
        }
    }

    #[test]
    fn boundary_lists_open_edges_only() {
        let open = random_surface(axis(&[1.0], false), axis(&[1.0], false), 6);
        assert_eq!(open.boundary().len(), 12);
        let tube = random_surface(axis(&[1.0; 4], true), axis(&[1.0; 2], false), 6);
        assert_eq!(tube.boundary().len(), 2 * 8);
    }

    #[test]
    fn json_round_trip() {
        let surface = random_surface(axis(&[1.0, 4.0], true), axis(&[2.0, 1.0], false), 7);
        let text = serde_json::to_string(&surface).unwrap();
        let restored: Surface = serde_json::from_str(&text).unwrap();
        for (a, b) in surface.net.iter().zip(&restored.net) {
            assert!((a - b).norm() < 1e-12);
        }
        assert!(serde_json::from_str::<Surface>(&text.replace("[1.0,4.0]", "[1.0]")).is_err());
    }
}
