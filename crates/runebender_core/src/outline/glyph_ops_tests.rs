// Copyright 2026 the Runebender Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

#![cfg(test)]

//! Geometry regressions run against committed canonical drafts, not the historical UFO editor.
//!
//! `tests/font/variable_project/main.rs` covers identity preservation, atomic failures and persistence.
//! These small fixtures retain the historical geometric expectations independently of that suite.

use std::collections::{HashMap, HashSet};

use kurbo::{Affine, BezPath, Point, Rect, Shape, Vec2};
use norad::{Font, Glyph};

use crate::font::canonical_metadata::{CanonicalFontMetadata, KerningParticipant, KerningSide};
use crate::font::model::glyph_metadata::parse_codepoints;
use crate::font::project::{Project, SourceInput};
use crate::font::variable::{GlyphLayerAddress, LayerId, SourceId};
use crate::font::{LayerEditDraft, LayerPointType, LayerView, PointId};
use crate::outline::{component_ops, glyph_paths};

struct Fixture {
    project: Project,
    layer: LayerId,
}

impl Fixture {
    fn new() -> Self {
        Self::with_glyphs(&["test"])
    }

    fn with_glyphs(names: &[&str]) -> Self {
        let mut font = Font::new();
        for name in names {
            font.default_layer_mut().insert_glyph(Glyph::new(name));
        }
        let project = Project::from_source(SourceInput::from_font(font, "Geometry.ufo".into()))
            .expect("valid fixture");
        let layer = project
            .document_source(SourceId(0))
            .expect("fixture source")
            .default_layer();
        Self { project, layer }
    }

    fn edit<R>(&mut self, edit: impl FnOnce(&mut LayerEditDraft) -> R) -> R {
        self.edit_glyph("test", edit)
    }

    fn edit_glyph<R>(&mut self, glyph: &str, edit: impl FnOnce(&mut LayerEditDraft) -> R) -> R {
        let address = GlyphLayerAddress {
            glyph: glyph.into(),
            layer: self.layer.clone(),
        };
        let mut transaction = self
            .project
            .begin_document_layer_transaction(&address)
            .expect("fixture transaction");
        transaction.draft_mut().set_grid_spacing(2.0);
        let result = edit(transaction.draft_mut());
        self.project
            .commit_document_layer_transaction(transaction)
            .expect("valid geometry edit");
        result
    }

    fn view(&self) -> LayerView<'_> {
        self.project
            .document_layer("test", &self.layer)
            .expect("fixture glyph")
    }

    fn path(&self) -> BezPath {
        glyph_paths::ordinary_layer_contours_to_bezpath(self.view())
    }

    fn points(&self) -> Vec<(PointId, Point)> {
        self.view()
            .contours()
            .flat_map(|contour| contour.points().map(|point| (point.id(), point.position())))
            .collect()
    }

    fn edit_metadata(&mut self, edit: impl FnOnce(&mut CanonicalFontMetadata)) {
        let mut metadata = self.metadata().clone();
        edit(&mut metadata);
        self.project
            .edit_document_source_metadata(SourceId(0), |draft| {
                draft.set_font_metadata(metadata);
                Ok(())
            })
            .expect("valid metadata edit");
    }

    fn metadata(&self) -> &CanonicalFontMetadata {
        self.project
            .document_font_metadata(SourceId(0))
            .expect("fixture metadata")
    }
}

fn rectangle(draft: &mut LayerEditDraft, rect: Rect) -> Vec<PointId> {
    draft.add_shape_contour(rect, false).expect("rectangle").1
}

fn curved_contour(draft: &mut LayerEditDraft) -> crate::font::ContourId {
    let (contour, _) = draft.start_contour(Point::ORIGIN).expect("start");
    draft
        .append_contour_segment(contour, None, Point::new(100.0, 0.0), false)
        .expect("line");
    draft
        .append_contour_segment(
            contour,
            Some([Point::new(130.0, 40.0), Point::new(130.0, 80.0)]),
            Point::new(100.0, 120.0),
            true,
        )
        .expect("curve");
    contour
}

#[test]
fn flip_and_rotate_preserve_bbox_center() {
    let mut fixture = Fixture::new();
    fixture.edit(|draft| rectangle(draft, Rect::new(0.0, 0.0, 100.0, 60.0)));
    fixture.edit(|draft| {
        assert!(
            draft
                .transform_points(&[], Affine::scale_non_uniform(-1.0, 1.0))
                .unwrap()
        );
    });
    assert_eq!(
        fixture.path().bounding_box(),
        Rect::new(0.0, 0.0, 100.0, 60.0)
    );
    assert_eq!(fixture.points()[0].1, Point::new(100.0, 0.0));
    let before = fixture.points();
    for _ in 0..2 {
        fixture.edit(|draft| {
            assert!(
                draft
                    .transform_points(&[], Affine::rotate(std::f64::consts::FRAC_PI_2))
                    .unwrap()
            );
        });
    }
    let rounded = |points: Vec<(PointId, Point)>| {
        let mut points: Vec<_> = points
            .into_iter()
            .map(|(_, point)| glyph_paths::point_key(point.x, point.y))
            .collect();
        points.sort();
        points
    };
    assert_eq!(rounded(before), rounded(fixture.points()));

    let mut empty = Fixture::new();
    let revision = empty.project.document_revision();
    empty.edit(|draft| assert!(!draft.transform_points(&[], Affine::IDENTITY).unwrap()));
    assert_eq!(empty.project.document_revision(), revision);
}

#[test]
fn transform_only_selected_points() {
    let mut fixture = Fixture::new();
    let selected = fixture.edit(|draft| {
        let (contour, _) = draft.start_contour(Point::ORIGIN).unwrap();
        draft
            .append_contour_segment(contour, None, Point::new(100.0, 0.0), false)
            .unwrap();
        let points = draft
            .append_contour_segment(contour, None, Point::new(50.0, 80.0), false)
            .unwrap();
        draft.close_contour(contour, None).unwrap();
        points[0]
    });
    let before = fixture.points();
    fixture.edit(|draft| {
        assert!(
            draft
                .transform_points(&[selected], Affine::translate((10.0, 5.0)))
                .unwrap()
        );
    });
    for ((id, original), (after_id, after)) in before.into_iter().zip(fixture.points()) {
        assert_eq!(after_id, id);
        assert_eq!(
            after,
            if id == selected {
                Point::new(60.0, 85.0)
            } else {
                original
            }
        );
    }
}

#[test]
fn reverse_flips_winding_and_keeps_shape() {
    let mut fixture = Fixture::new();
    fixture.edit(|draft| {
        let contour = curved_contour(draft);
        draft
            .append_contour_segment(contour, None, Point::new(0.0, 120.0), false)
            .unwrap();
        draft.close_contour(contour, None).unwrap();
    });
    let before = fixture.path();
    let identities: HashSet<_> = fixture.points().into_iter().map(|(id, _)| id).collect();
    let mut oracle = fixture
        .project
        .encode_ufo_layer("test", &fixture.layer)
        .unwrap();
    assert!(crate::testing::ufo_oracle::reverse_contours(
        &mut oracle,
        &HashSet::new()
    ));
    fixture.edit(|draft| assert!(draft.reverse_contours(&[]).unwrap()));
    let after = fixture.path();
    assert!(
        (before.area() + after.area()).abs() < 1.0,
        "winding must flip"
    );
    assert_eq!(before.bounding_box(), after.bounding_box());
    assert_eq!(
        fixture
            .points()
            .into_iter()
            .map(|(id, _)| id)
            .collect::<HashSet<_>>(),
        identities
    );
    assert!(
        fixture
            .view()
            .contours()
            .next()
            .unwrap()
            .points()
            .any(|point| point.is_smooth())
    );

    // Storage starts may differ; compare oriented segments modulo a cyclic rotation.
    let expected: Vec<_> = crate::testing::ufo_oracle::contours_to_bezpath(&oracle)
        .segments()
        .collect();
    let actual: Vec<_> = after.segments().collect();
    assert_eq!(actual.len(), expected.len());
    assert!((0..actual.len()).any(|offset| {
        actual
            .iter()
            .enumerate()
            .all(|(index, segment)| *segment == expected[(index + offset) % expected.len()])
    }));
}

#[test]
fn boolean_subtract_cuts_a_hole_disjoint_union_merges() {
    let mut fixture = Fixture::new();
    fixture.edit(|draft| {
        rectangle(draft, Rect::new(0.0, 0.0, 100.0, 100.0));
        rectangle(draft, Rect::new(25.0, 25.0, 75.0, 75.0));
    });
    fixture.edit(|draft| {
        assert!(
            draft
                .boolean_contours(linesweeper::BinaryOp::Difference)
                .unwrap()
        );
    });
    assert_eq!(fixture.view().contours().count(), 2);
    assert!((fixture.path().area().abs() - 7_500.0).abs() < 1.0);
    assert_eq!(fixture.path().winding(Point::new(50.0, 50.0)), 0);
    assert_ne!(fixture.path().winding(Point::new(10.0, 10.0)), 0);

    let mut union = Fixture::new();
    union.edit(|draft| {
        rectangle(draft, Rect::new(0.0, 0.0, 100.0, 100.0));
        rectangle(draft, Rect::new(50.0, 0.0, 150.0, 100.0));
    });
    union.edit(|draft| {
        assert!(
            draft
                .boolean_contours(linesweeper::BinaryOp::Union)
                .unwrap()
        );
    });
    assert_eq!(union.view().contours().count(), 1);
    assert!((union.path().area().abs() - 15_000.0).abs() < 1.0);
}

#[test]
fn set_contour_start_rotates_closed_contours() {
    let mut fixture = Fixture::new();
    let ids = fixture.edit(|draft| rectangle(draft, Rect::new(0.0, 0.0, 100.0, 100.0)));
    let before = fixture.points();
    fixture.edit(|draft| assert!(draft.set_contour_start(ids[2]).unwrap()));
    let after = fixture.points();
    assert_eq!(after[0], before[2]);
    assert_eq!(after.len(), 4);
    assert!(after.contains(&before[0]));
    let revision = fixture.project.document_revision();
    fixture.edit(|draft| assert!(!draft.set_contour_start(ids[2]).unwrap()));
    assert_eq!(fixture.project.document_revision(), revision);
}

#[test]
fn round_corner_replaces_with_fillet() {
    let mut fixture = Fixture::new();
    fixture.edit(|draft| rectangle(draft, Rect::new(0.0, 0.0, 200.0, 200.0)));
    let corner = fixture
        .points()
        .into_iter()
        .find(|(_, point)| *point == Point::ORIGIN)
        .unwrap()
        .0;
    let selection = fixture.edit(|draft| {
        draft
            .round_selected_corners(&[corner])
            .unwrap()
            .expect("fillet")
    });
    let contour = fixture.view().contours().next().unwrap();
    assert_eq!(contour.points().count(), 7);
    assert_eq!(selection.len(), 2);
    let smooth: Vec<_> = contour.points().filter(|point| point.is_smooth()).collect();
    assert_eq!(smooth.len(), 2);
    for point in smooth {
        assert_ne!(point.point_type(), LayerPointType::OffCurve);
        assert!(selection.contains(&point.id()));
        let along = point.position().x.abs().max(point.position().y.abs());
        assert!((along - 32.0).abs() < 1e-6, "offset {along}");
    }
    assert_eq!(
        contour
            .points()
            .filter(|point| point.point_type() == LayerPointType::OffCurve)
            .count(),
        2
    );
    let revision = fixture.project.document_revision();
    fixture.edit(|draft| assert!(draft.round_selected_corners(&selection).unwrap().is_none()));
    assert_eq!(fixture.project.document_revision(), revision);
}

fn point_at(fixture: &Fixture, position: Point) -> PointId {
    fixture
        .points()
        .into_iter()
        .find(|(_, point)| *point == position)
        .unwrap_or_else(|| panic!("no point at {position:?}"))
        .0
}

fn typed_positions(fixture: &Fixture) -> Vec<(LayerPointType, Point)> {
    fixture
        .view()
        .contours()
        .flat_map(|contour| {
            contour
                .points()
                .map(|point| (point.point_type(), point.position()))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn fillet_shape(fixture: &mut Fixture, selection: &[PointId]) -> crate::font::FilletShape {
    fixture
        .edit(|draft| draft.selected_fillet_shape(selection))
        .expect("measured fillet")
}

fn close(actual: f64, expected: f64, tolerance: f64) -> bool {
    (actual - expected).abs() <= tolerance
}

#[test]
fn round_corner_to_radius_draws_a_circular_fillet() {
    let mut fixture = Fixture::new();
    fixture.edit(|draft| rectangle(draft, Rect::new(0.0, 0.0, 200.0, 200.0)));
    let corner = point_at(&fixture, Point::ORIGIN);
    let selection = fixture.edit(|draft| {
        draft
            .round_selected_corners_to_radius(&[corner], 50.0, 0.0)
            .unwrap()
            .expect("fillet")
    });
    assert_eq!(selection.len(), 2);
    assert!(selection.contains(&corner), "the corner identity survives");
    let positions = typed_positions(&fixture);
    assert_eq!(positions.len(), 7);
    point_at(&fixture, Point::new(50.0, 0.0));
    point_at(&fixture, Point::new(0.0, 50.0));
    // A quarter circle of radius 50 has handles 27.6 long, so they sit 22.4 units from the corner.
    let handles: Vec<_> = positions
        .iter()
        .filter(|(kind, _)| *kind == LayerPointType::OffCurve)
        .map(|(_, point)| point.x.max(point.y))
        .collect();
    assert_eq!(handles.len(), 2);
    assert!(
        handles.iter().all(|along| close(*along, 22.386, 1e-3)),
        "{handles:?}"
    );
    let shape = fillet_shape(&mut fixture, &selection);
    assert!(close(shape.radius, 50.0, 1e-9), "{shape:?}");
    assert!(close(shape.smoothing, 0.0, 1e-9), "{shape:?}");
}

#[test]
fn round_corner_to_radius_measures_a_true_radius_at_acute_corners() {
    let mut fixture = Fixture::new();
    fixture.edit(|draft| {
        let (contour, _) = draft.start_contour(Point::ORIGIN).expect("start");
        draft
            .append_contour_segment(contour, None, Point::new(400.0, 0.0), false)
            .expect("line");
        draft
            .append_contour_segment(contour, None, Point::new(300.0, 300.0), false)
            .expect("line");
        draft.close_contour(contour, None).expect("close");
    });
    let corner = point_at(&fixture, Point::ORIGIN);
    let selection = fixture.edit(|draft| {
        draft
            .round_selected_corners_to_radius(&[corner], 20.0, 0.0)
            .unwrap()
            .expect("fillet")
    });
    // At 45 degrees a radius of 20 touches each line 48.3 units from the corner.
    let on_curve: Vec<_> = typed_positions(&fixture)
        .into_iter()
        .filter(|(kind, _)| *kind != LayerPointType::OffCurve)
        .map(|(_, point)| point)
        .collect();
    assert!(
        on_curve
            .iter()
            .any(|point| close(point.x, 48.284, 1e-3) && point.y == 0.0),
        "{on_curve:?}"
    );
    assert!(
        on_curve
            .iter()
            .any(|point| close(point.x, 34.142, 1e-3) && close(point.y, 34.142, 1e-3)),
        "{on_curve:?}"
    );
    let shape = fillet_shape(&mut fixture, &selection);
    assert!(close(shape.radius, 20.0, 1e-9), "{shape:?}");
}

#[test]
fn smoothing_eases_a_fillet_into_its_lines_and_keeps_its_radius() {
    let mut fixture = Fixture::new();
    fixture.edit(|draft| rectangle(draft, Rect::new(0.0, 0.0, 200.0, 200.0)));
    let corner = point_at(&fixture, Point::ORIGIN);
    let selection = fixture.edit(|draft| {
        draft
            .round_selected_corners_to_radius(&[corner], 20.0, 0.6)
            .unwrap()
            .expect("smoothed fillet")
    });
    point_at(&fixture, Point::new(32.0, 0.0));
    point_at(&fixture, Point::new(0.0, 32.0));
    let path = fixture.path();
    let middle = 20.0 - 20.0 / 2.0_f64.sqrt();
    assert!(
        path.contains(Point::new(middle + 0.5, middle + 0.5))
            && !path.contains(Point::new(middle - 0.5, middle - 0.5)),
        "the curve's middle stays on the circle of radius 20"
    );
    let shape = fillet_shape(&mut fixture, &selection);
    assert!(close(shape.radius, 20.0, 1e-9), "{shape:?}");
    assert!(close(shape.smoothing, 0.6, 1e-9), "{shape:?}");

    let identities: HashSet<_> = fixture.points().into_iter().map(|(id, _)| id).collect();
    let circular = fixture.edit(|draft| {
        draft
            .smooth_selected_fillets(&selection, 0.0)
            .unwrap()
            .expect("circular fillet")
    });
    let after: HashSet<_> = fixture.points().into_iter().map(|(id, _)| id).collect();
    assert_eq!(after, identities);
    point_at(&fixture, Point::new(20.0, 0.0));
    let shape = fillet_shape(&mut fixture, &circular);
    assert!(close(shape.radius, 20.0, 1e-9), "{shape:?}");
    assert!(close(shape.smoothing, 0.0, 1e-9), "{shape:?}");
}

#[test]
fn short_sides_reduce_smoothing_before_radius() {
    let mut fixture = Fixture::new();
    fixture.edit(|draft| rectangle(draft, Rect::new(0.0, 0.0, 200.0, 20.0)));
    let corner = point_at(&fixture, Point::ORIGIN);
    // The 20 unit side holds a lone fillet that starts at most 18 units from the corner.
    let selection = fixture.edit(|draft| {
        draft
            .round_selected_corners_to_radius(&[corner], 12.0, 1.0)
            .unwrap()
            .expect("fillet")
    });
    let shape = fillet_shape(&mut fixture, &selection);
    assert!(close(shape.radius, 12.0, 1e-9), "{shape:?}");
    assert!(close(shape.smoothing, 0.5, 1e-9), "{shape:?}");

    let selection = fixture.edit(|draft| {
        draft
            .round_selected_corners_to_radius(&selection, 30.0, 1.0)
            .unwrap()
            .expect("fillet")
    });
    let shape = fillet_shape(&mut fixture, &selection);
    assert!(close(shape.radius, 18.0, 1e-9), "{shape:?}");
    assert!(close(shape.smoothing, 0.0, 1e-9), "{shape:?}");
}

#[test]
fn corners_rounded_together_share_a_side_and_a_lone_corner_takes_most_of_it() {
    let mut fixture = Fixture::new();
    fixture.edit(|draft| rectangle(draft, Rect::new(0.0, 0.0, 200.0, 20.0)));
    let (first, second) = (
        point_at(&fixture, Point::ORIGIN),
        point_at(&fixture, Point::new(0.0, 20.0)),
    );
    // Alone, the first corner may take 18 of the 20 units between the two.
    let lone = fixture.edit(|draft| {
        draft
            .round_selected_corners_to_radius(&[first], 30.0, 0.0)
            .unwrap()
            .expect("fillet")
    });
    let shape = fillet_shape(&mut fixture, &lone);
    assert!(close(shape.radius, 18.0, 1e-9), "{shape:?}");
    assert!(shape.limited, "{shape:?}");

    // Its neighbour then finds no room left beside it and stays sharp and selected.
    fixture.edit(|draft| {
        assert!(
            draft
                .round_selected_corners_to_radius(&[second], 30.0, 0.0)
                .unwrap()
                .is_none(),
            "the side is taken"
        );
    });

    // Rounded together, each takes 9 units, whichever came first.
    let mut both = lone.clone();
    both.push(second);
    let selection = fixture.edit(|draft| {
        draft
            .round_selected_corners_to_radius(&both, 30.0, 0.0)
            .unwrap()
            .expect("fillets")
    });
    let shapes = fixture.edit(|draft| draft.selected_fillet_shapes(&selection));
    assert_eq!(shapes.len(), 2, "{shapes:?}");
    for shape in shapes {
        assert!(close(shape.radius, 9.0, 1e-9), "{shape:?}");
        assert!(shape.limited, "{shape:?}");
    }
}

#[test]
fn short_sides_leave_a_selection_with_mixed_radii() {
    let mut fixture = Fixture::new();
    fixture.edit(|draft| {
        let (contour, _) = draft.start_contour(Point::ORIGIN).expect("start");
        draft
            .append_contour_segment(contour, None, Point::new(200.0, 0.0), false)
            .expect("line");
        draft
            .append_contour_segment(contour, None, Point::new(200.0, 20.0), false)
            .expect("line");
        draft
            .append_contour_segment(contour, None, Point::new(0.0, 200.0), false)
            .expect("line");
        draft.close_contour(contour, None).expect("close");
    });
    let everything: Vec<_> = fixture.points().into_iter().map(|(id, _)| id).collect();
    let selection = fixture.edit(|draft| {
        draft
            .round_selected_corners_to_radius(&everything, 30.0, 0.0)
            .unwrap()
            .expect("fillets")
    });
    let shapes = fixture.edit(|draft| draft.selected_fillet_shapes(&selection));
    assert_eq!(shapes.len(), 4);
    let largest = shapes.iter().map(|shape| shape.radius).fold(0.0, f64::max);
    assert!(close(largest, 30.0, 1e-9), "{shapes:?}");
    assert!(shapes.iter().any(|shape| shape.radius < 29.0), "{shapes:?}");
    assert_eq!(
        fixture.edit(|draft| draft.selected_fillet_shape(&selection)),
        None
    );
}

#[test]
fn smoothing_reaches_small_fillets_on_diagonal_lines() {
    let corners = [
        (253.0, 96.0),
        (253.0, 53.0),
        (151.0, 156.0),
        (104.0, 110.0),
        (26.0, 187.0),
        (13.0, 174.0),
        (104.0, 83.0),
        (151.0, 130.0),
        (240.0, 40.0),
        (197.0, 40.0),
        (197.0, 21.0),
        (272.0, 21.0),
        (272.0, 96.0),
    ];
    let mut fixture = Fixture::new();
    fixture.edit(|draft| {
        let (contour, _) = draft
            .start_contour(Point::new(corners[0].0, corners[0].1))
            .expect("start");
        for &(x, y) in &corners[1..] {
            draft
                .append_contour_segment(contour, None, Point::new(x, y), false)
                .expect("line");
        }
        draft.close_contour(contour, None).expect("close");
    });
    let selected: Vec<_> = [(151.0, 156.0), (26.0, 187.0), (13.0, 174.0)]
        .into_iter()
        .map(|(x, y)| point_at(&fixture, Point::new(x, y)))
        .collect();
    let selection = fixture.edit(|draft| {
        draft
            .round_selected_corners_to_radius(&selected, 6.0, 0.0)
            .unwrap()
            .expect("fillets")
    });
    let shapes = fixture.edit(|draft| draft.selected_fillet_shapes(&selection));
    assert_eq!(shapes.len(), 3, "{shapes:?}");
    assert!(
        shapes.iter().all(|shape| close(shape.smoothing, 0.0, 1e-6)),
        "{shapes:?}"
    );

    let smoothed = fixture.edit(|draft| {
        draft
            .smooth_selected_fillets(&selection, 0.6)
            .unwrap()
            .expect("smoothed fillets")
    });
    let shapes = fixture.edit(|draft| draft.selected_fillet_shapes(&smoothed));
    assert_eq!(shapes.len(), 3, "{shapes:?}");
    // The two fillets on the 18.4 unit side share it: each may start 8.27 units from its
    // corner, which holds a radius of 6 with about 38% smoothing at these near-right angles.
    assert!(
        shapes.iter().all(|shape| close(shape.radius, 6.0, 1e-6)),
        "{shapes:?}"
    );
    let mut smoothing: Vec<_> = shapes.iter().map(|shape| shape.smoothing).collect();
    smoothing.sort_by(f64::total_cmp);
    let shared = 0.45 * 13.0 * 2.0_f64.sqrt() / 6.0 - 1.0;
    assert!(close(smoothing[0], shared, 0.01), "{shapes:?}");
    assert!(close(smoothing[1], shared, 0.01), "{shapes:?}");
    assert!(close(smoothing[2], 0.6, 1e-6), "{shapes:?}");

    fixture.edit(|draft| {
        assert!(
            draft
                .smooth_selected_fillets(&smoothed, 0.6)
                .unwrap()
                .is_none(),
            "smoothing again changes nothing"
        );
        assert!(
            draft
                .round_selected_corners_to_radius(&smoothed, 6.0, 0.6)
                .unwrap()
                .is_none(),
            "rounding again changes nothing"
        );
    });
}

#[test]
fn fillet_annotations_sit_on_each_fillet_middle() {
    let mut fixture = Fixture::new();
    fixture.edit(|draft| rectangle(draft, Rect::new(0.0, 0.0, 200.0, 200.0)));
    let corner = point_at(&fixture, Point::ORIGIN);
    fixture.edit(|draft| {
        draft
            .round_selected_corners_to_radius(&[corner], 40.0, 0.0)
            .unwrap()
            .expect("fillet")
    });
    let annotations = fixture.edit(|draft| draft.fillet_annotations());
    assert_eq!(annotations.len(), 1, "{annotations:?}");
    let crate::font::FilletAnnotation {
        middle,
        shape,
        concentric,
    } = annotations[0];
    assert!(!concentric, "a lone fillet has no partner");
    let expected = 40.0 - 40.0 / 2.0_f64.sqrt();
    assert!(
        close(middle.x, expected, 1e-6) && close(middle.y, expected, 1e-6),
        "{middle:?}"
    );
    assert!(close(shape.radius, 40.0, 1e-9), "{shape:?}");
}

#[test]
fn round_corner_to_radius_reshapes_and_removes_existing_fillets() {
    let mut fixture = Fixture::new();
    fixture.edit(|draft| rectangle(draft, Rect::new(0.0, 0.0, 200.0, 200.0)));
    let corner = point_at(&fixture, Point::ORIGIN);
    let selection = fixture.edit(|draft| {
        draft
            .round_selected_corners(&[corner])
            .unwrap()
            .expect("fillet")
    });
    let identities: HashSet<_> = fixture.points().into_iter().map(|(id, _)| id).collect();

    let reshaped = fixture.edit(|draft| {
        draft
            .round_selected_corners_to_radius(&selection[..1], 60.0, 0.0)
            .unwrap()
            .expect("reshaped fillet")
    });
    assert_eq!(
        reshaped.iter().collect::<HashSet<_>>(),
        selection.iter().collect::<HashSet<_>>()
    );
    let after: HashSet<_> = fixture.points().into_iter().map(|(id, _)| id).collect();
    assert_eq!(after, identities, "reshaping keeps every point identity");
    point_at(&fixture, Point::new(60.0, 0.0));
    point_at(&fixture, Point::new(0.0, 60.0));
    let shape = fillet_shape(&mut fixture, &reshaped);
    assert!(close(shape.radius, 60.0, 1e-9), "{shape:?}");

    let revision = fixture.project.document_revision();
    fixture.edit(|draft| {
        assert!(
            draft
                .round_selected_corners_to_radius(&reshaped, 60.0, 0.0)
                .unwrap()
                .is_none(),
            "the same shape changes nothing"
        );
    });
    assert_eq!(fixture.project.document_revision(), revision);

    let sharpened = fixture.edit(|draft| {
        draft
            .round_selected_corners_to_radius(&reshaped, 0.0, 0.0)
            .unwrap()
            .expect("sharp corner")
    });
    assert_eq!(sharpened, vec![corner]);
    assert_eq!(point_at(&fixture, Point::ORIGIN), corner);
    let contour = fixture.view().contours().next().unwrap();
    assert_eq!(contour.points().count(), 4);
    assert!(contour.points().all(|point| !point.is_smooth()));
    assert_eq!(
        fixture.edit(|draft| draft.selected_fillet_shape(&[corner])),
        None
    );
}

#[test]
fn smoothing_alone_leaves_sharp_corners_sharp() {
    let mut fixture = Fixture::new();
    fixture.edit(|draft| rectangle(draft, Rect::new(0.0, 0.0, 200.0, 200.0)));
    let corner = point_at(&fixture, Point::ORIGIN);
    fixture.edit(|draft| {
        assert!(
            draft
                .smooth_selected_fillets(&[corner], 0.5)
                .unwrap()
                .is_none()
        );
    });
    assert_eq!(fixture.points().len(), 4);
}

fn semicircular_cap(closed: bool) -> Fixture {
    let mut fixture = Fixture::new();
    fixture.edit(|draft| {
        let (contour, _) = draft.start_contour(Point::new(0.0, 79.0)).unwrap();
        for (handles, endpoint, smooth) in [
            (None, (75.0, 79.0), true),
            (Some([(129.0, 79.0), (173.0, 123.0)]), (173.0, 178.0), true),
            (Some([(173.0, 232.0), (129.0, 276.0)]), (75.0, 276.0), true),
            (None, (0.0, 276.0), false),
        ] {
            draft
                .append_contour_segment(
                    contour,
                    handles.map(|pair| pair.map(Point::from)),
                    endpoint.into(),
                    smooth,
                )
                .unwrap();
        }
        if closed {
            draft.close_contour(contour, None).unwrap();
        }
    });
    fixture
}

#[test]
fn semicircular_cap_selects_both_arcs_and_splits_only_when_needed() {
    let mut fixture = semicircular_cap(false);
    let original = fixture.points();
    let middle = original[4].0;
    fixture.edit(|draft| {
        for &(id, _) in &original[1..8] {
            let shapes = draft.selected_fillet_shapes(&[id]);
            assert_eq!(shapes.len(), 2);
            assert_eq!(draft.selected_concentric_fillet_shapes(&[id]), shapes);
            assert!(
                shapes
                    .iter()
                    .all(|shape| shape.radius == 98.5 && shape.smoothing == 0.0)
            );
        }
        assert!(
            draft
                .selected_fillet_shapes(&[original[0].0, original[8].0])
                .is_empty()
        );
        assert_eq!(draft.inferred_fillet_radius(), 98.5);
        assert_eq!(draft.fillet_annotations().len(), 2);
        assert!(
            draft
                .round_selected_corners_to_radius(&[middle], 98.5, 0.0)
                .unwrap()
                .is_none()
        );
        assert!(
            draft
                .smooth_selected_fillets(&[middle], 0.4)
                .unwrap()
                .is_none()
        );
    });
    assert_eq!(fixture.points(), original);
    let selection = fixture.edit(|draft| {
        draft
            .round_selected_corners_to_radius(&[middle], 60.0, 0.0)
            .unwrap()
            .unwrap()
    });
    assert_eq!(selection.len(), 4);
    assert_eq!(fixture.points().len(), 10);
    assert!(
        original
            .iter()
            .all(|(id, _)| fixture.points().iter().any(|(after, _)| after == id))
    );
    for (id, position) in selection.iter().zip([
        (113.0, 79.0),
        (173.0, 139.0),
        (173.0, 216.0),
        (113.0, 276.0),
    ]) {
        assert_eq!(*id, point_at(&fixture, position.into()));
    }
    let changed = fixture.edit(|draft| {
        draft
            .round_selected_corners_concentric(&selection, 24.0, 0.5)
            .unwrap()
            .unwrap()
    });
    assert_eq!(changed.selection, selection);
    assert_eq!(changed.concentric_pairs, 0);
    let shape = fillet_shape(&mut fixture, &selection);
    assert!(close(shape.radius, 24.0, 1e-6) && close(shape.smoothing, 0.5, 1e-6));
    let sharp = fixture.edit(|draft| {
        draft
            .round_selected_corners_to_radius(&selection, 0.0, 0.0)
            .unwrap()
            .unwrap()
    });
    assert_eq!(sharp, [selection[0], selection[2]]);
    assert_eq!(fixture.points().len(), 4);
    assert_eq!(sharp[0], point_at(&fixture, (173.0, 79.0).into()));
    assert_eq!(sharp[1], point_at(&fixture, (173.0, 276.0).into()));
}

#[test]
fn semicircular_cap_remains_editable_near_the_maximum_radius_and_with_smoothing() {
    for (radius, smoothing) in [(97.0, 0.0), (72.0, 0.8)] {
        let mut fixture = semicircular_cap(true);
        let handle = fixture.points()[5].0;
        fixture.edit(|draft| {
            let split = draft
                .round_selected_corners_to_radius(&[handle], radius, smoothing)
                .unwrap()
                .unwrap();
            assert_eq!(split.len(), 4);
            assert_eq!(draft.selected_fillet_shapes(&split).len(), 2);
            assert!(
                draft
                    .round_selected_corners_to_radius(&split, radius, smoothing)
                    .unwrap()
                    .is_none()
            );
            let smaller = draft
                .round_selected_corners_to_radius(&split, radius - 1.0, 0.0)
                .unwrap()
                .unwrap();
            let shape = draft.selected_fillet_shape(&smaller).unwrap();
            assert!(close(shape.radius, radius - 1.0, 1e-6));
        });
    }
}

#[test]
fn semicircular_cap_sharpens_across_the_contour_start_in_either_direction() {
    for reversed in [false, true] {
        let mut fixture = semicircular_cap(true);
        let middle = fixture.points()[4].0;
        let sharp = fixture.edit(|draft| {
            if reversed {
                draft.reverse_contours(&[middle]).unwrap();
            }
            draft.set_contour_start(middle).unwrap();
            draft
                .round_selected_corners_concentric(&[middle], 0.0, 0.0)
                .unwrap()
                .unwrap()
        });
        assert_eq!(sharp.selection.len(), 2);
        assert!(sharp.selection.contains(&middle));
        assert_eq!(sharp.concentric_pairs, 0);
        assert_eq!(fixture.points().len(), 4);
        for y in [79.0, 276.0] {
            assert!(
                sharp
                    .selection
                    .contains(&point_at(&fixture, (173.0, y).into()))
            );
        }
        assert!(
            fixture
                .view()
                .contours()
                .next()
                .unwrap()
                .points()
                .all(|point| { !point.is_smooth() && point.point_type() == LayerPointType::Line })
        );
    }
}

#[test]
fn semicircular_cap_detection_leaves_unrelated_cubics_alone() {
    for (index, position) in [
        (2, (116.0, 79.0)),
        (4, (178.0, 170.0)),
        (5, (151.0, 232.0)),
        (8, (0.0, 240.0)),
    ] {
        let mut fixture = semicircular_cap(false);
        let points = fixture.points();
        fixture.edit(|draft| {
            draft
                .set_point_position(points[index].0, position.into())
                .unwrap();
            let selection = [points[4].0];
            assert!(draft.selected_fillet_shapes(&selection).is_empty());
            assert!(
                draft
                    .round_selected_corners_to_radius(&selection, 0.0, 0.0)
                    .unwrap()
                    .is_none()
            );
        });
    }
}

#[test]
fn inferred_fillet_radius_follows_the_layer() {
    let mut fixture = Fixture::new();
    assert!(close(
        fixture.edit(|draft| draft.inferred_fillet_radius()),
        32.0,
        1e-9
    ));
    fixture.edit(|draft| rectangle(draft, Rect::new(0.0, 0.0, 200.0, 200.0)));
    let corner = point_at(&fixture, Point::ORIGIN);
    fixture.edit(|draft| {
        draft
            .round_selected_corners_to_radius(&[corner], 24.0, 0.3)
            .unwrap()
            .expect("fillet")
    });
    let inferred = fixture.edit(|draft| draft.inferred_fillet_radius());
    assert!(close(inferred, 24.0, 1e-9), "{inferred}");
}

#[test]
fn round_corner_to_radius_leaves_ordinary_curves_alone() {
    let mut fixture = Fixture::new();
    fixture.edit(|draft| {
        let contour = curved_contour(draft);
        draft
            .append_contour_segment(contour, None, Point::new(0.0, 120.0), false)
            .expect("line");
        draft.close_contour(contour, None).expect("close");
    });
    let everything: Vec<_> = fixture.points().into_iter().map(|(id, _)| id).collect();
    fixture.edit(|draft| {
        draft
            .round_selected_corners_to_radius(&everything, 10.0, 0.5)
            .unwrap()
            .expect("the line corners round");
    });
    let handles: Vec<_> = typed_positions(&fixture)
        .into_iter()
        .filter(|(kind, _)| *kind == LayerPointType::OffCurve)
        .map(|(_, point)| point)
        .collect();
    assert!(handles.contains(&Point::new(130.0, 40.0)));
    assert!(handles.contains(&Point::new(130.0, 80.0)));
    assert_eq!(handles.len(), 2 + 2 * 2, "two sharp corners gained fillets");
}

#[test]
fn round_corner_to_radius_rejects_invalid_values() {
    let mut fixture = Fixture::new();
    fixture.edit(|draft| rectangle(draft, Rect::new(0.0, 0.0, 200.0, 200.0)));
    let corner = point_at(&fixture, Point::ORIGIN);
    fixture.edit(|draft| {
        assert!(matches!(
            draft.round_selected_corners_to_radius(&[corner], -1.0, 0.0),
            Err(crate::font::DocumentEditError::Rejected)
        ));
        assert!(matches!(
            draft.round_selected_corners_to_radius(&[corner], f64::NAN, 0.0),
            Err(crate::font::DocumentEditError::NonFinite)
        ));
        assert!(matches!(
            draft.round_selected_corners_to_radius(&[corner], 10.0, 1.5),
            Err(crate::font::DocumentEditError::Rejected)
        ));
        assert!(matches!(
            draft.smooth_selected_fillets(&[corner], f64::NAN),
            Err(crate::font::DocumentEditError::NonFinite)
        ));
    });
}

#[test]
fn duplicate_clones_selected_contours_offset() {
    let mut fixture = Fixture::new();
    let ids = fixture.edit(|draft| {
        let ids = rectangle(draft, Rect::new(0.0, 0.0, 100.0, 100.0));
        rectangle(draft, Rect::new(200.0, 0.0, 300.0, 100.0));
        ids
    });
    let before = fixture.points();
    let pasted = fixture.edit(|draft| {
        draft
            .duplicate_contours(&[ids[0]], Vec2::new(20.0, 20.0))
            .unwrap()
    });
    let contours: Vec<_> = fixture.view().contours().collect();
    assert_eq!(contours.len(), 3);
    assert_eq!(pasted.contours, [contours[2].id()]);
    assert_eq!(pasted.points.len(), 4);
    for (original, duplicate) in contours[0].points().zip(contours[2].points()) {
        assert_eq!(
            duplicate.position(),
            original.position() + Vec2::new(20.0, 20.0)
        );
        assert!(pasted.points.contains(&duplicate.id()));
        assert!(!before.iter().any(|(id, _)| *id == duplicate.id()));
    }
    assert_eq!(&fixture.points()[..before.len()], before.as_slice());
    assert!(
        fixture
            .project
            .encode_ufo_layer("test", &fixture.layer)
            .unwrap()
            .contours[2]
            .identifier()
            .is_none()
    );
    let revision = fixture.project.document_revision();
    fixture.edit(|draft| {
        assert!(
            draft
                .duplicate_contours(&[], Vec2::new(20.0, 20.0))
                .unwrap()
                .points
                .is_empty()
        );
    });
    assert_eq!(fixture.project.document_revision(), revision);
}

#[test]
fn kern_group_membership_moves_and_prunes() {
    let mut fixture = Fixture::with_glyphs(&["A"]);
    fixture.edit_metadata(|metadata| {
        assert!(
            metadata
                .set_kerning_group("A", KerningSide::First, Some("ROUND"))
                .unwrap()
        );
    });
    assert_eq!(
        fixture.metadata().kerning_group("A", KerningSide::First),
        Some("public.kern1.ROUND")
    );
    fixture.edit_metadata(|metadata| {
        assert!(
            metadata
                .set_kerning_group("A", KerningSide::First, Some("FLAT"))
                .unwrap()
        );
    });
    assert_eq!(
        fixture.metadata().kerning_group("A", KerningSide::First),
        Some("public.kern1.FLAT")
    );
    assert!(
        !fixture
            .metadata()
            .groups()
            .contains_key("public.kern1.ROUND")
    );
    fixture.edit_metadata(|metadata| {
        assert!(
            metadata
                .set_kerning_group("A", KerningSide::Second, Some("LEFTY"))
                .unwrap()
        );
        assert!(
            metadata
                .set_kerning_group("A", KerningSide::First, Some(""))
                .unwrap()
        );
    });
    assert_eq!(
        fixture.metadata().kerning_group("A", KerningSide::First),
        None
    );
    assert_eq!(
        fixture.metadata().kerning_group("A", KerningSide::Second),
        Some("public.kern2.LEFTY")
    );
}

#[test]
fn unicode_parses_the_web_forms() {
    let mut fixture = Fixture::new();
    for (text, expected) in [
        ("0041", Some('A')),
        ("U+0042", Some('B')),
        ("0x43", Some('C')),
        ("", None),
    ] {
        let parsed = parse_codepoints(text).expect("valid Unicode form");
        fixture.edit(|draft| assert!(draft.set_codepoints(parsed)));
        assert_eq!(
            fixture.view().codepoints().collect::<Vec<_>>(),
            expected.into_iter().collect::<Vec<_>>()
        );
    }
    let before = fixture.project.document_snapshot();
    assert!(parse_codepoints("zzz").is_err());
    assert_eq!(fixture.project.document_snapshot(), before);
}

#[test]
fn rename_updates_components_groups_and_kerning() {
    let mut fixture = Fixture::with_glyphs(&["A", "B", "Agrave"]);
    fixture.edit_glyph("Agrave", |draft| {
        draft.add_component("A".into(), Affine::IDENTITY).unwrap();
    });
    fixture.edit_metadata(|metadata| {
        metadata
            .set_kerning_group("A", KerningSide::First, Some("ROUND"))
            .unwrap();
        metadata
            .set_kerning_pair(
                KerningParticipant::glyph("A").unwrap(),
                KerningParticipant::glyph("B").unwrap(),
                Some(-30.0),
            )
            .unwrap();
    });
    fixture
        .project
        .rename_document_glyph("A", "A.new")
        .expect("rename");
    assert!(fixture.project.document_glyph("A").is_none());
    assert!(fixture.project.document_glyph("A.new").is_some());
    assert_eq!(
        fixture
            .project
            .document_layer("Agrave", &fixture.layer)
            .unwrap()
            .components()
            .next()
            .unwrap()
            .reference(),
        "A.new"
    );
    assert_eq!(
        fixture
            .metadata()
            .kerning_group("A.new", KerningSide::First),
        Some("public.kern1.ROUND")
    );
    assert_eq!(
        fixture.metadata().resolved_kerning("A.new", "B"),
        Some(-30.0)
    );
    let before = fixture.project.document_snapshot();
    assert!(fixture.project.rename_document_glyph("A.new", "B").is_err());
    assert!(fixture.project.rename_document_glyph("A.new", "").is_err());
    assert_eq!(fixture.project.document_snapshot(), before);
}

#[test]
fn components_hit_translate_delete() {
    let mut fixture = Fixture::with_glyphs(&["base", "comp"]);
    fixture.edit_glyph("base", |draft| {
        rectangle(draft, Rect::new(0.0, 0.0, 100.0, 100.0))
    });
    let id = fixture.edit_glyph("comp", |draft| {
        draft
            .add_component("base".into(), Affine::translate((200.0, 0.0)))
            .unwrap()
    });
    let root = fixture
        .project
        .document_layer("comp", &fixture.layer)
        .unwrap();
    let resolved = component_ops::resolved_document_components(
        root,
        |name| fixture.project.document_layer(name, &fixture.layer),
        |name| {
            fixture
                .project
                .document_layer(name, &fixture.layer)
                .into_iter()
                .collect()
        },
    )
    .unwrap();
    let hit = |point| {
        resolved
            .iter()
            .rev()
            .find(|component| component.path.winding(point) != 0)
            .map(|component| component.id)
    };
    assert_eq!(hit(Point::new(250.0, 50.0)), Some(id));
    assert_eq!(hit(Point::new(50.0, 50.0)), None);
    fixture.edit_glyph("comp", |draft| {
        let transform = draft.view().components().next().unwrap().transform();
        assert!(
            draft
                .set_component_transform(id, Affine::translate((10.0, 5.0)) * transform)
                .unwrap()
        );
    });
    let moved = fixture
        .project
        .document_layer("comp", &fixture.layer)
        .unwrap()
        .components()
        .next()
        .unwrap();
    assert_eq!(moved.id(), id);
    assert_eq!(moved.transform(), Affine::translate((210.0, 5.0)));
    fixture.edit_glyph("comp", |draft| assert!(draft.remove_component(id).unwrap()));
    assert_eq!(
        fixture
            .project
            .document_layer("comp", &fixture.layer)
            .unwrap()
            .components()
            .count(),
        0
    );
}

#[test]
fn hyper_pen_builds_closed_solver_contour() {
    let mut fixture = Fixture::new();
    fixture.edit(|draft| {
        let (contour, _) = draft.start_hyper_contour(Point::ORIGIN).unwrap();
        draft
            .append_hyper_point(contour, Point::new(200.0, 0.0), false)
            .unwrap();
        draft
            .append_hyper_point(contour, Point::new(200.0, 200.0), true)
            .unwrap();
        draft
            .append_hyper_point(contour, Point::new(0.0, 200.0), false)
            .unwrap();
        draft.close_hyper_contour(contour).unwrap();
    });
    let contour = fixture.view().contours().next().unwrap();
    assert!(contour.is_hyper());
    assert!(contour.is_closed());
    assert_eq!(contour.points().count(), 4);
    assert_eq!(
        contour.points().nth(2).unwrap().point_type(),
        LayerPointType::Line
    );
    assert_eq!(
        contour.points().nth(1).unwrap().point_type(),
        LayerPointType::Curve
    );
    let path = fixture
        .project
        .document_layer_path(&GlyphLayerAddress {
            glyph: "test".into(),
            layer: fixture.layer.clone(),
        })
        .unwrap();
    let curves = path
        .elements()
        .iter()
        .filter(|element| matches!(element, kurbo::PathEl::CurveTo(..)))
        .count();
    assert!(curves >= 2, "solver should emit curves, got {curves}");

    let projected = fixture
        .project
        .encode_ufo_layer("test", &fixture.layer)
        .unwrap();
    let workspace = crate::outline::path::hyper_model::Contour::from_norad(&projected.contours[0]);
    assert!(crate::outline::path::hyper_model::norad_contour_is_hyper(
        &workspace.to_norad()
    ));
}

#[test]
fn pen_builds_closed_contour() {
    let mut fixture = Fixture::new();
    fixture.edit(|draft| {
        let contour = curved_contour(draft);
        draft.close_contour(contour, None).unwrap();
    });
    let contour = fixture.view().contours().next().unwrap();
    assert!(contour.is_closed());
    assert_eq!(contour.points().count(), 5);
    assert!(contour.points().nth(4).unwrap().is_smooth());
    assert_eq!(
        contour.points().nth(4).unwrap().position(),
        Point::new(100.0, 120.0)
    );
}

#[test]
fn delete_offcurve_makes_line_delete_oncurve_drops_segment() {
    let mut fixture = Fixture::new();
    fixture.edit(|draft| {
        let (contour, _) = draft.start_contour(Point::ORIGIN).unwrap();
        draft
            .append_contour_segment(contour, None, Point::new(100.0, 0.0), false)
            .unwrap();
        draft
            .append_contour_segment(contour, None, Point::new(100.0, 100.0), false)
            .unwrap();
        draft
            .append_contour_segment(
                contour,
                Some([Point::new(80.0, 130.0), Point::new(20.0, 130.0)]),
                Point::new(0.0, 100.0),
                true,
            )
            .unwrap();
        draft.close_contour(contour, None).unwrap();
    });
    let contour = fixture.view().contours().next().unwrap();
    assert_eq!(contour.points().count(), 6);
    let offcurve = contour
        .points()
        .find(|point| point.point_type() == LayerPointType::OffCurve)
        .unwrap()
        .id();
    fixture.edit(|draft| assert!(draft.delete_points(&[offcurve]).unwrap()));
    let contour = fixture.view().contours().next().unwrap();
    assert_eq!(contour.points().count(), 4);
    assert!(contour.is_closed());
    assert!(
        contour
            .points()
            .all(|point| point.point_type() == LayerPointType::Line)
    );
    let corner = contour
        .points()
        .find(|point| point.position() == Point::new(100.0, 0.0))
        .unwrap()
        .id();
    fixture.edit(|draft| assert!(draft.delete_points(&[corner]).unwrap()));
    let contour = fixture.view().contours().next().unwrap();
    assert_eq!(contour.points().count(), 3);
    assert!(contour.is_closed());
    assert!(contour.points().all(|point| point.id() != corner));
}

#[test]
fn overlap_union_two_squares() {
    let mut fixture = Fixture::new();
    fixture.edit(|draft| {
        rectangle(draft, Rect::new(0.0, 0.0, 100.0, 100.0));
        rectangle(draft, Rect::new(50.0, 50.0, 150.0, 150.0));
    });
    fixture.edit(|draft| assert!(draft.remove_overlap().unwrap()));
    assert_eq!(fixture.view().contours().count(), 1);
    let area = fixture.path().area().abs();
    assert!((area - 17_500.0).abs() < 100.0, "area {area}");
}

#[test]
fn smooth_constraint_rotates_sibling() {
    let mut fixture = Fixture::new();
    let (incoming, outgoing) = fixture.edit(|draft| {
        let (contour, _) = draft.start_contour(Point::ORIGIN).unwrap();
        let incoming = draft
            .append_contour_segment(
                contour,
                Some([Point::new(40.0, 60.0), Point::new(60.0, 100.0)]),
                Point::new(100.0, 100.0),
                true,
            )
            .unwrap()[1];
        let outgoing = draft
            .append_contour_segment(
                contour,
                Some([Point::new(140.0, 100.0), Point::new(180.0, 60.0)]),
                Point::new(200.0, 0.0),
                false,
            )
            .unwrap()[0];
        draft.close_contour(contour, None).unwrap();
        (incoming, outgoing)
    });
    fixture.edit(|draft| {
        assert!(
            draft
                .translate_points(&[incoming], &[], Vec2::new(0.0, -20.0), false)
                .unwrap()
        );
    });
    let points = fixture.points();
    assert_eq!(
        points.iter().find(|(id, _)| *id == incoming).unwrap().1,
        Point::new(60.0, 80.0)
    );
    let out = points.iter().find(|(id, _)| *id == outgoing).unwrap().1;
    let cross = 40.0 * (out.y - 100.0) - 20.0 * (out.x - 100.0);
    assert!(cross.abs() <= 60.0, "not collinear: {cross}");
    let length = out.distance(Point::new(100.0, 100.0));
    assert!((length - 40.0).abs() < 2.0, "length changed: {length}");
}

#[test]
fn shapes_and_curve_ops() {
    let mut fixture = Fixture::new();
    fixture.edit(|draft| {
        draft
            .add_shape_contour(Rect::new(10.0, 20.0, 110.0, 220.0), true)
            .unwrap();
    });
    let contour = fixture.view().contours().next().unwrap();
    assert_eq!(contour.points().count(), 12);
    assert!(contour.is_closed());
    let oncurves: Vec<_> = contour
        .points()
        .filter(|point| point.point_type() != LayerPointType::OffCurve)
        .map(|point| (point.id(), point.position()))
        .collect();
    fixture.edit(|draft| {
        draft.balance_handles(&[]).unwrap();
    });
    let after = fixture.points();
    for point in oncurves {
        assert!(
            after.contains(&point),
            "balancing moved an ellipse endpoint"
        );
    }
}

#[test]
fn independent_edit_contexts_snap_without_changing_document_policy() {
    let mut fixture = Fixture::new();
    let points = fixture.edit(|draft| rectangle(draft, Rect::new(0.0, 0.0, 100.0, 100.0)));
    let address = GlyphLayerAddress {
        glyph: "test".into(),
        layer: fixture.layer.clone(),
    };
    let mut fine = fixture
        .project
        .begin_document_layer_transaction(&address)
        .unwrap();
    let mut coarse = fixture
        .project
        .begin_document_layer_transaction(&address)
        .unwrap();
    fine.draft_mut().set_grid_spacing(1.0);
    coarse.draft_mut().set_grid_spacing(8.0);
    for invalid in [f64::NAN, f64::INFINITY, -1.0] {
        assert!(!coarse.draft_mut().set_grid_spacing(invalid));
    }
    fine.draft_mut()
        .translate_points(&points[..1], &[], Vec2::new(6.0, 6.0), false)
        .unwrap();
    coarse
        .draft_mut()
        .translate_points(&points[..1], &[], Vec2::new(6.0, 6.0), false)
        .unwrap();
    assert_eq!(
        coarse
            .draft_mut()
            .view()
            .contours()
            .next()
            .unwrap()
            .points()
            .next()
            .unwrap()
            .position(),
        Point::new(8.0, 8.0),
    );
    fixture
        .project
        .commit_document_layer_transaction(fine)
        .unwrap();
    assert_eq!(fixture.points()[0].1, Point::new(6.0, 6.0));
    // The other context has its own policy and geometry, but must not overwrite a newer edit.
    assert!(
        fixture
            .project
            .commit_document_layer_transaction(coarse)
            .is_err()
    );
    let revision = fixture.project.document_revision();
    fixture.edit(|draft| {
        draft.set_grid_spacing(8.0);
    });
    assert_eq!(fixture.project.document_revision(), revision);
}

#[test]
fn fillets_report_when_their_sides_limit_them() {
    // Two corners share an 18.4 unit side, so each fillet may start 8.27 units from its corner.
    let corners = [
        (160.0, 120.0),
        (232.0, 192.0),
        (219.0, 205.0),
        (151.0, 137.0),
        (82.0, 205.0),
        (69.0, 192.0),
        (141.0, 120.0),
        (141.0, 95.0),
        (94.0, 95.0),
        (94.0, 77.0),
        (141.0, 77.0),
        (141.0, 2.0),
        (160.0, 2.0),
        (160.0, 77.0),
        (207.0, 77.0),
        (207.0, 95.0),
        (160.0, 95.0),
    ];
    let mut fixture = Fixture::new();
    fixture.edit(|draft| {
        let (contour, _) = draft
            .start_contour(Point::new(corners[0].0, corners[0].1))
            .expect("start");
        for &(x, y) in &corners[1..] {
            draft
                .append_contour_segment(contour, None, Point::new(x, y), false)
                .expect("line");
        }
        draft.close_contour(contour, None).expect("close");
    });
    let shared: Vec<_> = [(82.0, 205.0), (69.0, 192.0)]
        .into_iter()
        .map(|(x, y)| point_at(&fixture, Point::new(x, y)))
        .collect();
    let open = point_at(&fixture, Point::new(141.0, 2.0));
    let selection = fixture.edit(|draft| {
        draft
            .round_selected_corners_to_radius(&shared, 8.3, 0.0)
            .unwrap()
            .expect("fillets")
    });
    let open_selection = fixture.edit(|draft| {
        draft
            .round_selected_corners_to_radius(&[open], 4.0, 0.6)
            .unwrap()
            .expect("fillet")
    });

    // A radius of 8.3 nearly fills the shared side, so smoothing has almost no room left,
    // and asking again changes nothing.
    fixture.edit(|draft| draft.smooth_selected_fillets(&selection, 0.6).unwrap());
    assert!(
        fixture
            .edit(|draft| draft.smooth_selected_fillets(&selection, 0.6))
            .unwrap()
            .is_none()
    );
    let shapes = fixture.edit(|draft| draft.selected_fillet_shapes(&selection));
    assert_eq!(shapes.len(), 2, "{shapes:?}");
    assert!(shapes.iter().all(|shape| shape.limited), "{shapes:?}");
    assert!(
        shapes.iter().all(|shape| shape.smoothing < 0.01),
        "{shapes:?}"
    );
    let shapes = fixture.edit(|draft| draft.selected_fillet_shapes(&open_selection));
    assert_eq!(shapes.len(), 1, "{shapes:?}");
    assert!(!shapes[0].limited, "{shapes:?}");
    // Whole-unit endpoints hold this small fillet's smoothing within its tolerance only.
    assert!(
        close(shapes[0].smoothing, 0.6, shapes[0].smoothing_tolerance),
        "{shapes:?}"
    );
}

/// Draw a closed contour of straight lines through `corners`.
fn polygon(draft: &mut LayerEditDraft, corners: &[(f64, f64)]) {
    let (contour, _) = draft
        .start_contour(Point::new(corners[0].0, corners[0].1))
        .expect("start");
    for &(x, y) in &corners[1..] {
        draft
            .append_contour_segment(contour, None, Point::new(x, y), false)
            .expect("line");
    }
    draft.close_contour(contour, None).expect("close");
}

/// An L-shaped stroke whose vertical leg is 30 units wide and whose horizontal leg is
/// `horizontal_width` units wide, with its outer corner at the origin.
fn l_shaped_stroke(fixture: &mut Fixture, horizontal_width: f64) -> (PointId, PointId) {
    fixture.edit(|draft| {
        polygon(
            draft,
            &[
                (0.0, 0.0),
                (300.0, 0.0),
                (300.0, horizontal_width),
                (30.0, horizontal_width),
                (30.0, 300.0),
                (0.0, 300.0),
            ],
        )
    });
    (
        point_at(fixture, Point::ORIGIN),
        point_at(fixture, Point::new(30.0, horizontal_width)),
    )
}

/// The middle and shape of every fillet in the glyph, smallest radius first.
fn annotations_by_radius(fixture: &mut Fixture) -> Vec<(Point, crate::font::FilletShape)> {
    let mut annotations: Vec<_> = fixture.edit(|draft| {
        draft
            .fillet_annotations()
            .into_iter()
            .map(|annotation| (annotation.middle, annotation.shape))
            .collect()
    });
    annotations.sort_by(|(_, first), (_, second)| first.radius.total_cmp(&second.radius));
    annotations
}

#[test]
fn concentric_rounding_shares_a_centre_on_an_l_shaped_stroke() {
    let mut fixture = Fixture::new();
    let (outer, inner) = l_shaped_stroke(&mut fixture, 30.0);
    let report = fixture.edit(|draft| {
        draft
            .round_selected_corners_concentric(&[outer, inner], 40.0, 0.0)
            .unwrap()
            .expect("concentric fillets")
    });
    assert_eq!(report.concentric_pairs, 1, "{report:?}");
    assert_eq!(report.mismatched_pairs, 0, "{report:?}");
    assert_eq!(report.selection.len(), 4, "{report:?}");
    for position in [(70.0, 0.0), (0.0, 70.0), (70.0, 30.0), (30.0, 70.0)] {
        point_at(&fixture, Point::new(position.0, position.1));
    }
    let annotations = annotations_by_radius(&mut fixture);
    assert_eq!(annotations.len(), 2, "{annotations:?}");
    let [(inner_middle, inner_shape), (outer_middle, outer_shape)] =
        [annotations[0], annotations[1]];
    assert!(close(inner_shape.radius, 40.0, 1e-9), "{inner_shape:?}");
    assert!(close(outer_shape.radius, 70.0, 1e-9), "{outer_shape:?}");
    // Both middles lie on the bend's bisector, one stroke width apart, around the centre (70, 70).
    for (middle, radius) in [(inner_middle, 40.0), (outer_middle, 70.0)] {
        assert!(close(middle.x, middle.y, 1e-9), "{middle:?}");
        let centre = middle + Vec2::new(1.0, 1.0) * (radius / 2.0_f64.sqrt());
        assert!(centre.distance(Point::new(70.0, 70.0)) < 1e-9, "{centre:?}");
    }
    assert!(close(inner_middle.distance(outer_middle), 30.0, 1e-9));

    // The same values change nothing, and new values reshape both fillets in place.
    fixture.edit(|draft| {
        assert!(
            draft
                .round_selected_corners_concentric(&report.selection, 40.0, 0.0)
                .unwrap()
                .is_none(),
            "rounding again changes nothing"
        );
    });
    let identities: HashSet<_> = fixture.points().into_iter().map(|(id, _)| id).collect();
    let reshaped = fixture.edit(|draft| {
        draft
            .round_selected_corners_concentric(&report.selection[..1], 10.0, 0.0)
            .unwrap()
            .expect("reshaped fillets")
    });
    assert_eq!(
        reshaped.concentric_pairs, 0,
        "one selected fillet has no partner"
    );
    let after: HashSet<_> = fixture.points().into_iter().map(|(id, _)| id).collect();
    assert_eq!(after, identities, "reshaping keeps every point identity");
    let reshaped = fixture.edit(|draft| {
        draft
            .round_selected_corners_concentric(&report.selection, 10.0, 0.0)
            .unwrap()
            .expect("reshaped fillets")
    });
    assert_eq!(reshaped.concentric_pairs, 1, "{reshaped:?}");
    let radii: Vec<_> = annotations_by_radius(&mut fixture)
        .into_iter()
        .map(|(_, shape)| shape.radius)
        .collect();
    assert!(
        close(radii[0], 10.0, 1e-9) && close(radii[1], 40.0, 1e-9),
        "{radii:?}"
    );
}

#[test]
fn concentric_smoothing_adds_the_same_length_to_both_fillets() {
    let mut fixture = Fixture::new();
    let (outer, inner) = l_shaped_stroke(&mut fixture, 30.0);
    let report = fixture.edit(|draft| {
        draft
            .round_selected_corners_concentric(&[outer, inner], 40.0, 0.6)
            .unwrap()
            .expect("concentric fillets")
    });
    // Smoothing moves the inner ends 24 units out along each line, and the outer ends as far,
    // so both fillets leave their lines at the same place across the stroke.
    for position in [(94.0, 30.0), (30.0, 94.0), (94.0, 0.0), (0.0, 94.0)] {
        point_at(&fixture, Point::new(position.0, position.1));
    }
    let annotations = annotations_by_radius(&mut fixture);
    let [(inner_middle, inner_shape), (outer_middle, outer_shape)] =
        [annotations[0], annotations[1]];
    assert!(close(inner_shape.radius, 40.0, 1e-9), "{inner_shape:?}");
    assert!(close(inner_shape.smoothing, 0.6, 1e-9), "{inner_shape:?}");
    assert!(close(outer_shape.radius, 70.0, 1e-9), "{outer_shape:?}");
    assert!(
        close(outer_shape.smoothing, 0.6 * 40.0 / 70.0, 1e-9),
        "{outer_shape:?}"
    );
    assert!(close(inner_middle.distance(outer_middle), 30.0, 1e-9));

    // Radius and Smoothing describe the inner corner of the pair.
    let shapes = fixture.edit(|draft| draft.selected_concentric_fillet_shapes(&report.selection));
    assert_eq!(shapes.len(), 1, "{shapes:?}");
    assert!(close(shapes[0].radius, 40.0, 1e-9), "{shapes:?}");

    let smoothed = fixture.edit(|draft| {
        draft
            .smooth_selected_fillets_concentric(&report.selection, 0.3)
            .unwrap()
            .expect("smoothed fillets")
    });
    assert_eq!(smoothed.concentric_pairs, 1, "{smoothed:?}");
    let shapes: Vec<_> = annotations_by_radius(&mut fixture)
        .into_iter()
        .map(|(_, shape)| shape)
        .collect();
    assert!(close(shapes[0].radius, 40.0, 1e-9), "{shapes:?}");
    assert!(close(shapes[0].smoothing, 0.3, 1e-9), "{shapes:?}");
    assert!(close(shapes[1].radius, 70.0, 1e-9), "{shapes:?}");
    assert!(
        close(shapes[1].smoothing, 0.3 * 40.0 / 70.0, 1e-9),
        "{shapes:?}"
    );
    fixture.edit(|draft| {
        assert!(
            draft
                .smooth_selected_fillets_concentric(&smoothed.selection, 0.3)
                .unwrap()
                .is_none(),
            "smoothing again changes nothing"
        );
    });
}

#[test]
fn concentric_rounding_pairs_a_contour_with_its_counter() {
    let mut fixture = Fixture::new();
    fixture.edit(|draft| {
        rectangle(draft, Rect::new(0.0, 0.0, 200.0, 200.0));
        let counter = rectangle(draft, Rect::new(30.0, 30.0, 170.0, 170.0));
        assert!(draft.reverse_contours(&counter[..1]).unwrap());
    });
    let everything: Vec<_> = fixture.points().into_iter().map(|(id, _)| id).collect();
    let report = fixture.edit(|draft| {
        draft
            .round_selected_corners_concentric(&everything, 20.0, 0.0)
            .unwrap()
            .expect("concentric fillets")
    });
    assert_eq!(report.concentric_pairs, 4, "{report:?}");
    assert_eq!(report.mismatched_pairs, 0, "{report:?}");
    let annotations = annotations_by_radius(&mut fixture);
    assert_eq!(annotations.len(), 8, "{annotations:?}");
    let centre = |(middle, shape): (Point, crate::font::FilletShape)| {
        let inward = (Point::new(100.0, 100.0) - middle).normalize();
        middle + inward * shape.radius
    };
    for &(middle, shape) in &annotations[..4] {
        assert!(close(shape.radius, 20.0, 1e-9), "{shape:?}");
        let inner_centre = centre((middle, shape));
        assert!(
            annotations[4..].iter().any(|&(outer_middle, outer_shape)| {
                close(outer_shape.radius, 50.0, 1e-9)
                    && centre((outer_middle, outer_shape)).distance(inner_centre) < 1e-9
            }),
            "{annotations:?}"
        );
    }
}

#[test]
fn concentric_rounding_stretches_the_outer_corner_of_legs_of_different_widths() {
    // The horizontal leg is 20 units wide and the vertical leg 30.
    let mut fixture = Fixture::new();
    let (outer, inner) = l_shaped_stroke(&mut fixture, 20.0);
    let report = fixture.edit(|draft| {
        draft
            .round_selected_corners_concentric(&[outer, inner], 40.0, 0.0)
            .unwrap()
            .expect("concentric fillets")
    });
    assert_eq!(report.concentric_pairs, 1, "{report:?}");
    assert_eq!(report.mismatched_pairs, 1, "{report:?}");
    // The inner fillet's centre is (70, 60). An ellipse around it touches the outer lines
    // straight below and straight beside that centre.
    for position in [
        Point::new(70.0, 20.0),
        Point::new(30.0, 60.0),
        Point::new(70.0, 0.0),
        Point::new(0.0, 60.0),
    ] {
        point_at(&fixture, position);
    }
    let annotations = annotations_by_radius(&mut fixture);
    assert_eq!(annotations.len(), 2, "{annotations:?}");
    let (inner_middle, inner_shape) = annotations[0];
    assert!(close(inner_shape.radius, 40.0, 1e-9), "{inner_shape:?}");
    let diagonal = std::f64::consts::FRAC_1_SQRT_2;
    let centre = Point::new(70.0, 60.0);
    assert!(
        inner_middle.distance(centre - Vec2::new(40.0, 40.0) * diagonal) < 1e-9,
        "{inner_middle:?}"
    );
    let (outer_middle, _) = annotations[1];
    assert!(
        outer_middle.distance(centre - Vec2::new(70.0, 60.0) * diagonal) < 1e-9,
        "the outer middle lies on the ellipse with semi-axes 70 and 60: {outer_middle:?}"
    );
    let shapes = fixture.edit(|draft| draft.selected_concentric_fillet_shapes(&report.selection));
    assert_eq!(
        shapes.len(),
        1,
        "only the inner corner is shown: {shapes:?}"
    );
    let again = fixture.edit(|draft| {
        draft
            .round_selected_corners_concentric(&report.selection, 40.0, 0.0)
            .unwrap()
    });
    assert_eq!(again, None, "the same values change nothing");
}

#[test]
fn concentric_rounding_follows_a_diagonal_stroke() {
    // A 30 unit stroke turns from a horizontal leg into a 45 degree leg.
    let inner_x = 30.0 + 30.0 * 2.0_f64.sqrt();
    let far_x = inner_x + 300.0;
    let cap = (far_x + 330.0) * 0.5;
    let mut fixture = Fixture::new();
    fixture.edit(|draft| {
        polygon(
            draft,
            &[
                (0.0, 0.0),
                (400.0, 0.0),
                (400.0, 30.0),
                (inner_x, 30.0),
                (far_x, 330.0),
                (cap, cap),
            ],
        )
    });
    let selected = [
        point_at(&fixture, Point::ORIGIN),
        point_at(&fixture, Point::new(inner_x, 30.0)),
    ];
    let report = fixture.edit(|draft| {
        draft
            .round_selected_corners_concentric(&selected, 20.0, 0.5)
            .unwrap()
            .expect("concentric fillets")
    });
    assert_eq!(report.concentric_pairs, 1, "{report:?}");
    let annotations = annotations_by_radius(&mut fixture);
    let [(inner_middle, inner_shape), (outer_middle, outer_shape)] =
        [annotations[0], annotations[1]];
    assert!(close(inner_shape.radius, 20.0, 1e-9), "{inner_shape:?}");
    assert!(close(outer_shape.radius, 50.0, 1e-9), "{outer_shape:?}");
    // Whole-unit endpoints on the horizontal lines hold smoothing within their tolerance only.
    assert!(
        close(
            outer_shape.smoothing,
            0.5 * 20.0 / 50.0,
            outer_shape.smoothing_tolerance + inner_shape.smoothing_tolerance
        ),
        "{outer_shape:?}"
    );
    // Both middles lie on the bisector at 22.5 degrees, one stroke width apart.
    let bisector = Vec2::from_angle(std::f64::consts::PI / 8.0);
    for middle in [inner_middle, outer_middle] {
        assert!(bisector.cross(middle.to_vec2()).abs() < 1e-9, "{middle:?}");
    }
    assert!(close(inner_middle.distance(outer_middle), 30.0, 1e-9));
    fixture.edit(|draft| {
        assert!(
            draft
                .round_selected_corners_concentric(&report.selection, 20.0, 0.5)
                .unwrap()
                .is_none(),
            "rounding again changes nothing"
        );
    });
}

#[test]
fn small_fillets_keep_the_requested_smoothing_exactly() {
    // Rounding the ends to whole units once turned 60% into 62% at radius 8 and 57% at 14.
    for (radius, end) in [(8.0, 12.8), (14.0, 22.4), (26.5, 42.4)] {
        let mut fixture = Fixture::new();
        fixture.edit(|draft| polygon(draft, &[(0.0, 0.0), (300.0, 0.0), (0.0, 300.0)]));
        let corner = point_at(&fixture, Point::ORIGIN);
        let selection = fixture.edit(|draft| {
            draft
                .round_selected_corners_to_radius(&[corner], radius, 0.6)
                .unwrap()
                .expect("fillet")
        });
        let shape = fillet_shape(&mut fixture, &selection);
        assert!(close(shape.radius, radius, 1e-9), "{shape:?}");
        assert!(close(shape.smoothing, 0.6, 1e-9), "{shape:?}");
        point_at(&fixture, Point::new(end, 0.0));
        let again = fixture.edit(|draft| {
            draft
                .round_selected_corners_to_radius(&selection, radius, 0.6)
                .unwrap()
        });
        assert_eq!(
            again, None,
            "the same values change nothing at radius {radius}"
        );
    }
}

#[test]
fn concentric_smoothing_lines_up_the_ends_of_legs_of_different_widths() {
    // The horizontal leg is 20 units wide and the vertical leg 30.
    let mut fixture = Fixture::new();
    let (outer, inner) = l_shaped_stroke(&mut fixture, 20.0);
    let report = fixture.edit(|draft| {
        draft
            .round_selected_corners_concentric(&[outer, inner], 40.0, 0.6)
            .unwrap()
            .expect("concentric fillets")
    });
    assert_eq!(report.mismatched_pairs, 1, "{report:?}");
    // The inner fillet leaves its lines 64 units from its corner at (30, 20), and the outer
    // fillet leaves its lines straight across the stroke from there.
    for position in [
        Point::new(94.0, 20.0),
        Point::new(30.0, 84.0),
        Point::new(94.0, 0.0),
        Point::new(0.0, 84.0),
    ] {
        point_at(&fixture, position);
    }
    let annotations = annotations_by_radius(&mut fixture);
    let diagonal = std::f64::consts::FRAC_1_SQRT_2;
    let (outer_middle, _) = annotations[1];
    assert!(
        outer_middle.distance(Point::new(70.0, 60.0) - Vec2::new(70.0, 60.0) * diagonal) < 1e-9,
        "the outer middle stays on the ellipse: {outer_middle:?}"
    );
    let again = fixture.edit(|draft| {
        draft
            .round_selected_corners_concentric(&report.selection, 40.0, 0.6)
            .unwrap()
    });
    assert_eq!(again, None, "the same values change nothing");
}

#[test]
fn fillet_annotations_mark_concentric_pairs() {
    let concentric = |fixture: &mut Fixture| -> Vec<bool> {
        fixture.edit(|draft| {
            draft
                .fillet_annotations()
                .into_iter()
                .map(|annotation| annotation.concentric)
                .collect()
        })
    };
    for horizontal_width in [30.0, 20.0] {
        let mut fixture = Fixture::new();
        let (outer, inner) = l_shaped_stroke(&mut fixture, horizontal_width);
        fixture.edit(|draft| {
            draft
                .round_selected_corners_concentric(&[outer, inner], 40.0, 0.6)
                .unwrap()
                .expect("concentric fillets")
        });
        assert_eq!(
            concentric(&mut fixture),
            [true, true],
            "legs {horizontal_width} and 30"
        );
    }
    let mut fixture = Fixture::new();
    let (outer, inner) = l_shaped_stroke(&mut fixture, 30.0);
    fixture.edit(|draft| {
        draft
            .round_selected_corners_to_radius(&[outer, inner], 40.0, 0.6)
            .unwrap()
            .expect("independent fillets")
    });
    assert_eq!(
        concentric(&mut fixture),
        [false, false],
        "equal radii do not share a centre"
    );
}

/// An L-shaped stroke 18 units wide whose legs are `length` units long, with its outer corner
/// at the origin.
fn short_l_shaped_stroke(fixture: &mut Fixture, length: f64) -> (PointId, PointId) {
    fixture.edit(|draft| {
        polygon(
            draft,
            &[
                (0.0, 0.0),
                (length, 0.0),
                (length, 18.0),
                (18.0, 18.0),
                (18.0, length),
                (0.0, length),
            ],
        )
    });
    (
        point_at(fixture, Point::ORIGIN),
        point_at(fixture, Point::new(18.0, 18.0)),
    )
}

/// Whether each fillet in the glyph counts as concentric, smallest radius first.
fn concentric_flags(fixture: &mut Fixture) -> Vec<bool> {
    let mut annotations = fixture.edit(|draft| draft.fillet_annotations());
    annotations.sort_by(|first, second| first.shape.radius.total_cmp(&second.shape.radius));
    annotations
        .into_iter()
        .map(|annotation| annotation.concentric)
        .collect()
}

#[test]
fn concentric_rounding_keeps_the_stroke_width_where_short_sides_limit_the_outer_fillet() {
    let mut fixture = Fixture::new();
    let (outer, inner) = short_l_shaped_stroke(&mut fixture, 80.0);
    let report = fixture.edit(|draft| {
        draft
            .round_selected_corners_concentric(&[outer, inner], 70.0, 0.0)
            .unwrap()
            .expect("concentric fillets")
    });
    assert_eq!(report.concentric_pairs, 1, "{report:?}");
    // The outer sides allow a radius of 72, so the inner fillet takes 72 - 18 and not the 55.8
    // its own sides would allow.
    let annotations = annotations_by_radius(&mut fixture);
    let [(inner_middle, inner_shape), (outer_middle, outer_shape)] =
        [annotations[0], annotations[1]];
    assert!(close(inner_shape.radius, 54.0, 1e-9), "{inner_shape:?}");
    assert!(close(outer_shape.radius, 72.0, 1e-9), "{outer_shape:?}");
    assert!(
        close(inner_middle.distance(outer_middle), 18.0, 1e-9),
        "the stroke is as wide in the bend as on its legs"
    );
    for (middle, radius) in [(inner_middle, 54.0), (outer_middle, 72.0)] {
        let centre = middle + Vec2::new(1.0, 1.0) * (radius / 2.0_f64.sqrt());
        assert!(centre.distance(Point::new(72.0, 72.0)) < 1e-9, "{centre:?}");
    }
    // The Radius field may keep showing 70, because the bend holds the inner fillet below it.
    let shapes = fixture.edit(|draft| draft.selected_concentric_fillet_shapes(&report.selection));
    assert_eq!(shapes.len(), 1, "{shapes:?}");
    assert!(shapes[0].limited, "{shapes:?}");
    assert_eq!(concentric_flags(&mut fixture), [true, true]);
    fixture.edit(|draft| {
        assert!(
            draft
                .round_selected_corners_concentric(&report.selection, 70.0, 0.0)
                .unwrap()
                .is_none(),
            "rounding again changes nothing"
        );
    });
}

#[test]
fn concentric_smoothing_shrinks_before_the_radius_where_the_outer_sides_are_short() {
    let mut fixture = Fixture::new();
    let (outer, inner) = short_l_shaped_stroke(&mut fixture, 80.0);
    fixture.edit(|draft| {
        draft
            .round_selected_corners_concentric(&[outer, inner], 30.0, 1.0)
            .unwrap()
            .expect("concentric fillets")
    });
    // The outer ends may lie 72 units from the outer corner, which is 54 from the inner one.
    for position in [(72.0, 18.0), (18.0, 72.0), (72.0, 0.0), (0.0, 72.0)] {
        point_at(&fixture, Point::new(position.0, position.1));
    }
    let annotations = annotations_by_radius(&mut fixture);
    let [(inner_middle, inner_shape), (outer_middle, outer_shape)] =
        [annotations[0], annotations[1]];
    assert!(close(inner_shape.radius, 30.0, 1e-9), "{inner_shape:?}");
    assert!(close(inner_shape.smoothing, 0.8, 1e-9), "{inner_shape:?}");
    assert!(close(outer_shape.radius, 48.0, 1e-9), "{outer_shape:?}");
    assert!(close(inner_middle.distance(outer_middle), 18.0, 1e-9));
    assert_eq!(concentric_flags(&mut fixture), [true, true]);
}

#[test]
fn concentric_rounding_turns_around_a_sharp_inner_corner_in_a_tight_bend() {
    let mut fixture = Fixture::new();
    // The outer sides allow a radius of 18.45, which leaves no room for an inner fillet.
    let (outer, inner) = short_l_shaped_stroke(&mut fixture, 20.5);
    let report = fixture.edit(|draft| {
        draft
            .round_selected_corners_concentric(&[outer, inner], 40.0, 0.5)
            .unwrap()
            .expect("an outer fillet")
    });
    assert_eq!(report.concentric_pairs, 1, "{report:?}");
    assert_eq!(report.tight_pairs, 0, "{report:?}");
    assert_eq!(point_at(&fixture, Point::new(18.0, 18.0)), inner);
    assert!(
        report.selection.contains(&inner),
        "the sharp inner corner stays selected"
    );
    let annotations = annotations_by_radius(&mut fixture);
    assert_eq!(annotations.len(), 1, "{annotations:?}");
    let (middle, shape) = annotations[0];
    assert!(close(shape.radius, 18.0, 1e-9), "{shape:?}");
    assert!(
        close(middle.distance(Point::new(18.0, 18.0)), 18.0, 1e-9),
        "{middle:?}"
    );
}

#[test]
fn a_bend_too_tight_for_any_concentric_fillet_is_reported_and_not_counted() {
    let mut fixture = Fixture::new();
    // The outer sides allow a radius of 17.1, less than the stroke is wide.
    let (outer, inner) = short_l_shaped_stroke(&mut fixture, 19.0);
    let report = fixture.edit(|draft| {
        draft
            .round_selected_corners_concentric(&[outer, inner], 40.0, 0.0)
            .unwrap()
            .expect("an outer fillet")
    });
    assert_eq!(report.concentric_pairs, 0, "{report:?}");
    assert_eq!(report.tight_pairs, 1, "{report:?}");
    assert!(report.selection.contains(&inner), "{report:?}");
    let annotations = annotations_by_radius(&mut fixture);
    assert_eq!(annotations.len(), 1, "{annotations:?}");
    assert!(
        close(annotations[0].1.radius, 17.1, 1e-9),
        "{annotations:?}"
    );
    assert_eq!(concentric_flags(&mut fixture), [false]);
}

#[test]
fn fillets_that_their_sides_limited_separately_do_not_count_as_concentric() {
    let mut fixture = Fixture::new();
    let (outer, inner) = short_l_shaped_stroke(&mut fixture, 80.0);
    let selection = fixture.edit(|draft| {
        draft
            .round_selected_corners_to_radius(&[outer, inner], 70.0, 0.0)
            .unwrap()
            .expect("independent fillets")
    });
    let radii: Vec<_> = annotations_by_radius(&mut fixture)
        .into_iter()
        .map(|(_, shape)| shape.radius)
        .collect();
    assert!(
        close(radii[0], 55.8, 1e-9) && close(radii[1], 70.0, 1e-9),
        "{radii:?}"
    );
    assert_eq!(concentric_flags(&mut fixture), [false, false]);
    // Concentric rounding then brings the inner fillet down to the outer one's centre.
    fixture.edit(|draft| {
        draft
            .round_selected_corners_concentric(&selection, 70.0, 0.0)
            .unwrap()
            .expect("concentric fillets")
    });
    assert_eq!(concentric_flags(&mut fixture), [true, true]);
}

#[test]
fn concentric_rounding_pairs_the_bend_of_a_tapering_stroke() {
    // An arrow head whose notch runs about five degrees steeper than its lower edge.
    let (tip, top, notch, bend) = ((0.0, 0.0), (60.0, 58.0), (110.0, 0.0), (84.0, -80.0));
    let mut fixture = Fixture::new();
    fixture.edit(|draft| {
        polygon(
            draft,
            &[tip, top, notch, (200.0, 0.0), (200.0, -80.0), bend],
        )
    });
    let point = |(x, y): (f64, f64)| Point::new(x, y);
    let (inner, outer) = (
        point_at(&fixture, point(notch)),
        point_at(&fixture, point(bend)),
    );
    let report = fixture.edit(|draft| {
        draft
            .round_selected_corners_concentric(&[inner, outer], 12.0, 0.0)
            .unwrap()
            .expect("concentric fillets")
    });
    assert_eq!(report.concentric_pairs, 1, "{report:?}");
    assert_eq!(report.mismatched_pairs, 1, "{report:?}");
    let annotations = annotations_by_radius(&mut fixture);
    assert_eq!(annotations.len(), 2, "{annotations:?}");
    assert!(
        close(annotations[0].1.radius, 12.0, 1e-9),
        "{annotations:?}"
    );
    assert!(annotations[1].1.radius > 40.0, "{annotations:?}");
    assert_eq!(concentric_flags(&mut fixture), [true, true]);

    // The outer fillet touches each of its lines at the point nearest to the inner centre.
    let positions: HashMap<_, _> = fixture.points().into_iter().collect();
    let ends: Vec<Point> = report.selection.iter().map(|id| positions[id]).collect();
    let unit = |from: Point, to: Point| (to - from).normalize();
    let (along_notch, along_top) = (
        unit(point(notch), point(top)),
        unit(point(notch), Point::new(200.0, 0.0)),
    );
    let inner_end = ends
        .iter()
        .find(|end| end.y == 0.0)
        .expect("the inner fillet ends on the top edge");
    let tangent_offset = inner_end.distance(point(notch));
    let centre = point(notch)
        + (along_notch + along_top) * (tangent_offset / (1.0 + along_notch.dot(along_top)));
    let on_bottom = ends
        .iter()
        .find(|end| end.y == -80.0)
        .expect("the outer fillet ends on the bottom edge");
    assert!(
        close(on_bottom.x, centre.x, 1e-6),
        "{on_bottom:?} {centre:?}"
    );
    let along_lower = unit(point(bend), point(tip));
    let on_lower = ends
        .iter()
        .find(|end| end.y < 0.0 && end.y > -80.0)
        .expect("the outer fillet ends on the lower edge");
    assert!(
        (*on_lower - centre).dot(along_lower).abs() < 1e-6,
        "{on_lower:?} {centre:?}"
    );
}

/// Where a leg tapers toward the bend, the bend carries on from the narrow end: the stroke is
/// nowhere thinner inside the bend than at the thinner of its two ends.
#[test]
fn a_tapering_bend_has_no_thin_spot_in_its_middle() {
    use kurbo::{CubicBez, Line, ParamCurve, ParamCurveNearest};

    let (tip, top, notch, bend) = ((0.0, 0.0), (60.0, 58.0), (110.0, 0.0), (84.0, -80.0));
    let far = (200.0, -80.0);
    let mut fixture = Fixture::new();
    fixture.edit(|draft| polygon(draft, &[tip, top, notch, (200.0, 0.0), far, bend]));
    let point = |(x, y): (f64, f64)| Point::new(x, y);
    let selected = [
        point_at(&fixture, point(notch)),
        point_at(&fixture, point(bend)),
    ];
    fixture.edit(|draft| {
        draft
            .round_selected_corners_concentric(&selected, 12.0, 0.0)
            .unwrap()
            .expect("concentric fillets")
    });
    // The contour runs tip, top, inner fillet, two corners, outer fillet.
    let positions: Vec<Point> = fixture.points().into_iter().map(|(_, at)| at).collect();
    assert_eq!(positions.len(), 12, "{positions:?}");
    let inner = CubicBez::new(positions[2], positions[3], positions[4], positions[5]);
    let outer = CubicBez::new(positions[8], positions[9], positions[10], positions[11]);
    let outer_edges = [
        Line::new(point(far), outer.p0),
        Line::new(outer.p3, point(tip)),
    ];
    let width = |at: Point| {
        outer_edges
            .iter()
            .map(|edge| edge.nearest(at, 1e-9).distance_sq)
            .chain([outer.nearest(at, 1e-9).distance_sq])
            .fold(f64::INFINITY, f64::min)
            .sqrt()
    };
    let widths: Vec<f64> = (0..=40)
        .map(|step| width(inner.eval(f64::from(step) / 40.0)))
        .collect();
    let (first, last) = (widths[0], widths[40]);
    let narrowest = widths.iter().copied().fold(f64::INFINITY, f64::min);
    assert!(
        narrowest >= first.min(last) - 0.01 * first.max(last),
        "the stroke is {narrowest} wide inside the bend, between {first} and {last} at its ends"
    );
}
