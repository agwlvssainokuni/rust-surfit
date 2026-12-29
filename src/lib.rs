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
mod clock;
pub mod fit;
pub mod io;
pub mod reparam;
pub mod samples;
pub mod shapes;
pub mod surface;
pub mod viz;

pub use axis::{Axis, Continuity};
pub use fit::{FitOptions, FitResult};
pub use reparam::Domain;
pub use surface::Surface;

/// 3 次元の点・ベクトル。
pub type Vec3 = nalgebra::Vector3<f64>;

/// このクレートのエラー。
#[derive(Debug)]
pub enum Error {
    /// 引数や入力データの内容が不正。
    Invalid(String),
    /// ファイルの読み書きに失敗した。
    Io(std::io::Error),
}

impl Error {
    pub(crate) fn invalid(message: impl Into<String>) -> Self {
        Error::Invalid(message.into())
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Invalid(message) => f.write_str(message),
            Error::Io(error) => write!(f, "入出力エラー: {error}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Invalid(_) => None,
            Error::Io(error) => Some(error),
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Error::Io(error)
    }
}
