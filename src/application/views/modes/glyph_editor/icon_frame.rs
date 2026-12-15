// Copyright 2026 the Runebender Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The symbol template that replaces the metric frame on glyphs drawn as icons.
//!
//! The template follows the way symbol fonts such as SF Symbols are drawn.
//! The medium scale fills the band from the baseline to the cap height, so a symbol sits
//! centred on the cap-height midline beside text of the same size.
//! Small and large scale boxes show how far the drawing may grow or shrink, and the ink box
//! with its side margins shows where the drawing sits inside its advance.
//! The baseline, cap height and advance edges stay visible because the glyph is still set
//! as type.
//! A font without a cap height centres the template between its descender and ascender.

use super::*;

/// The small symbol scale relative to the medium one.
pub(super) const SMALL_SCALE: f64 = 0.78;

/// The large symbol scale relative to the medium one.
pub(super) const LARGE_SCALE: f64 = 1.29;

/// The template boxes of one icon frame, in font units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct IconTemplate {
    /// The point every scale is centred on: the advance midpoint at the cap-height midline.
    pub center: Point,
    /// The medium scale: a square as tall as the cap height, standing on the baseline.
    pub medium: Rect,
    /// The small scale, centred on the same point.
    pub small: Rect,
    /// The large scale, centred on the same point.
    pub large: Rect,
}

impl IconTemplate {
    /// The template for a glyph `advance` wide whose medium scale fills `band`.
    ///
    /// Returns `None` when the band is empty, since nothing can be centred on it.
    pub(super) fn new(advance: f64, band: (f64, f64)) -> Option<Self> {
        let (bottom, top) = band;
        let height = top - bottom;
        if !(height.is_finite() && height > 0.0 && advance.is_finite()) {
            return None;
        }
        let center = Point::new(advance / 2.0, (bottom + top) / 2.0);
        let square = |scale: f64| {
            let half = height * scale / 2.0;
            Rect::new(
                center.x - half,
                center.y - half,
                center.x + half,
                center.y + half,
            )
        };
        Some(Self {
            center,
            medium: square(1.0),
            small: square(SMALL_SCALE),
            large: square(LARGE_SCALE),
        })
    }
}

/// The vertical band the medium scale fills, from `bottom` to `top`.
///
/// Symbols sit between the baseline and the cap height.
/// A font without a cap height, such as a pure symbol font, centres them between the
/// descender and the ascender instead, as the glyph-grid preview does.
pub(super) fn icon_band(cap_height: f64, ascender: f64, descender: f64) -> Option<(f64, f64)> {
    if cap_height.is_finite() && cap_height > 0.0 {
        Some((0.0, cap_height))
    } else if ascender.is_finite() && descender.is_finite() && ascender > descender {
        Some((descender, ascender))
    } else {
        None
    }
}

impl EditorWidget {
    /// Paint the symbol template, the ink box and the type lines an icon keeps.
    pub(super) fn paint_icon_frame(&self, painter: &mut Painter<'_>, pal: &Palette) {
        let m = &self.session.metrics;
        let frame_affine = self.sort_affine();
        let advance = self.session.frame_advance();
        let rule = DesignStroke::Hairline.px();
        let line = pal.metrics_line();
        let quiet = pal.role("metricQuiet");
        let faint = quiet.with_alpha(crate::application::design::Alpha::Underlay.value() * 2.5);
        let screen = |x: f64, y: f64| frame_affine * Point::new(x, y);
        let screen_rect =
            |rect: Rect| Rect::from_points(screen(rect.x0, rect.y0), screen(rect.x1, rect.y1));

        let band = icon_band(m.cap_height, m.ascender, m.descender);
        let template = band.and_then(|band| IconTemplate::new(advance, band));
        let top = template.map_or(m.upm.max(m.ascender), |t| t.large.y1.max(m.cap_height));
        let bottom = template.map_or(m.descender, |t| t.large.y0.min(0.0));
        let x0 = screen(0.0, 0.0).x;
        let x1 = screen(advance, 0.0).x;

        // The advance edges stay, quieter than in the type frame, over the template's height.
        for x in [x0, x1] {
            painter.fill_rect(
                vertical_rule_rect(x, screen(0.0, top).y, screen(0.0, bottom).y, rule),
                quiet,
            );
        }

        if let Some(template) = template {
            // The large and small scales are dashed limits around the solid medium box.
            let dashed = Stroke::new(rule).with_dashes(0.0, [4.0, 4.0]);
            painter
                .stroke(screen_rect(template.large), &dashed, faint)
                .draw();
            painter
                .stroke(screen_rect(template.small), &dashed, faint)
                .draw();
            painter
                .stroke(screen_rect(template.medium), &Stroke::new(rule), quiet)
                .draw();
            // The keyline circle a round symbol fills.
            let medium = screen_rect(template.medium);
            painter
                .stroke(
                    Circle::new(medium.center(), medium.width().min(medium.height()) / 2.0),
                    &Stroke::new(rule),
                    faint,
                )
                .draw();
            // The centre axes run across the large box.
            let large = screen_rect(template.large);
            let center = screen(template.center.x, template.center.y);
            painter.fill_rect(
                vertical_rule_rect(center.x, large.y0, large.y1, rule),
                faint,
            );
            painter.fill_rect(
                horizontal_rule_rect(large.x0, large.x1, center.y, rule),
                faint,
            );
        }

        // The baseline and cap height run past the advance so the glyph still lines up with text.
        let reach = (x1 - x0).abs().max(1.0) * 0.25;
        let (left, right) = (x0.min(x1) - reach, x0.max(x1) + reach);
        // Without a cap height, the ascender and descender bound the band instead.
        let mut lines = vec![0.0];
        if let Some((bottom, top)) = band {
            lines.extend([bottom, top]);
        }
        for y in lines.into_iter().filter(|y| y.is_finite()) {
            painter.fill_rect(
                horizontal_rule_rect(left, right, screen(0.0, y).y, rule),
                line,
            );
        }

        self.paint_icon_ink_box(painter, pal, advance);
    }

    /// Paint the box around the drawing and shade its side margins inside the advance.
    fn paint_icon_ink_box(&self, painter: &mut Painter<'_>, pal: &Palette, advance: f64) {
        let mut ink = self.session.outline();
        ink.extend(self.session.components.elements().iter().copied());
        if ink.elements().is_empty() {
            return;
        }
        let bounds = ink.bounding_box();
        if !(bounds.width().is_finite() && bounds.height().is_finite()) {
            return;
        }
        let affine = self.glyph_affine();
        let rule = DesignStroke::Hairline.px();
        let accent = pal.guideline(false);
        let box_px = Rect::from_points(
            affine * Point::new(bounds.x0, bounds.y0),
            affine * Point::new(bounds.x1, bounds.y1),
        );

        // Shade the margins between the advance edges and the drawing, at the drawing's height.
        let margin = accent.with_alpha(crate::application::design::Alpha::Underlay.value() * 0.3);
        let edge = |x: f64| (affine * Point::new(x, 0.0)).x;
        for (from, to) in [(0.0, bounds.x0), (bounds.x1, advance)] {
            if to > from {
                painter.fill_rect(
                    Rect::new(edge(from), box_px.y0, edge(to), box_px.y1),
                    margin,
                );
            }
        }
        painter.stroke(box_px, &Stroke::new(rule), accent).draw();

        // The drawing's size and side margins, under the box.
        let label = format!(
            "{:.0} × {:.0}   L {:.0}  R {:.0}",
            bounds.width(),
            bounds.height(),
            bounds.x0,
            advance - bounds.x1,
        );
        text_label::draw(
            painter,
            Point::new(box_px.center().x, box_px.y1 + 14.0),
            &label,
            11.0,
            pal.text,
            Anchor::Middle,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn medium_scale_stands_on_the_baseline_and_reaches_the_cap_height() {
        let template = IconTemplate::new(1000.0, (0.0, 700.0)).unwrap();
        assert_eq!(template.center, Point::new(500.0, 350.0));
        assert_eq!(template.medium, Rect::new(150.0, 0.0, 850.0, 700.0));
    }

    #[test]
    fn small_and_large_scales_share_the_medium_centre() {
        let template = IconTemplate::new(800.0, (0.0, 700.0)).unwrap();
        assert_eq!(template.small.center(), template.center);
        assert_eq!(template.large.center(), template.center);
        assert!((template.small.height() - 700.0 * SMALL_SCALE).abs() < 1e-9);
        assert!((template.large.height() - 700.0 * LARGE_SCALE).abs() < 1e-9);
    }

    #[test]
    fn no_template_for_an_empty_band() {
        assert_eq!(IconTemplate::new(600.0, (0.0, 0.0)), None);
        assert_eq!(IconTemplate::new(600.0, (0.0, f64::NAN)), None);
    }

    #[test]
    fn a_font_without_cap_height_centres_between_descender_and_ascender() {
        // A symbol font with 300 units per em and no cap height.
        assert_eq!(icon_band(0.0, 255.0, -45.0), Some((-45.0, 255.0)));
        let template = IconTemplate::new(300.0, (-45.0, 255.0)).unwrap();
        assert_eq!(template.center, Point::new(150.0, 105.0));
        assert_eq!(template.medium, Rect::new(0.0, -45.0, 300.0, 255.0));
        assert_eq!(icon_band(700.0, 800.0, -200.0), Some((0.0, 700.0)));
        assert_eq!(icon_band(0.0, 0.0, 0.0), None);
    }
}
