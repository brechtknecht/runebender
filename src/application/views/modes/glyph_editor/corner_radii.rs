// Copyright 2026 the Runebender Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The Corner Radii overlay: each fillet's radius and smoothing beside its curve.

use super::*;
use crate::application::design::FILLET_LABEL_GAP;
use masonry::kurbo::{CubicBez, ParamCurve as _, PathSeg, Vec2};
use runebender::font::{FilletAnnotation, FilletShape};

/// How far, in font units, an outline curve's middle may lie from a measured fillet's middle
/// and still be taken as that fillet.
const FILLET_MATCH_TOLERANCE: f64 = 0.5;

impl EditorWidget {
    /// Label every fillet beside its middle, on the side of the corner it rounds.
    ///
    /// The labels use the measurement tag recipe: the fill of selected points where the fillet
    /// shares its centre with its partner across a stroke bend, muted where it fills all the
    /// space its sides allow, so a larger radius or smoothing could not take effect, and the
    /// full text color otherwise.
    pub(super) fn paint_corner_radii(&self, painter: &mut Painter<'_>, affine: Affine) {
        let fillets = self.session.fillet_annotations();
        if fillets.is_empty() {
            return;
        }
        let curves: Vec<CubicBez> = self
            .session
            .outline()
            .segments()
            .filter_map(|segment| match segment {
                PathSeg::Cubic(cubic) => Some(cubic),
                _ => None,
            })
            .collect();
        let pal = &self.palette;
        for FilletAnnotation {
            middle,
            shape,
            concentric,
        } in fillets
        {
            let text = fillet_label(shape);
            let at = affine * middle;
            let outward = fillet_chord_midpoint(&curves, middle)
                .map(|chord| at - affine * chord)
                .filter(|direction| direction.hypot() > 1e-6)
                .map_or(Vec2::new(0.0, -1.0), Vec2::normalize);
            let bounds = self.measure_tag_bounds(Point::ZERO, &text, Anchor::Middle);
            let center = label_center(at, outward, bounds.size(), FILLET_LABEL_GAP);
            // Selected content ink is a neutral in some themes, while the fill of selected points
            // is the canvas highlight in every theme.
            let ink = if concentric {
                pal.role("pointSelected")
            } else if shape.limited {
                pal.text_muted
            } else {
                pal.text
            };
            self.measure_tag(painter, center, &text, ink, Anchor::Middle);
        }
    }
}

/// The label of one fillet: its radius as the Radius field shows it, then its smoothing.
///
/// The radius is a whole number within 0.05 of one and otherwise has one decimal.
/// Smoothing below half a percent is left out, so a circular fillet shows its radius alone.
fn fillet_label(shape: FilletShape) -> String {
    let whole = shape.radius.round();
    let radius = if (shape.radius - whole).abs() < 0.05 {
        format!("{whole}")
    } else {
        format!("{:.1}", shape.radius)
    };
    if shape.smoothing >= 0.005 {
        format!("{radius} · {}%", (shape.smoothing * 100.0).round())
    } else {
        radius
    }
}

/// The midpoint of the chord of the outline curve whose middle is `middle`, in font units.
///
/// A fillet bulges from its chord toward the corner it rounds, so the direction from this point
/// to `middle` leads away from the curve on the corner's side.
fn fillet_chord_midpoint(curves: &[CubicBez], middle: Point) -> Option<Point> {
    curves
        .iter()
        .map(|cubic| (cubic, cubic.eval(0.5).distance(middle)))
        .filter(|(_, distance)| *distance <= FILLET_MATCH_TOLERANCE)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(cubic, _)| cubic.p0.midpoint(cubic.p3))
}

/// Where to center a label of `size` so its nearest edge lies `gap` from `at` along `outward`.
///
/// `outward` is a unit vector in screen space.
fn label_center(at: Point, outward: Vec2, size: Size, gap: f64) -> Point {
    let reach = |half: f64, component: f64| {
        if component.abs() > 1e-9 {
            half / component.abs()
        } else {
            f64::INFINITY
        }
    };
    let extent = reach(size.width / 2.0, outward.x).min(reach(size.height / 2.0, outward.y));
    at + outward * (gap + extent)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(radius: f64, smoothing: f64) -> FilletShape {
        FilletShape {
            radius,
            smoothing,
            smoothing_tolerance: 0.0,
            limited: false,
        }
    }

    #[test]
    fn labels_follow_the_radius_field_and_omit_negligible_smoothing() {
        assert_eq!(fillet_label(shape(24.0, 0.0)), "24");
        assert_eq!(fillet_label(shape(24.04, 0.004)), "24");
        assert_eq!(fillet_label(shape(24.3, 0.0)), "24.3");
        assert_eq!(fillet_label(shape(12.0, 0.4)), "12 · 40%");
        assert_eq!(fillet_label(shape(12.0, 0.005)), "12 · 1%");
    }

    #[test]
    fn labels_sit_beyond_the_fillet_on_the_side_of_its_corner() {
        // A quarter fillet from (100, 0) to (0, 100) rounding the corner at the origin.
        let fillet = CubicBez::new((100.0, 0.0), (45.0, 0.0), (0.0, 45.0), (0.0, 100.0));
        let straight = CubicBez::new((300.0, 0.0), (300.0, 30.0), (300.0, 60.0), (300.0, 90.0));
        let middle = fillet.eval(0.5);
        let chord = fillet_chord_midpoint(&[straight, fillet], middle).expect("the fillet");
        assert_eq!(chord, Point::new(50.0, 50.0));
        let outward = (middle - chord).normalize();
        assert!(outward.x < 0.0 && outward.y < 0.0);
        assert!(fillet_chord_midpoint(&[straight], middle).is_none());

        let size = Size::new(40.0, 12.0);
        let up = label_center(Point::ZERO, Vec2::new(0.0, -1.0), size, 6.0);
        assert_eq!(up, Point::new(0.0, -12.0));
        let right = label_center(Point::ZERO, Vec2::new(1.0, 0.0), size, 6.0);
        assert_eq!(right, Point::new(26.0, 0.0));
    }
}
