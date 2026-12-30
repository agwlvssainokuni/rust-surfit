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

//! 点群のテキスト形式の読み書き。
//!
//! 1 行に 1 点、`x y z` を空白またはカンマで区切って書く。4 列目以降は読み飛ばし、空行と
//! `#` 以降は無視する。

use crate::{Error, Vec3};
use std::fmt::Write;

/// テキストから点群を読み取る。
pub fn parse(text: &str) -> Result<Vec<Vec3>, Error> {
    let mut points = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let content = line.split('#').next().unwrap_or_default().trim();
        if content.is_empty() {
            continue;
        }
        let values = content
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|field| !field.is_empty())
            .take(3)
            .map(|field| field.parse::<f64>().ok().filter(|x| x.is_finite()))
            .collect::<Option<Vec<f64>>>();
        match values.as_deref() {
            Some(&[x, y, z]) => points.push(Vec3::new(x, y, z)),
            _ => {
                return Err(Error::invalid(format!(
                    "{} 行目を座標として読めません: {line}",
                    number + 1
                )));
            }
        }
    }
    Ok(points)
}

/// 点群をテキストにする。[`parse`] で元の値に戻せる。
pub fn format(points: &[Vec3]) -> String {
    let mut text = String::new();
    for p in points {
        writeln!(text, "{} {} {}", p.x, p.y, p.z).expect("String への書き込みは失敗しない");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_spaces_commas_and_comments() {
        let text = "# header\n1 2 3\n\n-1.5, 2e-3 ,4  # note\n7\t8\t9 0.1 0.2\n";
        let points = parse(text).unwrap();
        assert_eq!(
            points,
            [
                Vec3::new(1.0, 2.0, 3.0),
                Vec3::new(-1.5, 2e-3, 4.0),
                Vec3::new(7.0, 8.0, 9.0),
            ]
        );
    }

    #[test]
    fn reports_the_offending_line() {
        for bad in ["1 2 3\n4 5\n", "1 2 3\nx y z\n", "1 2 3\n1 2 NaN\n"] {
            let message = parse(bad).unwrap_err().to_string();
            assert!(message.starts_with("2 行目"), "{message}");
        }
    }

    #[test]
    fn round_trip_is_lossless() {
        let points = crate::samples::sine_product(5);
        assert_eq!(parse(&format(&points)).unwrap(), points);
    }
}
