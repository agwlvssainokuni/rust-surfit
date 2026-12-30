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

//! 代表的な形状に対する、当てはめ全体の精度と収束の検査。

use std::f64::consts::PI;
use surfit::samples::{self, Random};
use surfit::{Domain, FitOptions, FitResult, Surface, Vec3, fit, shapes};

fn sine_plane(patches: usize) -> Surface {
    shapes::plane([-PI, PI], [-PI, PI], 0.0, 3, [patches, patches]).unwrap()
}

fn run(points: &[Vec3], initial: Surface, fix_boundary: bool) -> FitResult {
    let options = FitOptions {
        fixed: if fix_boundary {
            initial.boundary()
        } else {
            Vec::new()
        },
        ..FitOptions::default()
    };
    let result = fit::fit(points, initial, &options).unwrap();
    assert!(result.converged);
    result
}

#[test]
fn more_patches_fit_the_sine_surface_better_and_faster() {
    let points = samples::sine_product(24);
    for fix_boundary in [false, true] {
        let results: Vec<FitResult> = (1..=4)
            .map(|k| run(&points, sine_plane(k), fix_boundary))
            .collect();
        for pair in results.windows(2) {
            assert!(pair[1].last().error.mean < pair[0].last().error.mean);
            assert!(pair[1].iterations() <= pair[0].iterations());
        }
        assert!(results[1].last().error.mean < 1e-4);
        assert!(results[3].last().error.mean < 1e-5);
    }
}

#[test]
fn reparameterization_improves_on_the_first_fit() {
    let result = run(&samples::sine_product(24), sine_plane(2), false);
    assert!(result.last().error.mean < result.steps[1].error.mean / 10.0);
}

#[test]
fn fixed_boundary_keeps_the_edge_flat() {
    let result = run(&samples::sine_product(24), sine_plane(2), true);
    let surface = &result.last().surface;
    for i in 0..=20 {
        let t = i as f64 * 0.1;
        for p in [
            surface.point(t, 0.0),
            surface.point(t, 2.0),
            surface.point(0.0, t),
        ] {
            assert!(p.z.abs() < 1e-9);
        }
    }
}

#[test]
fn sphere_is_fitted_from_a_barrel() {
    let points = samples::sphere(10.0, 24);
    for around in [3, 4, 6] {
        let breaks = shapes::even_breaks(-10.0, 10.0, 2);
        let result = run(
            &points,
            shapes::barrel(10.0, &breaks, 3, around).unwrap(),
            true,
        );
        // 半径 10 に対して、最大でも 0.06 程度のずれに収まる。
        assert!(result.last().error.mean < 1e-3);
        assert!(result.last().error.max < 4e-3);
    }
}

#[test]
fn wine_glass_is_fitted_from_a_cylinder() {
    let tube = || shapes::cylinder(4.0, &samples::WINE_GLASS_BREAKS, 3, 4).unwrap();
    let exact = samples::wine_glass(6, 0.0, &mut Random::new(1));
    assert!(run(&exact, tube(), false).last().error.mean < 1e-3);

    // 測定誤差 ±0.1 を含む場合。誤差の分散は 3 成分で 0.01 なので、その範囲に収まる。
    let mut random = Random::new(1);
    let mut noisy = samples::wine_glass(6, 0.0, &mut random);
    samples::add_noise(&mut noisy, 0.1, &mut random);
    assert!(run(&noisy, tube(), false).last().error.mean < 0.01);
}

#[test]
fn symmetric_copies_bring_a_noisy_fit_closer_to_the_true_shape() {
    let tube = || shapes::cylinder(4.0, &samples::WINE_GLASS_BREAKS, 3, 4).unwrap();
    let truth = samples::wine_glass(12, 0.0, &mut Random::new(1));
    let deviation = |result: &FitResult| {
        let surface = &result.last().surface;
        let params = surfit::reparam::initial_parameters(surface, &truth, Domain::Clamp);
        fit::SquaredError::measure(surface, &truth, &params).mean
    };
    let (mut plain, mut symmetric) = (0.0, 0.0);
    for seed in 1..=3 {
        let mut random = Random::new(seed);
        let mut noisy = samples::wine_glass(6, 0.0, &mut random);
        samples::add_noise(&mut noisy, 0.1, &mut random);
        plain += deviation(&run(&noisy, tube(), false));
        let copies = samples::rotational_copies(&noisy, 4);
        symmetric += deviation(&run(&copies, tube(), false));
    }
    assert!(symmetric < plain, "対称化あり {symmetric}, なし {plain}");
}

#[test]
fn splitting_a_converged_surface_allows_a_closer_fit() {
    let points = samples::sine_product(24);
    let coarse = run(&points, sine_plane(1), false);
    let split = coarse
        .last()
        .surface
        .split_u(0, 0.5)
        .and_then(|s| s.split_v(0, 0.5))
        .unwrap();
    let fine = run(&points, split, false);
    assert!((fine.steps[0].error.mean - coarse.last().error.mean).abs() < 1e-6);
    assert!(fine.last().error.mean < coarse.last().error.mean / 2.0);
}

#[test]
fn clamped_domain_keeps_every_parameter_inside() {
    let mut random = Random::new(4);
    let mut points = samples::wine_glass(6, 0.5, &mut random);
    samples::add_noise(&mut points, 0.2, &mut random);
    let initial = shapes::cylinder(4.0, &samples::WINE_GLASS_BREAKS, 3, 4).unwrap();
    let options = FitOptions {
        domain: Domain::Clamp,
        ..FitOptions::default()
    };
    let result = fit::fit(&points, initial, &options).unwrap();
    for step in &result.steps {
        let height = step.surface.v_axis().length();
        assert!(step.params.iter().all(|[_, v]| (0.0..=height).contains(v)));
    }
}
