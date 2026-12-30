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

//! 文書に貼るための静止図（SVG）。

use crate::{Comparison, Scene};
use std::fmt::Write;
use surfit::fit::Step;
use surfit::{Surface, Vec3};

const FONT: &str = "system-ui, -apple-system, 'Segoe UI', sans-serif";
const INK: &str = "#191919";
const INK_SECONDARY: &str = "#666666";
const GRID: &str = "#e7e7e7";
const BASELINE: &str = "#c2c2c2";
const POINT: &str = "#257de0";
const RESIDUAL: &str = "#f47230";

/// 平行投影の視点。
#[derive(Debug, Clone, Copy)]
pub struct View {
    /// 視線の方位角（度）。
    pub azimuth: f64,
    /// 視線の仰角（度）。
    pub elevation: f64,
}

impl Default for View {
    fn default() -> Self {
        Self {
            azimuth: -60.0,
            elevation: 30.0,
        }
    }
}

impl View {
    /// 画面の右・上・手前を向く単位ベクトル。
    fn basis(&self) -> [Vec3; 3] {
        let (sa, ca) = self.azimuth.to_radians().sin_cos();
        let (se, ce) = self.elevation.to_radians().sin_cos();
        [
            Vec3::new(-sa, ca, 0.0),
            Vec3::new(-se * ca, -se * sa, ce),
            Vec3::new(ce * ca, ce * sa, se),
        ]
    }
}

const PANEL: f64 = 260.0;
const CAPTION: f64 = 28.0;

/// 当てはめの過程を「データ点・初期パラメータ化・1 回目の当てはめ・収束」の 4 枚で示す。
pub fn stages(scene: &Scene, view: View) -> String {
    let steps: Vec<&Step> = scene.stages.iter().flat_map(|r| &r.steps).collect();
    let iterations: usize = scene.stages.iter().map(|r| r.iterations()).sum();
    let (first, last) = (steps[0], steps[steps.len() - 1]);
    let mut panels = vec![
        ("データ点".to_string(), None),
        ("初期曲面とパラメータ化".to_string(), Some(first)),
    ];
    if steps.len() > 1 {
        panels.push(("1 回目の当てはめ".to_string(), Some(steps[1])));
        panels.push((format!("{iterations} 回の反復後"), Some(last)));
    }

    // すべての図を同じ縮尺でそろえる。
    let axes = view.basis();
    let project = |p: &Vec3| Vec3::new(p.dot(&axes[0]), p.dot(&axes[1]), p.dot(&axes[2]));
    let mut low = Vec3::repeat(f64::INFINITY);
    let mut high = Vec3::repeat(f64::NEG_INFINITY);
    let outlines = panels
        .iter()
        .filter_map(|(_, step)| *step)
        .flat_map(|step| tessellate(&step.surface).into_iter().flatten());
    for p in outlines.chain(scene.points.iter().copied()) {
        let q = project(&p);
        low = low.inf(&q);
        high = high.sup(&q);
    }
    let center = (low + high) / 2.0;
    let size = (high - low).xy().max().max(f64::MIN_POSITIVE);
    let scale = (PANEL - 24.0) / size;

    let (width, height) = (PANEL * panels.len() as f64, PANEL + CAPTION);
    let mut svg = open_svg(width, height, &scene.title);
    writeln!(
        svg,
        "<style>polygon{{stroke:#8c8c8c;stroke-width:.4;stroke-linejoin:round}}\
         .clear polygon{{fill-opacity:.35;stroke-opacity:.5}}\
         line{{stroke:{RESIDUAL};stroke-width:.8}}circle{{fill:{POINT}}}</style>"
    )
    .expect("String への書き込みは失敗しない");
    for (index, (caption, step)) in panels.iter().enumerate() {
        let origin = (PANEL * (index as f64 + 0.5), CAPTION + PANEL / 2.0);
        let place = |p: &Vec3| {
            let q = project(p) - center;
            (origin.0 + q.x * scale, origin.1 - q.y * scale, q.z)
        };
        text(&mut svg, origin.0, 18.0, 13.0, INK, "middle", caption);
        // 初期曲面は点を覆い隠すことが多いので、裏側が見えるように透かす。
        let translucent = index == 1;
        draw_scene(
            &mut svg,
            &scene.points,
            *step,
            translucent,
            &axes,
            size,
            place,
        );
    }
    svg.push_str("</svg>\n");
    svg
}

const CELLS: usize = 6;

/// 各パッチを `CELLS × CELLS` の四角形に分ける。
fn tessellate(surface: &Surface) -> Vec<[Vec3; 4]> {
    let (u, v) = (surface.u_axis(), surface.v_axis());
    let grid = |axis: &surfit::Axis| -> Vec<f64> {
        let mut ts: Vec<f64> = axis
            .knots()
            .windows(2)
            .flat_map(|w| {
                let (start, span) = (w[0], w[1] - w[0]);
                (0..CELLS).map(move |i| start + span * i as f64 / CELLS as f64)
            })
            .collect();
        ts.push(axis.length());
        ts
    };
    let (us, vs) = (grid(u), grid(v));
    let mut quads = Vec::with_capacity((us.len() - 1) * (vs.len() - 1));
    for s in us.windows(2) {
        for t in vs.windows(2) {
            quads.push([
                surface.point(s[0], t[0]),
                surface.point(s[1], t[0]),
                surface.point(s[1], t[1]),
                surface.point(s[0], t[1]),
            ]);
        }
    }
    quads
}

/// 面・点・残差線を、奥にあるものから順に描く。
fn draw_scene(
    svg: &mut String,
    points: &[Vec3],
    step: Option<&Step>,
    translucent: bool,
    axes: &[Vec3; 3],
    size: f64,
    place: impl Fn(&Vec3) -> (f64, f64, f64),
) {
    let mut items: Vec<(f64, String)> = Vec::new();
    // 曲面上の点が面に半分埋もれないように、わずかに手前へ寄せる。
    let lift = size * 0.02;
    if let Some(step) = step {
        // 右上の手前から照らす。面の裏表は区別しない。
        let light = (axes[0] * 0.4 + axes[1] * 0.7 + axes[2]).normalize();
        for quad in tessellate(&step.surface) {
            let corners: Vec<_> = quad.iter().map(&place).collect();
            let normal = (quad[2] - quad[0]).cross(&(quad[3] - quad[1]));
            let brightness = normal
                .try_normalize(1e-12)
                .map_or(1.0, |n| n.dot(&light).abs());
            let level = (150.0 + 95.0 * brightness).round() as u8;
            let depth = corners.iter().map(|c| c.2).sum::<f64>() / 4.0;
            let mut path = String::new();
            for (x, y, _) in &corners {
                write!(path, "{x:.1},{y:.1} ").expect("String への書き込みは失敗しない");
            }
            items.push((
                depth,
                format!(
                    "<polygon points=\"{}\" fill=\"rgb({level},{level},{level})\"/>",
                    path.trim_end()
                ),
            ));
        }
        for (x, &[u, v]) in points.iter().zip(&step.params) {
            let (a, b) = (place(x), place(&step.surface.point(u, v)));
            if (a.0 - b.0).hypot(a.1 - b.1) > 1.5 {
                items.push((
                    (a.2 + b.2) / 2.0 + lift,
                    format!(
                        "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\"/>",
                        a.0, a.1, b.0, b.1
                    ),
                ));
            }
        }
    }
    for x in points {
        let (cx, cy, depth) = place(x);
        items.push((
            depth + lift,
            format!("<circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"1.6\"/>"),
        ));
    }
    items.sort_by(|a, b| a.0.total_cmp(&b.0));

    // SVG の <style> は文書全体に効くので、図ごとの違いはクラスで切り替える。
    let class = if translucent { "clear" } else { "solid" };
    writeln!(svg, "<g class=\"{class}\">").expect("String への書き込みは失敗しない");
    for (_, item) in items {
        svg.push_str(&item);
        svg.push('\n');
    }
    svg.push_str("</g>\n");
}

/// 順序のある系列に使う濃淡（少ない側 → 多い側）。
const ORDINAL: [&str; 4] = ["#84b9f3", "#338ced", "#1b64be", "#0e3d7e"];
/// 順序のない系列に使う色。
const CATEGORICAL: [&str; 3] = ["#257de0", "#f47230", "#00b894"];

/// 平均二乗誤差が反復ごとに減る様子を、対数目盛の折れ線で比較する。
///
/// 静止図では色数を抑えるため、描くのは最初の 4 系列（順序がなければ 3 系列）までとする。
pub fn convergence(comparison: &Comparison) -> String {
    let colors: &[&str] = if comparison.ordered {
        &ORDINAL
    } else {
        &CATEGORICAL
    };
    let series: Vec<(&str, &str, Vec<f64>)> = comparison
        .runs
        .iter()
        .zip(colors)
        .map(|(run, color)| {
            let errors = run.result.steps[1..].iter().map(|s| s.error.mean);
            (run.label.as_str(), *color, errors.collect())
        })
        .collect();

    let (width, height) = (560.0, 340.0);
    let (left, right, top, bottom) = (64.0, 24.0, 86.0, 48.0);
    let values = || series.iter().flat_map(|s| s.2.iter().copied());
    let positive_min = values().filter(|x| *x > 0.0).fold(f64::INFINITY, f64::min);
    let low = positive_min.min(1.0).log10().floor();
    let high = values()
        .fold(positive_min, f64::max)
        .log10()
        .ceil()
        .max(low + 1.0);
    let longest = series.iter().map(|s| s.2.len()).max().unwrap_or(1).max(2);

    let x_at = |i: usize| left + (width - left - right) * i as f64 / (longest - 1) as f64;
    let level =
        |exponent: f64| height - bottom - (height - top - bottom) * (exponent - low) / (high - low);
    let y_at = |value: f64| level(value.max(positive_min).log10());

    let mut svg = open_svg(width, height, &comparison.title);
    text(&mut svg, 16.0, 24.0, 14.0, INK, "start", &comparison.title);
    let mut cursor = 16.0;
    for (label, color, _) in &series {
        writeln!(
            svg,
            "<line x1=\"{cursor}\" x2=\"{}\" y1=\"46\" y2=\"46\" stroke=\"{color}\" \
             stroke-width=\"2\" stroke-linecap=\"round\"/>",
            cursor + 16.0
        )
        .expect("String への書き込みは失敗しない");
        text(
            &mut svg,
            cursor + 22.0,
            50.0,
            12.0,
            INK_SECONDARY,
            "start",
            label,
        );
        cursor += 44.0 + text_width(label, 12.0);
    }

    let mut decade = low as i32;
    while decade <= high as i32 {
        let y = level(f64::from(decade));
        let color = if decade == low as i32 { BASELINE } else { GRID };
        writeln!(
            svg,
            "<line x1=\"{left}\" x2=\"{}\" y1=\"{y:.1}\" y2=\"{y:.1}\" stroke=\"{color}\"/>",
            width - right
        )
        .expect("String への書き込みは失敗しない");
        writeln!(
            svg,
            "<text x=\"{}\" y=\"{:.1}\" font-size=\"11\" fill=\"{INK_SECONDARY}\" \
             text-anchor=\"end\">10<tspan dy=\"-4\" font-size=\"8\">{decade}</tspan></text>",
            left - 8.0,
            y + 4.0
        )
        .expect("String への書き込みは失敗しない");
        decade += 1;
    }
    let every = (longest / 10 + 1).max(1);
    for i in (0..longest).step_by(every) {
        let label = (i + 1).to_string();
        text(
            &mut svg,
            x_at(i),
            height - bottom + 18.0,
            11.0,
            INK_SECONDARY,
            "middle",
            &label,
        );
    }
    let middle = (left + width - right) / 2.0;
    text(
        &mut svg,
        middle,
        height - 10.0,
        11.0,
        INK_SECONDARY,
        "middle",
        "反復回数",
    );
    text(
        &mut svg,
        left,
        top - 12.0,
        11.0,
        INK_SECONDARY,
        "middle",
        "平均二乗誤差",
    );

    for (_, color, errors) in &series {
        let path: Vec<String> = errors
            .iter()
            .enumerate()
            .map(|(i, &e)| format!("{:.1},{:.1}", x_at(i), y_at(e)))
            .collect();
        writeln!(
            svg,
            "<polyline points=\"{}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"2\" \
             stroke-linejoin=\"round\" stroke-linecap=\"round\"/>",
            path.join(" ")
        )
        .expect("String への書き込みは失敗しない");
        if let Some(&end) = errors.last() {
            writeln!(
                svg,
                "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"4\" fill=\"{color}\" stroke=\"#ffffff\" \
                 stroke-width=\"2\"/>",
                x_at(errors.len() - 1),
                y_at(end)
            )
            .expect("String への書き込みは失敗しない");
        }
    }
    svg.push_str("</svg>\n");
    svg
}

/// 文字列のおおよその表示幅。全角文字は 1 文字分、それ以外は 0.56 文字分とみなす。
fn text_width(text: &str, size: f64) -> f64 {
    text.chars()
        .map(|c| {
            if c.is_ascii() || c == '×' || c == '±' {
                0.56
            } else {
                1.0
            }
        })
        .sum::<f64>()
        * size
}

fn open_svg(width: f64, height: f64, title: &str) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" \
         width=\"{width}\" height=\"{height}\" role=\"img\" font-family=\"{FONT}\">\n\
         <title>{}</title>\n<rect width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>\n",
        escape(title)
    )
}

fn text(svg: &mut String, x: f64, y: f64, size: f64, fill: &str, anchor: &str, content: &str) {
    writeln!(
        svg,
        "<text x=\"{x:.1}\" y=\"{y:.1}\" font-size=\"{size}\" fill=\"{fill}\" \
         text-anchor=\"{anchor}\">{}</text>",
        escape(content)
    )
    .expect("String への書き込みは失敗しない");
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Run;
    use surfit::{FitOptions, fit, samples, shapes};

    fn sine_run(patches: usize) -> Run {
        let points = samples::sine_product(8);
        let initial = shapes::plane([-3.0, 3.0], [-3.0, 3.0], 0.0, 3, [patches; 2]).unwrap();
        Run {
            label: format!("{patches}×{patches}"),
            points: points.len(),
            patches: [patches; 2],
            result: fit::fit(&points, initial, &FitOptions::default()).unwrap(),
        }
    }

    #[test]
    fn stages_draw_every_point_in_every_panel() {
        let points = samples::sine_product(8);
        let scene = Scene::new("A < B", "", points, sine_run(1).result);
        let svg = stages(&scene, View::default());
        assert_eq!(svg.matches("<circle").count(), 4 * 64);
        assert_eq!(svg.matches("<polygon").count(), 3 * CELLS * CELLS);
        assert!(svg.contains("A &lt; B"));
        assert!(!svg.contains("NaN") && !svg.contains("inf"));
    }

    #[test]
    fn convergence_draws_one_line_per_run() {
        let comparison = Comparison {
            title: "比較".into(),
            description: String::new(),
            ordered: true,
            runs: vec![sine_run(1), sine_run(2)],
        };
        let svg = convergence(&comparison);
        assert_eq!(svg.matches("<polyline").count(), 2);
        assert!(!svg.contains("NaN") && !svg.contains("inf"));
    }
}
