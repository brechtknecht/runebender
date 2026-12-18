// Copyright 2026 the Runebender Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Weight-axis diagnostics for the open glyph, independent of the active master.

use crate::application::design::recipes::{Group, Row, click, rows::Tone, section_of};
use crate::application::state::workspace::{Mode, WeightPattern, WeightProfile, Workspace};
use runebender::analysis::weight_growth::{GrowthGroup, weight_growth};
use std::sync::Arc;
use xilem::WidgetView;

const TITLE: &str = "Weight Growth";

// Smaller than the chart's displayed tenth of a font unit.
// Mirrored curves and cubic approximations of circles can differ slightly in their normals.
const EDGE_TOLERANCE: f64 = 0.01;

fn same_profile(a: &GrowthGroup, b: &GrowthGroup) -> bool {
    let same_edge = |a: Option<f64>, b: Option<f64>| {
        (a.unwrap_or_default() - b.unwrap_or_default()).abs() <= EDGE_TOLERANCE
    };
    a.samples.len() == b.samples.len()
        && a.samples.iter().zip(&b.samples).all(|((w, x), (v, y))| {
            w == v && same_edge(x.inward, y.inward) && same_edge(x.outward, y.outward)
        })
}

fn summary(shapes: &[Arc<GrowthGroup>]) -> Arc<GrowthGroup> {
    if shapes.len() == 1 {
        return Arc::clone(&shapes[0]);
    }
    let mut combined = (*shapes[0]).clone();
    for shape in &shapes[1..] {
        combined.contours.extend(&shape.contours);
        combined.outline.extend(shape.outline.iter());
        // Combine solid shapes and counters when the absent edge and measured edge are flat.
        // Retain the measured value regardless of which shape appears first.
        for ((_, total), (_, edge)) in combined.samples.iter_mut().zip(&shape.samples) {
            total.inward = total.inward.or(edge.inward);
            total.outward = total.outward.or(edge.outward);
        }
    }
    Arc::new(combined)
}

fn patterns(groups: Vec<GrowthGroup>) -> Vec<WeightPattern> {
    let mut sets: Vec<Vec<Arc<GrowthGroup>>> = Vec::new();
    for group in groups {
        // Require agreement with every member to avoid chaining near matches.
        if let Some(set) = sets
            .iter_mut()
            .find(|set| set.iter().all(|member| same_profile(member, &group)))
        {
            set.push(Arc::new(group));
        } else {
            sets.push(vec![Arc::new(group)]);
        }
    }
    sets.into_iter()
        .map(|shapes| WeightPattern {
            summary: summary(&shapes),
            shapes,
            expanded: false,
        })
        .collect()
}

pub(super) fn section(app: &Workspace) -> Option<impl WidgetView<Workspace> + use<>> {
    if !matches!(app.mode, Mode::Editor(_)) || app.font.master_count() < 2 {
        return None;
    }
    let index = app.font.axes.iter().position(|axis| axis.tag == "wght")?;
    let rows = if app.collapsed.contains(TITLE) {
        Vec::new()
    } else {
        charts(app, index).unwrap_or_else(|message| vec![Row::meta(message.into())])
    };
    Some(section_of(app, TITLE, TITLE, vec![Group::new("", rows)]).mount())
}

fn charts(app: &Workspace, index: usize) -> Result<Vec<Row>, &'static str> {
    let session = &app.session;
    if app.editing_backup_layer() || session.host.is_some() {
        return Err("Select a master layer");
    }
    let layer = session.current_layer().ok_or("No editable contours")?;
    if layer.contours().any(|contour| contour.is_hyper()) {
        return Err("Hyper curves not supported");
    }
    let selected: Vec<_> = layer
        .contours()
        .enumerate()
        .filter_map(|(i, c)| {
            c.points()
                .any(|p| session.selection.contains(&p.id()))
                .then_some(i)
        })
        .collect();
    let mut other_axes = app.axis_values.clone();
    let weight = other_axes.remove(index);
    let revision = app.font.project.document_revision();
    let mut cache = app.weight_profile.borrow_mut();
    if cache.as_ref().is_none_or(|p| {
        p.glyph != session.glyph_name || p.revision != revision || p.other_axes != other_axes
    }) {
        *cache = Some(build_profile(app, index, revision, other_axes)?);
    }
    let profile = cache.as_ref().expect("profile was just computed");
    // Keep the vertical scale fixed across groups, selections and weight-slider motion.
    let extent = profile
        .patterns
        .iter()
        .flat_map(|p| &p.shapes)
        .flat_map(|group| &group.samples)
        .flat_map(|(_, s)| [s.inward, s.outward])
        .flatten()
        .map(f64::abs)
        .fold(1., f64::max);
    let chart = |group: &Arc<GrowthGroup>| Row::WeightGrowth {
        group: Arc::clone(group),
        outline: Arc::clone(&profile.outline),
        weights: profile.weights.clone(),
        weight,
        reference: app.font.axes[index].default,
        extent,
    };
    let mut visible = Vec::new();
    for (i, pattern) in profile.patterns.iter().enumerate() {
        let shapes: Vec<_> = pattern
            .shapes
            .iter()
            .filter(|shape| {
                selected.is_empty() || selected.iter().any(|id| shape.contours.contains(id))
            })
            .cloned()
            .collect();
        if shapes.is_empty() {
            continue;
        }
        let mut rows = vec![if shapes.len() == pattern.shapes.len() {
            chart(&pattern.summary)
        } else {
            chart(&summary(&shapes))
        }];
        if shapes.len() > 1 {
            let open = pattern.expanded;
            rows.push(Row::Disclosure {
                label: "All Shapes".into(),
                tone: Tone::Neutral,
                open,
                on_toggle: click(move |app| {
                    if let Some(profile) = app.weight_profile.get_mut()
                        && let Some(pattern) = profile.patterns.get_mut(i)
                    {
                        pattern.expanded = !pattern.expanded;
                    }
                }),
                rows: if open {
                    shapes.iter().map(chart).collect()
                } else {
                    Vec::new()
                },
            });
        }
        visible.push(rows);
    }
    if visible.is_empty() {
        return Err("No closed contours");
    }
    let mut rows: Vec<_> = visible.drain(..visible.len().min(2)).flatten().collect();
    if !visible.is_empty() {
        const MORE: &str = "Additional Weight Groups";
        rows.push(Row::Disclosure {
            label: if visible.len() == 1 {
                "1 More Pattern".into()
            } else {
                format!("{} More Patterns", visible.len())
            },
            tone: Tone::Neutral,
            open: app.collapsed.contains(MORE),
            on_toggle: click(|app| {
                if !app.collapsed.remove(MORE) {
                    app.collapsed.insert(MORE.into());
                }
            }),
            rows: visible.into_iter().flatten().collect(),
        });
    }
    Ok(rows)
}

fn build_profile(
    app: &Workspace,
    index: usize,
    revision: u64,
    other_axes: Vec<f64>,
) -> Result<WeightProfile, &'static str> {
    let axis = &app.font.axes[index];
    let glyph = &app.session.glyph_name;
    let project = &app.font.project;
    let mut weights = vec![axis.min, axis.default, axis.max];
    for i in 0..app.font.master_count() {
        weights.push(app.font.master_axis_values(i)[index]);
    }
    // Single-axis families can have glyph-local intermediate drawings between full masters.
    if app.font.axes.len() == 1
        && let Ok(intervals) = project.hoi_intervals(glyph)
    {
        for interval in intervals {
            weights.push(axis.design_to_user(interval.lower_location));
            weights.push(axis.design_to_user(interval.upper_location));
        }
    }
    weights.retain(|w| (axis.min..=axis.max).contains(w));
    weights.sort_by(f64::total_cmp);
    weights.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    let mut positions = weights.clone();
    positions.extend(
        axis.map
            .iter()
            .map(|&(w, _)| w)
            .filter(|w| *w > axis.min && *w < axis.max),
    );
    // Sample inside every interval, including short spans and non-linear point trajectories.
    positions.sort_by(f64::total_cmp);
    positions.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    let intervals = positions.clone();
    for pair in intervals.windows(2) {
        positions.extend((1..4).map(|i| pair[0] + (pair[1] - pair[0]) * f64::from(i) / 4.));
    }
    positions.extend((1..12).map(|i| axis.min + (axis.max - axis.min) * f64::from(i) / 12.));
    positions.sort_by(f64::total_cmp);
    positions.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    let mut location = project.preview_location().clone();
    let mut sample = |w| {
        location.insert(axis.name.clone(), axis.user_to_normalized(w));
        project
            .interpolated_contours_at(glyph, &location)
            .map_err(|_| "Incompatible masters")
    };
    let reference = sample(axis.default)?;
    // Bound the synchronous sweep and containment comparisons on imported artwork.
    if reference.len() > 128
        || reference
            .iter()
            .map(Vec::len)
            .sum::<usize>()
            .saturating_mul(positions.len())
            > 100_000
    {
        return Err("Outline too complex");
    }
    let samples = positions
        .into_iter()
        .map(|w| Ok((w, sample(w)?)))
        .collect::<Result<Vec<_>, &str>>()?;
    let groups = weight_growth(&reference, samples).ok_or("Incompatible contours")?;
    let outline = groups
        .iter()
        .flat_map(|group| group.outline.iter())
        .collect();
    Ok(WeightProfile {
        glyph: glyph.clone(),
        revision,
        other_axes,
        weights,
        outline: Arc::new(outline),
        patterns: patterns(groups),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::views::render::panel_resize_tests_support::workspace_for_layout;
    use runebender::analysis::weight_growth::EdgeGrowth;

    fn shape(index: usize, inward: Option<f64>, outward: f64) -> GrowthGroup {
        let mut outline = kurbo::BezPath::new();
        outline.move_to((0., 0.));
        outline.line_to((1., 1.));
        GrowthGroup {
            contours: vec![index],
            outline,
            samples: vec![
                (
                    400.,
                    EdgeGrowth {
                        inward: inward.map(|_| 0.),
                        outward: Some(0.),
                    },
                ),
                (
                    600.,
                    EdgeGrowth {
                        inward,
                        outward: Some(0.),
                    },
                ),
                (
                    700.,
                    EdgeGrowth {
                        inward,
                        outward: Some(outward),
                    },
                ),
            ],
        }
    }

    #[test]
    fn matching_endpoints_do_not_hide_different_intermediate_motion() {
        let a = shape(0, Some(6.), 3.);
        let mut b = shape(1, Some(6.), 3.);
        b.samples[1].1.inward = Some(4.);
        let mut c = shape(2, Some(6.), 3.);
        c.samples[1].1.outward = Some(1.);
        let mut d = shape(3, Some(6.), 3.);
        d.samples[1].1.inward = Some(5.);
        d.samples[1].1.outward = Some(1.);
        assert_eq!(patterns(vec![a, b, c, d]).len(), 4);
    }

    #[test]
    fn measurement_noise_cannot_bridge_distinct_curves() {
        let profiles = patterns(vec![
            shape(0, Some(6.), 3.),
            shape(1, Some(6.008), 3.),
            shape(2, Some(5.992), 3.),
        ]);
        assert_eq!(profiles.len(), 2);
        assert_eq!(profiles[0].summary.contours, [0, 1]);
        assert_eq!(profiles[1].summary.contours, [2]);
    }

    #[test]
    fn identical_profiles_share_a_chart_but_can_be_inspected_separately() {
        let mut app = workspace_for_layout();
        app.open_glyph(app.font.index_of("zero").unwrap());
        let mut profile =
            build_profile(&app, 0, app.font.project.document_revision(), Vec::new()).unwrap();
        let mut groups: Vec<_> = (0..4).map(|i| shape(i, Some(3.728), 3.)).collect();
        groups.extend((4..15).map(|i| shape(i, (i % 3 == 0).then_some(0.), 0.)));
        profile.patterns = patterns(groups);
        *app.weight_profile.get_mut() = Some(profile);
        let rows = charts(&app, 0).unwrap();
        let [
            Row::WeightGrowth { group: frame, .. },
            Row::Disclosure {
                label, on_toggle, ..
            },
            Row::WeightGrowth { group: modules, .. },
            Row::Disclosure {
                label: modules_label,
                ..
            },
        ] = rows.as_slice()
        else {
            panic!("expected two collapsed patterns");
        };
        assert_eq!(label, "All Shapes");
        assert_eq!(modules_label, "All Shapes");
        assert_eq!(frame.contours, [0, 1, 2, 3]);
        assert_eq!(frame.outline.elements().len(), 8);
        assert_eq!(modules.contours.len(), 11);
        assert_eq!(modules.samples[1].1.inward, Some(0.));
        on_toggle(&mut app);
        app.set_axis(0, 650.);
        let expanded = charts(&app, 0).unwrap();
        let [
            Row::WeightGrowth { group, .. },
            Row::Disclosure {
                open: true,
                rows: children,
                ..
            },
            ..,
        ] = expanded.as_slice()
        else {
            panic!("the disclosure must stay open while scrubbing");
        };
        assert!(Arc::ptr_eq(frame, group));
        assert_eq!(children.len(), 4);
        for (i, child) in children.iter().enumerate() {
            let Row::WeightGrowth { group, weight, .. } = child else {
                panic!("expected a shape")
            };
            assert_eq!(group.contours, [i]);
            assert_eq!(*weight, 650.);
        }
        app.set_axis(0, 400.);
        let point = app.session.point_id_at(1, 0).unwrap();
        Arc::make_mut(&mut app.session).replace_point_selection([point]);
        let selected = charts(&app, 0).unwrap();
        let [Row::WeightGrowth { group, .. }] = selected.as_slice() else {
            panic!("expected the selected shape")
        };
        assert_eq!(group.contours, [1]);
    }

    #[test]
    fn weight_growth_tracks_the_slider_through_a_master_snap() {
        let mut app = workspace_for_layout();
        app.open_glyph(app.font.index_of("zero").unwrap());
        let point = |app: &Workspace| {
            app.session
                .current_layer()
                .unwrap()
                .contours()
                .nth(1)
                .unwrap()
                .points()
                .next()
                .unwrap()
                .id()
        };
        let selected = point(&app);
        Arc::make_mut(&mut app.session).replace_point_selection([selected]);
        let revision = app.font.project.document_revision();
        let mut previous = None;
        for value in [400., 512., 700., 600., 400.] {
            app.set_axis(0, value);
            assert!(app.session.selection.contains(&point(&app)));
            let rows = charts(&app, 0).unwrap();
            let [Row::WeightGrowth { group, weight, .. }] = rows.as_slice() else {
                panic!("expected a single chart for the selected counter and its exterior")
            };
            assert_eq!(group.contours, [0, 1]);
            assert_eq!(*weight, value);
            if let Some(last) = previous {
                assert!(Arc::ptr_eq(&last, group));
            }
            previous = Some(Arc::clone(group));
            assert_eq!(app.font.project.document_revision(), revision);
        }
        app.open_glyph(app.font.index_of("space").unwrap());
        assert!(charts(&app, 0).is_err());
    }
}
