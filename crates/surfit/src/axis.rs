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

//! 1 つのパラメータ方向の分割と連続条件。
//!
//! 複数のパッチを滑らかにつなぐと、継ぎ目の制御点は隣の制御点から決まってしまい、
//! 自由に動かせなくなる。[`Axis`] は「独立に決められる制御点（**自由制御点**）」と
//! 「パッチの全制御点」との線形関係を 1 方向について保持する。
//!
//! 曲面はこの関係の `u` 方向と `v` 方向のテンソル積で表せるので、4 枚のパッチが集まる
//! 角の条件（4 点の平均）や円筒状に閉じた位相も、特別扱いせずに得られる。

use crate::Error;
use crate::bernstein;
use serde::{Deserialize, Serialize};

/// 隣り合うパッチの継ぎ目に課す連続条件。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Continuity {
    /// 位置だけが連続（折れ目を許す）。
    C0,
    /// 接線の向きも連続。
    ///
    /// 継ぎ目の制御点を、両隣の制御点の内分点に置く:
    /// `c = (α c⁻ + β c⁺) / (α + β)`、`α : β = 次のスパン : 前のスパン`。
    /// スパンがすべて等しければ `c = (c⁻ + c⁺) / 2`、すなわち C¹ 連続になる。
    #[default]
    G1,
}

/// 1 つのパラメータ方向の構成（次数・分割・開閉・連続条件）。
///
/// パラメータはパッチを通した**大域パラメータ**で扱う。`k` 番目のパッチが長さ
/// `spans[k]` の区間を占め、全体の定義域は `[0, spans の総和]` となる。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "AxisSpec", into = "AxisSpec")]
pub struct Axis {
    spec: AxisSpec,
    /// パッチの境目の大域パラメータ（長さはパッチ数 + 1）。
    knots: Vec<f64>,
    /// 全制御点を自由制御点の線形結合で表したもの。添字は `patch * (degree + 1) + i`。
    controls: Vec<Vec<(usize, f64)>>,
    /// 各自由制御点に対応する `(patch, i)`。
    free: Vec<(usize, usize)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct AxisSpec {
    degree: usize,
    spans: Vec<f64>,
    #[serde(default)]
    closed: bool,
    #[serde(default)]
    continuity: Continuity,
}

impl TryFrom<AxisSpec> for Axis {
    type Error = Error;

    fn try_from(spec: AxisSpec) -> Result<Self, Error> {
        Axis::new(spec.degree, spec.spans, spec.closed, spec.continuity)
    }
}

impl From<Axis> for AxisSpec {
    fn from(axis: Axis) -> Self {
        axis.spec
    }
}

impl Axis {
    /// 軸を作る。`spans` は各パッチが占めるパラメータ区間の長さ。
    pub fn new(
        degree: usize,
        spans: Vec<f64>,
        closed: bool,
        continuity: Continuity,
    ) -> Result<Self, Error> {
        if spans.is_empty() {
            return Err(Error::invalid("パッチ数は 1 以上が必要です"));
        }
        if !spans.iter().all(|h| h.is_finite() && *h > 0.0) {
            return Err(Error::invalid("スパンは正の有限値でなければなりません"));
        }
        let min_degree = match continuity {
            Continuity::C0 => 1,
            Continuity::G1 => 2,
        };
        if degree < min_degree {
            return Err(Error::invalid(format!(
                "連続条件 {continuity:?} には {min_degree} 次以上が必要です（指定: {degree} 次）"
            )));
        }

        let mut knots = vec![0.0];
        for h in &spans {
            knots.push(knots[knots.len() - 1] + h);
        }

        // 自由制御点に番号を振る。継ぎ目の点は、G1 なら内側の点から決まるので飛ばし、
        // C0 なら左側のパッチの終点を代表とする。
        let patches = spans.len();
        let mut free = Vec::new();
        for k in 0..patches {
            for i in 0..=degree {
                let joint_before = i == 0 && (k > 0 || closed);
                let joint_after = i == degree && (k + 1 < patches || closed);
                if joint_before || (joint_after && continuity == Continuity::G1) {
                    continue;
                }
                free.push((k, i));
            }
        }
        let index_of = |k: usize, i: usize| -> usize {
            free.iter()
                .position(|&f| f == (k, i))
                .expect("継ぎ目以外の制御点は自由制御点である")
        };
        // `k` 番目と `k + 1` 番目のパッチの継ぎ目。
        let joint = |k: usize| -> Vec<(usize, f64)> {
            match continuity {
                Continuity::C0 => vec![(index_of(k, degree), 1.0)],
                Continuity::G1 => {
                    let next = (k + 1) % patches;
                    let (before, after) = (spans[k], spans[next]);
                    let total = before + after;
                    vec![
                        (index_of(k, degree - 1), after / total),
                        (index_of(next, 1), before / total),
                    ]
                }
            }
        };
        let mut controls = Vec::with_capacity(patches * (degree + 1));
        for k in 0..patches {
            for i in 0..=degree {
                controls.push(if i == 0 && (k > 0 || closed) {
                    joint((k + patches - 1) % patches)
                } else if i == degree && (k + 1 < patches || closed) {
                    joint(k)
                } else {
                    vec![(index_of(k, i), 1.0)]
                });
            }
        }

        Ok(Self {
            spec: AxisSpec {
                degree,
                spans,
                closed,
                continuity,
            },
            knots,
            controls,
            free,
        })
    }

    /// 等間隔に `patches` 分割した C¹ 連続な軸。
    pub fn uniform(degree: usize, patches: usize, closed: bool) -> Result<Self, Error> {
        Self::new(degree, vec![1.0; patches], closed, Continuity::G1)
    }

    pub fn degree(&self) -> usize {
        self.spec.degree
    }

    pub fn patches(&self) -> usize {
        self.spec.spans.len()
    }

    pub fn spans(&self) -> &[f64] {
        &self.spec.spans
    }

    pub fn is_closed(&self) -> bool {
        self.spec.closed
    }

    pub fn continuity(&self) -> Continuity {
        self.spec.continuity
    }

    /// パッチの境目の大域パラメータ。
    pub fn knots(&self) -> &[f64] {
        &self.knots
    }

    /// 定義域の長さ。
    pub fn length(&self) -> f64 {
        self.knots[self.knots.len() - 1]
    }

    /// 自由制御点の数。
    pub fn free_count(&self) -> usize {
        self.free.len()
    }

    /// 各自由制御点に対応する `(パッチ番号, パッチ内の添字)`。
    pub fn free_controls(&self) -> &[(usize, usize)] {
        &self.free
    }

    /// パッチ `k` の `i` 番目の制御点を、自由制御点の線形結合 `(番号, 重み)` で表す。
    pub fn control(&self, k: usize, i: usize) -> &[(usize, f64)] {
        &self.controls[k * (self.degree() + 1) + i]
    }

    /// 大域パラメータを `(パッチ番号, パッチ内の局所パラメータ)` に変換する。
    ///
    /// 閉じた軸では周期的に折り返す。開いた軸の定義域の外側は端のパッチの延長とみなし、
    /// 局所パラメータが `[0, 1]` の外の値になる。
    pub fn locate(&self, t: f64) -> (usize, f64) {
        let t = self.wrap(t);
        let k = self.knots[1..self.patches()].partition_point(|&knot| knot <= t);
        (k, (t - self.knots[k]) / self.spec.spans[k])
    }

    /// 閉じた軸のパラメータを定義域 `[0, length)` に折り返す。開いた軸では何もしない。
    pub fn wrap(&self, t: f64) -> f64 {
        if self.is_closed() {
            // 負の微小値では rem_euclid が length そのものを返しうる。
            let wrapped = t.rem_euclid(self.length());
            if wrapped < self.length() {
                wrapped
            } else {
                0.0
            }
        } else {
            t
        }
    }

    /// 開いた軸のパラメータを定義域に収める。閉じた軸では折り返す。
    pub fn clamp(&self, t: f64) -> f64 {
        if self.is_closed() {
            self.wrap(t)
        } else {
            t.clamp(0.0, self.length())
        }
    }

    /// 大域パラメータ `t` における各自由制御点の重み関数の値。0 でないものだけを返す。
    pub fn weights(&self, t: f64) -> Vec<(usize, f64)> {
        let (k, local) = self.locate(t);
        let mut weights: Vec<(usize, f64)> = Vec::with_capacity(self.degree() + 3);
        for (i, b) in bernstein::basis(self.degree(), local).iter().enumerate() {
            for &(index, ratio) in self.control(k, i) {
                match weights.iter_mut().find(|(j, _)| *j == index) {
                    Some((_, w)) => *w += b * ratio,
                    None => weights.push((index, b * ratio)),
                }
            }
        }
        weights
    }

    /// パッチ `k` を局所パラメータ `t` で 2 つに分けた軸を返す。
    pub(crate) fn split(&self, k: usize, t: f64) -> Result<Self, Error> {
        if k >= self.patches() {
            return Err(Error::invalid(format!(
                "分割するパッチ {k} がありません（パッチ数: {}）",
                self.patches()
            )));
        }
        if !(t > 0.0 && t < 1.0) {
            return Err(Error::invalid("分割位置は 0 と 1 の間でなければなりません"));
        }
        let mut spans = self.spec.spans.clone();
        let span = spans[k];
        spans.splice(k..=k, [span * t, span * (1.0 - t)]);
        Self::new(self.degree(), spans, self.is_closed(), self.continuity())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_control_counts() {
        // 開いた軸: 各パッチの内側の点と両端。
        assert_eq!(Axis::uniform(3, 1, false).unwrap().free_count(), 4);
        assert_eq!(Axis::uniform(3, 2, false).unwrap().free_count(), 6);
        assert_eq!(Axis::uniform(3, 4, false).unwrap().free_count(), 10);
        // 閉じた軸: 内側の点だけ。
        assert_eq!(Axis::uniform(3, 4, true).unwrap().free_count(), 8);
        let c0 = |closed| Axis::new(3, vec![1.0; 4], closed, Continuity::C0).unwrap();
        assert_eq!(c0(false).free_count(), 13);
        assert_eq!(c0(true).free_count(), 12);
    }

    #[test]
    fn weights_sum_to_one_everywhere() {
        for closed in [false, true] {
            for continuity in [Continuity::C0, Continuity::G1] {
                let axis = Axis::new(3, vec![1.0, 4.0, 2.0], closed, continuity).unwrap();
                for step in -5..80 {
                    let t = step as f64 * 0.1;
                    let sum: f64 = axis.weights(t).iter().map(|(_, w)| w).sum();
                    assert!((sum - 1.0).abs() < 1e-10, "t={t}");
                }
            }
        }
    }

    #[test]
    fn locate_handles_outside_of_the_domain() {
        let open = Axis::new(3, vec![1.0, 4.0], false, Continuity::G1).unwrap();
        assert_eq!(open.locate(-0.5), (0, -0.5));
        assert_eq!(open.locate(1.0), (1, 0.0));
        assert_eq!(open.locate(7.0), (1, 1.5));
        let closed = Axis::new(3, vec![1.0, 4.0], true, Continuity::G1).unwrap();
        assert_eq!(closed.locate(-2.0), (1, 0.5));
        assert_eq!(closed.locate(5.0), (0, 0.0));
        assert_eq!(closed.locate(-1e-300), (0, 0.0));
    }

    #[test]
    fn invalid_axes_are_rejected() {
        assert!(Axis::new(3, vec![], false, Continuity::G1).is_err());
        assert!(Axis::new(3, vec![1.0, 0.0], false, Continuity::G1).is_err());
        assert!(Axis::new(1, vec![1.0, 1.0], false, Continuity::G1).is_err());
        assert!(Axis::new(1, vec![1.0, 1.0], false, Continuity::C0).is_ok());
    }
}
