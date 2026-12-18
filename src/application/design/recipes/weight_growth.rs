// Copyright 2026 the Runebender Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A compact profile of opposite edges with a shared zero line and a live weight cursor.

use crate::application::design::{Space, Stroke, theme::Palette};
use crate::application::widgets::{
    keyed_canvas::keyed_canvas,
    text_label::{self, Anchor},
};
use masonry::imaging::Painter;
use masonry::kurbo::{Affine, BezPath, Circle, Line, Point, Shape as _, Stroke as Pen};
use masonry::layout::{Dim, Length};
use masonry::properties::Dimensions;
use runebender::analysis::weight_growth::{EdgeGrowth, GrowthGroup};
use std::sync::Arc;
use xilem::WidgetView;
use xilem::style::Style;
use xilem::view::sized_box;

fn reading(samples: &[(f64, EdgeGrowth)], weight: f64) -> EdgeGrowth {
    let index = samples.partition_point(|(w, _)| *w < weight);
    let (a, low) = samples[index.saturating_sub(1)];
    let (b, high) = samples[index.min(samples.len() - 1)];
    if b <= a {
        return low;
    }
    let fraction = (weight - a) / (b - a);
    let interpolate =
        |x: Option<f64>, y: Option<f64>| x.zip(y).map(|(x, y)| x + (y - x) * fraction);
    EdgeGrowth {
        inward: interpolate(low.inward, high.inward),
        outward: interpolate(low.outward, high.outward),
    }
}

fn value(amount: Option<f64>) -> String {
    match amount {
        Some(v) if v.abs() < 0.05 => "0".into(),
        Some(v) => format!("{v:+.1}"),
        None => "–".into(),
    }
}

pub(super) fn chart<State: 'static>(
    pal: &Palette,
    group: Arc<GrowthGroup>,
    outline: Arc<BezPath>,
    weights: Vec<f64>,
    weight: f64,
    reference: f64,
    extent: f64,
) -> impl WidgetView<State> + use<State> {
    let ink = pal.text;
    let muted = pal.text_muted;
    let rule = pal.field_outline;
    let colors =
        ["blue", "orange"].map(|name| pal.mark(name).map_or(ink, |mark| pal.mark_accent(mark)));
    let font = pal.typography.body_size;
    let current = reading(&group.samples, weight);
    let inside = format!("Inward {}", value(current.inward));
    let outside = format!("Outward {}", value(current.outward));
    let description = format!(
        "Contours {:?}. Weight {weight:.0} relative to {reference:.0}. {inside}, {outside} font units.",
        group.contours.iter().map(|i| i + 1).collect::<Vec<_>>()
    );
    let key = (
        group.clone(),
        outline.clone(),
        weights.clone(),
        weight,
        extent,
        colors,
        ink,
        muted,
        rule,
        font,
    );
    let canvas = keyed_canvas::<State, _, _>(key, move |_, scene, size| {
        let mut painter: Painter<'_> = Painter::new(scene);
        let margin = Space::Sm.px();
        let line = Pen::new(Stroke::Hairline.px());
        let heading = f64::from(font) * 0.6;
        let middle = size.height / 2.;
        let radius = middle - heading * 2. - margin;
        let tile = Space::Xxl.px() + Space::Md.px();
        let start = tile + Space::Md.px();
        let end = size.width - margin;
        if end <= start || radius <= 0. {
            return;
        }
        let bounds = outline.bounding_box();
        let scale = tile / bounds.width().max(bounds.height()).max(1.);
        let transform = Affine::translate((tile / 2., middle))
            * Affine::scale_non_uniform(scale, -scale)
            * Affine::translate(-bounds.center().to_vec2());
        painter.fill(transform * outline.as_ref(), rule).draw();
        painter.fill(transform * &group.outline, ink).draw();

        let minimum = weights[0];
        let maximum = weights[weights.len() - 1];
        let x =
            |w: f64| start + (end - start) * ((w - minimum) / (maximum - minimum)).clamp(0., 1.);
        let top = middle - radius;
        let bottom = middle + radius;
        let mut previous = start;
        let final_label = format!("{maximum:.0}");
        let limit = end - text_label::width(&final_label, font) - margin;
        for &w in &weights {
            let position = x(w);
            painter
                .stroke(Line::new((position, top), (position, bottom)), &line, rule)
                .draw();
            let label = format!("{w:.0}");
            let width = text_label::width(&label, font);
            let left = (position - width / 2.).max(start).min(end - width);
            if w == maximum || (left >= previous && left + width < limit) {
                text_label::draw(
                    &mut painter,
                    Point::new(left, size.height - heading),
                    &label,
                    font,
                    muted,
                    Anchor::Start,
                );
                previous = left + width + margin;
            }
        }
        painter
            .stroke(Line::new((start, middle), (end, middle)), &line, muted)
            .draw();
        let cursor = x(weight);
        painter
            .stroke(Line::new((cursor, top), (cursor, bottom)), &line, ink)
            .draw();
        let compact =
            text_label::width(&inside, font) + text_label::width(&outside, font) + Space::Md.px()
                > end - start;
        // Positive inward growth runs below zero, positive outward growth above.
        for (i, color) in colors.into_iter().enumerate() {
            let (label, anchor, position) = if i == 0 {
                (&inside, Anchor::Start, start)
            } else {
                (&outside, Anchor::End, end)
            };
            let label = if compact {
                label.replace("ward", "")
            } else {
                label.clone()
            };
            text_label::draw(
                &mut painter,
                Point::new(position, heading),
                &label,
                font,
                color,
                anchor,
            );
            let ordinate = |g: EdgeGrowth| {
                let value = if i == 0 { g.inward? } else { -g.outward? };
                Some(middle + radius * value / extent)
            };
            let Some(y) = ordinate(current) else {
                continue;
            };
            let mut path = BezPath::new();
            for &(w, sample) in &group.samples {
                if let Some(y) = ordinate(sample) {
                    let p = Point::new(x(w), y);
                    if path.elements().is_empty() {
                        path.move_to(p);
                    } else {
                        path.line_to(p);
                    }
                }
            }
            painter
                .stroke(&path, &Pen::new(Stroke::Thick.px()), color)
                .draw();
            painter
                .fill(
                    Circle::new((cursor, y), Space::Xs.px() + Stroke::Hairline.px()),
                    color,
                )
                .draw();
        }
    });
    sized_box(canvas.alt_text(description)).dims(Dimensions::new(
        Dim::Stretch,
        Dim::Fixed(Length::px(3. * pal.layout.control_height + Space::Md.px())),
    ))
}
