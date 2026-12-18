// Copyright 2026 the Runebender Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Estimate where a group of corresponding contours gains ink along the weight axis.
//! A positive displacement follows the normal out of the ink, not the path direction.
//! This measures edge motion, not a stroke width or a prescribed emboldening operation.

use crate::font::{LayerPointType, PreviewContour};
use crate::outline::glyph_paths::append_canonical_points;
use kurbo::{BezPath, ParamCurve as _, ParamCurveDeriv as _, PathSeg, Shape, Vec2};

/// Typical movement of the two sides of a shape, in font units from the default weight.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EdgeGrowth {
    /// Into a counter or toward the middle of a concave shape.
    pub inward: Option<f64>,
    /// Away from the middle of the shape.
    pub outward: Option<f64>,
}

/// One exterior and its directly enclosed, oppositely wound counters.
#[derive(Clone, Debug, PartialEq)]
pub struct GrowthGroup {
    /// Indices into the glyph's contour sequence, exterior first.
    pub contours: Vec<usize>,
    /// Reference outline of this group for identification in the inspector.
    pub outline: BezPath,
    /// User weight and edge motion, in the order supplied to [`weight_growth`].
    pub samples: Vec<(f64, EdgeGrowth)>,
}

fn path(points: &PreviewContour) -> BezPath {
    let mut path = BezPath::new();
    if !points.iter().any(|p| p.point_type == LayerPointType::Move) {
        append_canonical_points(
            &mut path,
            points.iter().map(|p| (p.position, p.point_type)),
            true,
        );
    }
    path
}

fn groups(paths: &[BezPath]) -> Vec<GrowthGroup> {
    let areas: Vec<_> = paths.iter().map(Shape::area).collect();
    let bounds: Vec<_> = paths.iter().map(Shape::bounding_box).collect();
    let mut order: Vec<_> = (0..paths.len())
        .filter(|&i| areas[i].abs() > 1e-9)
        .collect();
    order.sort_by(|&a, &b| areas[b].abs().total_cmp(&areas[a].abs()));
    let mut groups = Vec::<GrowthGroup>::new();
    for i in order {
        // Overlapping strokes of like winding (for example a plus sign) stay separate.
        let parent = groups.iter_mut().rev().find(|group| {
            let j = group.contours[0];
            areas[i].signum() != areas[j].signum()
                && bounds[j].union(bounds[i]) == bounds[j]
                && paths[i].segments().all(|s| {
                    group.outline.contains(s.start()) && group.outline.contains(s.eval(0.5))
                })
        });
        if let Some(group) = parent {
            group.contours.push(i);
            group.outline.extend(paths[i].iter());
        } else {
            groups.push(GrowthGroup {
                contours: vec![i],
                outline: paths[i].clone(),
                samples: Vec::new(),
            });
        }
    }
    groups.sort_by_key(|group| group.contours[0]);
    groups
}

// Weight by arc length so subdividing a corner does not give it more influence than a stem.
fn median(values: &mut [(f64, f64)]) -> Option<f64> {
    values.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut remaining = values.iter().map(|v| v.1).sum::<f64>() * 0.5;
    for &(value, length) in values.iter() {
        remaining -= length;
        if remaining <= 0.0 {
            return Some(value);
        }
    }
    None
}

fn measure(group: &GrowthGroup, reference: &[BezPath], instance: &[BezPath]) -> EdgeGrowth {
    let exterior = group.contours[0];
    let bounds = reference[exterior].bounding_box();
    let origin = bounds.center();
    let next = instance[exterior].bounding_box();
    // A shoulder can grow upward from a fixed baseline.
    // Moving its center of measurement would invent movement on the unchanged inside edge.
    // A rounded terminal may also retract slightly as the far edge grows.
    // When the span changes, use the counter centers to confirm a common translation.
    let counters = group.contours[1..]
        .iter()
        .map(|&i| instance[i].bounding_box().center() - reference[i].bounding_box().center());
    let translation = |a: f64, b: f64, coordinate: fn(Vec2) -> f64| {
        if (a - b).abs() < 1e-6
            || (group.contours.len() > 1
                && a * b > 0.0
                && counters
                    .clone()
                    .all(|c| (coordinate(c) - a.midpoint(b)).abs() < 1e-6))
        {
            a.midpoint(b)
        } else {
            0.0
        }
    };
    let shift = Vec2::new(
        translation(next.x0 - bounds.x0, next.x1 - bounds.x1, |c| c.x),
        translation(next.y0 - bounds.y0, next.y1 - bounds.y1, |c| c.y),
    );
    let winding = reference[exterior].area().signum();
    let mut inward = Vec::new();
    let mut outward = Vec::new();
    for &i in &group.contours {
        for (a, b) in reference[i].segments().zip(instance[i].segments()) {
            let count = if matches!(a, PathSeg::Line(_)) { 1 } else { 5 };
            for sample in 0..count {
                let t = (f64::from(sample) + 0.5) / f64::from(count);
                let tangent = match a {
                    PathSeg::Line(line) => line.p1 - line.p0,
                    PathSeg::Quad(curve) => curve.deriv().eval(t).to_vec2(),
                    PathSeg::Cubic(curve) => curve.deriv().eval(t).to_vec2(),
                };
                let length = tangent.hypot();
                if length <= 1e-9 {
                    continue;
                }
                let normal = Vec2::new(tangent.y, -tangent.x) * (winding / length);
                let position = a.eval(t);
                let displacement = (b.eval(t) - position - shift).dot(normal);
                // A single closed outline can turn back on itself, as in an arch.
                let inside = i != exterior
                    || (group.contours.len() == 1 && (position - origin).dot(normal) < 0.0);
                let side = if inside { &mut inward } else { &mut outward };
                side.push((displacement, length / f64::from(count)));
            }
        }
    }
    EdgeGrowth {
        inward: median(&mut inward),
        outward: median(&mut outward),
    }
}

/// Group closed contours at the reference weight and compare matched curve normals.
///
/// Samples must have corresponding point types and contour order, as supplied by
/// [`crate::font::project::Project::interpolated_contours_at`].
/// The estimate is a length-weighted median, removing translation when both exterior limits
/// move equally or their center shift is confirmed by the counters.
/// Open contours are omitted; incompatible or non-finite samples return `None`.
pub fn weight_growth(
    reference: &[PreviewContour],
    samples: impl IntoIterator<Item = (f64, Vec<PreviewContour>)>,
) -> Option<Vec<GrowthGroup>> {
    let paths: Vec<_> = reference.iter().map(path).collect();
    if paths.iter().any(|p| !p.is_finite()) {
        return None;
    }
    let mut groups = groups(&paths);
    for (weight, contours) in samples {
        if !weight.is_finite()
            || reference.len() != contours.len()
            || reference.iter().zip(&contours).any(|(a, b)| {
                !a.iter()
                    .map(|p| p.point_type)
                    .eq(b.iter().map(|p| p.point_type))
            })
        {
            return None;
        }
        let instance: Vec<_> = contours.iter().map(path).collect();
        if instance
            .iter()
            .zip(&paths)
            .any(|(a, b)| !a.is_finite() || a.segments().count() != b.segments().count())
        {
            return None;
        }
        for group in &mut groups {
            let growth = measure(group, &paths, &instance);
            group.samples.push((weight, growth));
        }
    }
    Some(groups)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::PreviewPoint;

    fn square(radius: f64) -> PreviewContour {
        [
            (-radius, -radius),
            (radius, -radius),
            (radius, radius),
            (-radius, radius),
        ]
        .map(|position| PreviewPoint {
            position: position.into(),
            point_type: LayerPointType::Line,
            smooth: false,
        })
        .into()
    }

    fn ring(outer: f64, inner: f64) -> Vec<PreviewContour> {
        let mut counter = square(inner);
        counter.reverse();
        vec![square(outer), counter]
    }

    #[test]
    fn counters_and_exteriors_grow_in_separate_intervals() {
        let mut bold = ring(78., 50.);
        for point in bold.iter_mut().flatten() {
            point.position += Vec2::new(12., -6.);
        }
        let groups = weight_growth(
            &ring(75., 56.),
            [(400., ring(75., 56.)), (600., ring(75., 50.)), (700., bold)],
        )
        .unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].contours, [0, 1]);
        assert_eq!(
            groups[0].samples[1].1,
            EdgeGrowth {
                inward: Some(6.),
                outward: Some(0.)
            }
        );
        assert_eq!(
            groups[0].samples[2].1,
            EdgeGrowth {
                inward: Some(6.),
                outward: Some(3.)
            }
        );
    }

    #[test]
    fn a_fixed_baseline_does_not_move_the_inner_edge() {
        let arch = |top| {
            [
                (-50., 0.),
                (50., 0.),
                (50., top),
                (40., top),
                (40., 10.),
                (-40., 10.),
                (-40., top),
                (-50., top),
            ]
            .map(|position| PreviewPoint {
                position: position.into(),
                point_type: LayerPointType::Line,
                smooth: false,
            })
            .to_vec()
        };
        let groups = weight_growth(&[arch(40.)], [(700., vec![arch(43.)])]).unwrap();
        assert_eq!(groups[0].samples[0].1.inward, Some(0.));
    }

    #[test]
    fn a_retracting_terminal_is_not_a_translation() {
        let corner = |outer, end| {
            [
                (outer, outer),
                (end, outer),
                (end, 10.),
                (10., 10.),
                (10., end),
                (outer, end),
            ]
            .map(|position| PreviewPoint {
                position: position.into(),
                point_type: LayerPointType::Line,
                smooth: false,
            })
            .to_vec()
        };
        let groups = weight_growth(&[corner(0., 60.)], [(700., vec![corner(-3., 59.5)])]).unwrap();
        let movement = groups[0].samples[0].1;
        assert_eq!(movement.inward, Some(0.));
        assert_eq!(movement.outward, Some(3.));
    }

    #[test]
    fn separate_islands_and_reversed_winding() {
        let mut shapes = ring(40., 20.);
        shapes.push(square(10.));
        for c in &mut shapes {
            c.reverse();
        }
        let mut next = shapes.clone();
        next[2] = square(12.);
        next[2].reverse();
        let groups = weight_growth(&shapes, [(700., next)]).unwrap();
        assert_eq!(groups.len(), 2);
        assert_eq!(
            groups[1].samples[0].1,
            EdgeGrowth {
                inward: None,
                outward: Some(2.)
            }
        );
        assert!(weight_growth(&shapes, [(700., ring(40., 20.))]).is_none());
    }
}
