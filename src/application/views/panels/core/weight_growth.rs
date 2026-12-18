// Copyright 2026 the Runebender Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Weight-axis diagnostics for the open glyph, independent of the active master.

use crate::application::design::recipes::{Group, Row, click, rows::Tone, section_of};
use crate::application::state::workspace::{Mode, WeightProfile, Workspace};
use runebender::analysis::weight_growth::weight_growth;
use std::sync::Arc;
use xilem::WidgetView;

const TITLE: &str = "Weight Growth";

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
        .groups
        .iter()
        .flat_map(|group| &group.samples)
        .flat_map(|(_, s)| [s.inward, s.outward])
        .flatten()
        .map(f64::abs)
        .fold(1., f64::max);
    let mut rows = Vec::new();
    for group in &profile.groups {
        if selected.is_empty() || selected.iter().any(|id| group.contours.contains(id)) {
            rows.push(Row::WeightGrowth {
                group: Arc::clone(group),
                outline: Arc::clone(&profile.outline),
                weights: profile.weights.clone(),
                weight,
                reference: app.font.axes[index].default,
                extent,
            });
        }
    }
    if rows.is_empty() {
        return Err("No closed contours");
    }
    if rows.len() > 2 {
        const MORE: &str = "Additional Weight Groups";
        let more = rows.split_off(2);
        rows.push(Row::Disclosure {
            label: if more.len() == 1 {
                "1 More Group".into()
            } else {
                format!("{} More Groups", more.len())
            },
            tone: Tone::Neutral,
            open: app.collapsed.contains(MORE),
            on_toggle: click(|app| {
                if !app.collapsed.remove(MORE) {
                    app.collapsed.insert(MORE.into());
                }
            }),
            rows: more,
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
    // Sample the actual interpolator, including non-linear point trajectories.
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
        groups: groups.into_iter().map(Arc::new).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::views::render::panel_resize_tests_support::workspace_for_layout;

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
