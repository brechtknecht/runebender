// Copyright 2026 the Runebender Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Direct corner and handle cleanup for canonical document layers.

use std::collections::{HashMap, HashSet};

use babelfont::{Node, NodeType, Shape};
use kurbo::{Point, Vec2};

use super::{
    DocumentEditError, LayerEditDraft, PointId, PreservedContour, PreservedPoint,
    new_document_point, read_id,
};

const ROUND_GRID: f64 = 2.0;
const DEFAULT_ROUND_OFFSET: f64 = 32.0;
const DEFAULT_ROUND_HANDLE_RATIO: f64 = 0.552_284_749_830_793_6;
/// The share of a side that the fillets at its two ends may take together.
///
/// The rest stays straight, so that the side keeps a direction that later edits can measure.
const MAX_ROUND_SIDE_FRACTION: f64 = 0.9;
/// The share of a side that one fillet may take when the corner at the side's other end is
/// rounded in the same edit: half of [`MAX_ROUND_SIDE_FRACTION`].
const SHARED_ROUND_SIDE_FRACTION: f64 = 0.45;
/// Fillet endpoints on horizontal and vertical lines snap to whole font units.
const RADIUS_GRID: f64 = 1.0;
/// The largest sine of the angle between a fillet handle and its adjoining line.
const FILLET_TANGENT_TOLERANCE: f64 = 0.1;
/// The distance in font units below which a reshaped fillet point counts as unmoved.
const RESHAPE_TOLERANCE: f64 = 1e-6;
/// The largest sine of the angle between the two edges of a stroke leg that concentric pairing
/// accepts, about 11.5 degrees, so that the bends of gently tapering strokes pair too.
const CONCENTRIC_ANGLE_TOLERANCE: f64 = 0.2;
/// The largest difference in font units between the widths of a stroke bend's two legs that
/// still counts as one width, so that the bend's outer fillet stays circular.
const CONCENTRIC_WIDTH_TOLERANCE: f64 = 0.5;
/// The farthest in font units an outer fillet's ends and middle may lie from where concentric
/// rounding would put them for the fillet to count as concentric with its inner fillet.
///
/// Half a unit admits fillets whose ends were rounded to whole units.
const CONCENTRIC_MATCH_TOLERANCE: f64 = 0.5;

/// How a corner becomes a fillet.
#[derive(Clone, Copy)]
enum RoundProfile {
    /// A tangent offset and handle ratio inferred from the layer's existing fillets.
    Inferred { offset: f64, handle_ratio: f64 },
    /// A circular arc of `radius` font units whose ends ease into the lines by `smoothing`.
    ///
    /// Without a radius, each selected fillet keeps its own and sharp corners stay sharp.
    /// A `stretch` other than 1 scales the fillet along the outgoing line by that factor, which
    /// turns the arc into an elliptical arc with the same centre. An `outgoing_smoothing` eases
    /// the fillet into its outgoing line by a different amount than `smoothing` does into its
    /// incoming line.
    Radius {
        radius: Option<f64>,
        smoothing: f64,
        stretch: f64,
        outgoing_smoothing: Option<f64>,
    },
}

/// The shape of a cubic fillet between two lines, as measured from its points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilletShape {
    /// The radius of the circle the fillet passes through at its middle, in font units.
    pub radius: f64,
    /// How far the fillet eases into its lines, from 0 for a circular arc to 1.
    ///
    /// At 1, each end starts twice as far from the corner as a circular arc's would.
    pub smoothing: f64,
    /// How far `smoothing` can stray from the requested value where the fillet's endpoints lie
    /// on whole units, as Snap to Grid and earlier versions leave them.
    pub smoothing_tolerance: f64,
    /// Whether the fillet uses all of the space its sides allow, so that a larger radius or
    /// smoothing could not have taken effect.
    pub limited: bool,
}

impl FilletShape {
    /// The first of `shapes` when they all share its shape.
    ///
    /// Returns `None` for no shapes or when they differ by more than half a unit of radius or by
    /// more than their snapping tolerance in smoothing.
    pub fn shared(shapes: &[Self]) -> Option<Self> {
        let first = *shapes.first()?;
        shapes
            .iter()
            .all(|shape| {
                (shape.radius - first.radius).abs() <= 0.5
                    && (shape.smoothing - first.smoothing).abs()
                        <= shape.smoothing_tolerance + first.smoothing_tolerance + 1e-9
            })
            .then_some(first)
    }
}

/// The outcome of rounding selected corners concentrically.
///
/// See [`LayerEditDraft::round_selected_corners_concentric`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConcentricRounding {
    /// The on-curve points of every changed corner, for the next selection.
    pub selection: Vec<PointId>,
    /// How many pairs of an inner and an outer corner received fillets around one centre.
    pub concentric_pairs: usize,
    /// How many of those pairs have legs of different widths, so that their outer fillet is
    /// elliptical: no circle around the inner fillet's centre touches both outer lines.
    pub mismatched_pairs: usize,
    /// How many bends are too tight for fillets around one centre: the sides of the outer
    /// corner are too short for a fillet as large as the stroke is wide. Such a bend keeps its
    /// inner corner sharp and takes the largest outer fillet that fits. It does not count among
    /// `concentric_pairs`.
    pub tight_pairs: usize,
}

/// A fillet as the Corner Radii labels show it.
///
/// See [`LayerEditDraft::fillet_annotations`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilletAnnotation {
    /// The point where the fillet's curve passes its middle.
    pub middle: Point,
    /// The fillet's measured shape.
    pub shape: FilletShape,
    /// Whether the fillet shares its centre with the fillet at the other side of a stroke
    /// bend, as concentric rounding would leave it.
    pub concentric: bool,
}

/// How every selected corner of a layer becomes a fillet.
struct RoundPlan {
    selected: HashSet<PointId>,
    profile: RoundProfile,
    /// Profiles that replace `profile` for particular corners, keyed by a sharp corner's point
    /// or by a fillet's incoming endpoint.
    corners: HashMap<PointId, RoundProfile>,
}

impl RoundPlan {
    fn profile_for(&self, key: PointId) -> RoundProfile {
        self.corners.get(&key).copied().unwrap_or(self.profile)
    }

    /// Whether the plan turns selected sharp corners into fillets, and not only reshapes the
    /// fillets that exist.
    fn rounds_sharp(&self) -> bool {
        !matches!(self.profile, RoundProfile::Radius { radius: None, .. })
    }
}

/// A selected sharp corner or fillet, described by the lines that meet at it.
#[derive(Clone, Copy)]
struct SelectedCorner {
    /// The sharp corner point, or the incoming endpoint of a fillet.
    key: PointId,
    /// Where the corner's lines meet.
    position: Point,
    /// The unit vector from `position` back along the incoming line.
    incoming: Vec2,
    /// The unit vector from `position` along the outgoing line.
    outgoing: Vec2,
    /// The tangent of half the angle the lines enclose.
    half_tangent: f64,
    /// The farthest a fillet's ends may lie from `position`.
    limit: f64,
    /// The measured radius of an existing fillet, or `None` for a sharp corner.
    radius: Option<f64>,
    /// The measured smoothing of an existing fillet, or 0 for a sharp corner.
    smoothing: f64,
    /// The incoming endpoint, the two handles and the outgoing endpoint of an existing fillet,
    /// or `None` for a sharp corner.
    curve: Option<[Point; 4]>,
    /// Whether the corner already holds a fillet.
    fillet: bool,
}

impl SelectedCorner {
    fn new(
        key: PointId,
        previous: Point,
        position: Point,
        next: Point,
        limit: f64,
        fillet: Option<(Option<FilletShape>, [Point; 4])>,
    ) -> Option<Self> {
        let incoming = previous - position;
        let outgoing = next - position;
        let (incoming_length, outgoing_length) = (incoming.hypot(), outgoing.hypot());
        if incoming_length < 1e-9 || outgoing_length < 1e-9 {
            return None;
        }
        Some(Self {
            key,
            position,
            incoming: incoming / incoming_length,
            outgoing: outgoing / outgoing_length,
            half_tangent: half_angle_tangent(previous, position, next)?,
            limit,
            radius: fillet
                .and_then(|(shape, _)| shape)
                .map(|shape| shape.radius),
            smoothing: fillet
                .and_then(|(shape, _)| shape)
                .map_or(0.0, |shape| shape.smoothing),
            curve: fillet.map(|(_, curve)| curve),
            fillet: fillet.is_some(),
        })
    }

    /// The sign of the turn the contour makes at the corner.
    fn turn(&self) -> f64 {
        (-self.incoming).cross(self.outgoing)
    }
}

/// An inner and an outer corner of one stroke bend.
#[derive(Clone, Copy)]
struct ConcentricPair {
    /// The index of the inner corner among the selected corners.
    inner: usize,
    /// The index of the outer corner among the selected corners.
    outer: usize,
    /// How far from the outer corner the inner corner lies along the outer corner's incoming
    /// and outgoing lines: where the outer fillet around a sharp inner corner touches them.
    base: [f64; 2],
    /// How much farther along each outer line the outer fillet touches for every unit of the
    /// inner fillet's tangent offset. Both are 1 where the legs' edges are parallel.
    gain: [f64; 2],
}

impl ConcentricPair {
    /// How far from the outer corner the outer fillet touches its incoming and outgoing lines
    /// around an inner fillet with this tangent offset: at the points of those lines nearest to
    /// the inner fillet's centre.
    fn outer_offsets(&self, tangent_offset: f64) -> [f64; 2] {
        [0, 1].map(|side| self.base[side] + tangent_offset * self.gain[side])
    }

    /// Whether the outer fillet around an inner fillet with this tangent offset is elliptical,
    /// because the legs differ in width or taper.
    fn mismatched(&self, tangent_offset: f64) -> bool {
        let [incoming, outgoing] = self.outer_offsets(tangent_offset);
        (incoming - outgoing).abs() > CONCENTRIC_WIDTH_TOLERANCE
    }
}

#[derive(Clone)]
struct StoredPoint {
    node: Node,
    preserved: PreservedPoint,
}

impl StoredPoint {
    fn id(&self) -> PointId {
        self.preserved.id
    }

    fn position(&self) -> Point {
        Point::new(self.node.x, self.node.y)
    }

    fn is_on_curve(&self) -> bool {
        self.node.nodetype != NodeType::OffCurve
    }

    fn move_to(&mut self, position: Point) -> bool {
        // Remeasuring a fillet on a slanted line reproduces its points only to rounding error.
        if self.position().distance(position) <= RESHAPE_TOLERANCE {
            return false;
        }
        self.node.x = position.x;
        self.node.y = position.y;
        true
    }
}

impl LayerEditDraft {
    /// Replace selected line-line corners with cubic fillets.
    ///
    /// An empty selection is a no-op. Every supplied point identity is validated before any
    /// contour changes. The original corner identity and metadata move to the incoming fillet
    /// endpoint, while the second endpoint and both handles receive fresh identities. On success,
    /// the returned identities are the two on-curve fillet points for every rounded corner.
    pub fn round_selected_corners(
        &mut self,
        selected: &[PointId],
    ) -> Result<Option<Vec<PointId>>, DocumentEditError> {
        if selected.is_empty() {
            return Ok(None);
        }
        validate_selected_points(self, selected)?;
        let (offset, handle_ratio) = infer_round_profile(self);
        self.round_with_profile(
            selected,
            RoundProfile::Inferred {
                offset,
                handle_ratio,
            },
        )
    }

    /// Give selected corners fillets of `radius` font units that ease into their lines by
    /// `smoothing`.
    ///
    /// Selected line-line corners become fillets as in [`Self::round_selected_corners`].
    /// Selecting any point of an existing cubic fillet between two lines recomputes that fillet
    /// from the corner its lines meet at, keeping every point identity.
    /// Selecting any point of a semicircular cap selects both quarter arcs.
    /// When they no longer touch, the shared endpoint splits to leave a line between the arcs.
    /// A radius of zero restores each sharp corner with its incoming endpoint's identity.
    ///
    /// A smoothing of 0 draws a circular arc. Higher values start the curve further along each
    /// line, up to twice as far at 1, while its middle stays on the circle of `radius`. Where a
    /// side is too short, the smoothing shrinks first and then the radius. Fillet endpoints on
    /// horizontal and vertical lines snap to whole units, and handles keep exact positions so
    /// [`Self::selected_fillet_shape`] can measure the result. On success, the returned
    /// identities are the on-curve points of every changed corner. A negative radius or a
    /// smoothing outside 0 to 1 is rejected and a non-finite value is an error.
    pub fn round_selected_corners_to_radius(
        &mut self,
        selected: &[PointId],
        radius: f64,
        smoothing: f64,
    ) -> Result<Option<Vec<PointId>>, DocumentEditError> {
        if !radius.is_finite() {
            return Err(DocumentEditError::NonFinite);
        }
        if radius < 0.0 {
            return Err(DocumentEditError::Rejected);
        }
        self.round_to_shape(selected, Some(radius), smoothing)
    }

    /// Change how far the selected fillets ease into their lines while each keeps its radius.
    ///
    /// Sharp corners stay sharp. Point identities, error handling and the returned identities
    /// follow [`Self::round_selected_corners_to_radius`].
    pub fn smooth_selected_fillets(
        &mut self,
        selected: &[PointId],
        smoothing: f64,
    ) -> Result<Option<Vec<PointId>>, DocumentEditError> {
        self.round_to_shape(selected, None, smoothing)
    }

    /// Round selected stroke bends so that each inner corner and its outer corner share one
    /// centre.
    ///
    /// Two selected corners, sharp or filleted, pair when the lines of one run parallel to the
    /// lines of the other in the same directions, or within about 11 degrees of that as on a
    /// tapering stroke, the contour turns opposite ways at them as at
    /// the inside and outside of a correctly wound stroke, and the inner corner lies inside the
    /// outer corner's angle. A fillet is paired by the sharp corner its lines meet at. The inner
    /// corner takes `radius` and `smoothing` as in [`Self::round_selected_corners_to_radius`].
    /// The outer corner takes the radius `radius + width`, where `width` is the distance between
    /// the bend's parallel lines, and the smoothing `smoothing * radius / (radius + width)`, so
    /// both fillets leave their lines at the same place across the stroke. Where the sides of
    /// either corner are too short for that, the smoothing and then the inner radius shrink
    /// until both fillets fit, so the stroke keeps its width around the bend. A bend too tight
    /// for any inner fillet keeps its inner corner sharp and turns the outer fillet around it.
    /// Where the outer sides are too short even for that fillet, the bend takes the largest
    /// outer fillet that fits and the report counts it as tight instead of concentric.
    ///
    /// Where the two legs of a bend differ in width by more than half a unit, no circle around
    /// the inner fillet's centre touches both outer lines. The outer fillet then becomes an
    /// elliptical arc around that centre, as CSS `corner-shape` does for concentric boxes with
    /// different gaps, and the report counts the pair as mismatched. Unpaired corners round
    /// independently. Point identities, errors and the
    /// unchanged result `Ok(None)` follow [`Self::round_selected_corners_to_radius`].
    pub fn round_selected_corners_concentric(
        &mut self,
        selected: &[PointId],
        radius: f64,
        smoothing: f64,
    ) -> Result<Option<ConcentricRounding>, DocumentEditError> {
        if !radius.is_finite() {
            return Err(DocumentEditError::NonFinite);
        }
        if radius < 0.0 {
            return Err(DocumentEditError::Rejected);
        }
        self.round_concentric(selected, Some(radius), smoothing)
    }

    /// Change how far the selected fillets ease into their lines while each inner fillet keeps
    /// its radius, as far as both fillets fit their sides, and each outer fillet shares its
    /// inner fillet's centre.
    ///
    /// Pairs form as in [`Self::round_selected_corners_concentric`], but only between two
    /// fillets: sharp corners stay sharp, and a pair with a sharp corner is smoothed as two
    /// unpaired corners.
    pub fn smooth_selected_fillets_concentric(
        &mut self,
        selected: &[PointId],
        smoothing: f64,
    ) -> Result<Option<ConcentricRounding>, DocumentEditError> {
        self.round_concentric(selected, None, smoothing)
    }

    /// The shape of every selected fillet that concentric rounding sets directly, in contour
    /// order.
    ///
    /// That is every fillet of [`Self::selected_fillet_shapes`] except the outer corner of each
    /// pair that [`Self::round_selected_corners_concentric`] would make concentric. An inner
    /// fillet also counts as limited where its outer corner's sides leave it no more room.
    pub fn selected_concentric_fillet_shapes(&self, selected: &[PointId]) -> Vec<FilletShape> {
        let selected: HashSet<_> = selected.iter().copied().collect();
        if selected.is_empty() {
            return Vec::new();
        }
        let corners = self.selected_corners(&selected, true);
        let pairs = concentric_pairs(&corners);
        let outer: HashSet<_> = pairs.iter().map(|pair| corners[pair.outer].key).collect();
        let inner_limits: HashMap<_, _> = pairs
            .iter()
            .map(|pair| {
                let inner = &corners[pair.inner];
                let limit = concentric_limit(pair, inner, &corners[pair.outer]);
                (inner.key, (limit, inner.half_tangent))
            })
            .collect();
        self.measured_fillets(Some(&selected))
            .into_iter()
            .filter(|(key, _, _)| !outer.contains(key))
            .map(|(key, _, mut shape)| {
                if let Some(&(limit, half_tangent)) = inner_limits.get(&key) {
                    let offset = shape.radius / half_tangent * (1.0 + shape.smoothing);
                    shape.limited |= offset >= limit - 0.5 * RADIUS_GRID - 1e-6;
                }
                shape
            })
            .collect()
    }

    /// Measure the shape the selected fillets share.
    ///
    /// A fillet counts when any of its points is selected, as in
    /// [`Self::round_selected_corners_to_radius`]. Returns `None` when the selection holds no
    /// fillet or when its fillets differ as [`FilletShape::shared`] describes.
    pub fn selected_fillet_shape(&self, selected: &[PointId]) -> Option<FilletShape> {
        FilletShape::shared(&self.selected_fillet_shapes(selected))
    }

    /// The shape of every fillet that contains a selected point, in contour order.
    pub fn selected_fillet_shapes(&self, selected: &[PointId]) -> Vec<FilletShape> {
        let selected: HashSet<_> = selected.iter().copied().collect();
        if selected.is_empty() {
            return Vec::new();
        }
        self.fillet_shapes(Some(&selected))
    }

    /// The median radius of every fillet in the layer, or the default fillet size without one.
    pub fn inferred_fillet_radius(&self) -> f64 {
        median_or_default(
            self.fillet_shapes(None)
                .into_iter()
                .map(|shape| shape.radius)
                .collect(),
            DEFAULT_ROUND_OFFSET,
        )
    }

    /// Every fillet in the layer with the point where its curve passes its middle and whether
    /// it is concentric with the fillet at the other side of its stroke bend, for labels.
    ///
    /// Two fillets count as concentric when they would pair as in
    /// [`Self::round_selected_corners_concentric`] and the outer one lies within half a unit of
    /// the fillet that shares the inner one's centre.
    pub fn fillet_annotations(&self) -> Vec<FilletAnnotation> {
        let fillets = self.measured_fillets(None);
        let keys: HashSet<_> = fillets.iter().map(|(key, _, _)| *key).collect();
        let corners: Vec<_> = self
            .selected_corners(&keys, false)
            .into_iter()
            .filter(|corner| corner.fillet)
            .collect();
        let mut concentric = HashSet::new();
        for (outer_index, outer) in corners.iter().enumerate() {
            for (inner_index, inner) in corners.iter().enumerate() {
                if outer_index == inner_index {
                    continue;
                }
                let Some((base, gain)) = concentric_reach(outer, inner) else {
                    continue;
                };
                let pair = ConcentricPair {
                    inner: inner_index,
                    outer: outer_index,
                    base,
                    gain,
                };
                if is_concentric(&pair, inner, outer) {
                    concentric.extend([outer.key, inner.key]);
                }
            }
        }
        fillets
            .into_iter()
            .map(|(key, middle, shape)| FilletAnnotation {
                middle,
                shape,
                concentric: concentric.contains(&key),
            })
            .collect()
    }

    fn fillet_shapes(&self, selected: Option<&HashSet<PointId>>) -> Vec<FilletShape> {
        self.measured_fillets(selected)
            .into_iter()
            .map(|(_, _, shape)| shape)
            .collect()
    }

    /// Every fillet that contains a selected point, or every fillet without a selection, with
    /// its incoming endpoint and the point where its curve passes its middle.
    fn measured_fillets(
        &self,
        selected: Option<&HashSet<PointId>>,
    ) -> Vec<(PointId, Point, FilletShape)> {
        let mut shapes = Vec::new();
        for path in self.layer.paths() {
            let contour_id = read_id(&path.format_specific).expect("canonical contour identity");
            let preserved = self
                .preserved
                .contours
                .iter()
                .find(|contour| contour.id.0 == contour_id)
                .expect("canonical contour preservation");
            if preserved.hyper {
                continue;
            }
            let points = stored_points(path, preserved);
            let no_selection = HashSet::new();
            let limits = FilletLimits::new(
                &points,
                path.closed,
                selected.unwrap_or(&no_selection),
                true,
            );
            for fillet in &limits.fillets {
                if selected.is_some() && !fillet.selected {
                    continue;
                }
                if let Some(shape) = fillet.measure(&points, &limits) {
                    let key = points[fillet.indices[0]].id();
                    shapes.push((key, fillet_middle(fillet.curve(&points)), shape));
                }
            }
        }
        shapes
    }

    /// Every selected sharp line-line corner and every fillet that contains a selected point,
    /// across all ordinary contours.
    ///
    /// `rounds_sharp` says whether the edit the corners are collected for rounds selected sharp
    /// corners, which then share their sides with their neighbours.
    fn selected_corners(
        &self,
        selected: &HashSet<PointId>,
        rounds_sharp: bool,
    ) -> Vec<SelectedCorner> {
        let mut corners = Vec::new();
        for path in self.layer.paths() {
            let contour_id = read_id(&path.format_specific).expect("canonical contour identity");
            let preserved = self
                .preserved
                .contours
                .iter()
                .find(|contour| contour.id.0 == contour_id)
                .expect("canonical contour preservation");
            if preserved.hyper {
                continue;
            }
            let points = stored_points(path, preserved);
            let limits = FilletLimits::new(&points, path.closed, selected, rounds_sharp);
            for fillet in &limits.fillets {
                if !fillet.selected {
                    continue;
                }
                corners.extend(SelectedCorner::new(
                    points[fillet.indices[0]].id(),
                    limits.corners[fillet.previous],
                    fillet.corner,
                    limits.corners[fillet.next],
                    fillet.limit(&limits),
                    Some((fillet.measure(&points, &limits), fillet.curve(&points))),
                ));
            }
            for (index, point) in points.iter().enumerate() {
                if !selected.contains(&point.id()) || !point.is_on_curve() {
                    continue;
                }
                let Some((previous, next)) = corner_neighbors(index, points.len(), path.closed)
                else {
                    continue;
                };
                if points[previous].is_on_curve() && points[next].is_on_curve() {
                    corners.extend(SelectedCorner::new(
                        point.id(),
                        limits.corners[previous],
                        point.position(),
                        limits.corners[next],
                        limits.limit(point.position(), previous, next),
                        None,
                    ));
                }
            }
        }
        corners
    }

    fn round_concentric(
        &mut self,
        selected: &[PointId],
        radius: Option<f64>,
        smoothing: f64,
    ) -> Result<Option<ConcentricRounding>, DocumentEditError> {
        validate_smoothing(smoothing)?;
        if selected.is_empty() {
            return Ok(None);
        }
        validate_selected_points(self, selected)?;
        let mut plan = RoundPlan {
            selected: selected.iter().copied().collect(),
            profile: RoundProfile::Radius {
                radius,
                smoothing,
                stretch: 1.0,
                outgoing_smoothing: None,
            },
            corners: HashMap::new(),
        };
        let corners = self.selected_corners(&plan.selected, plan.rounds_sharp());
        let mut concentric_count = 0;
        let mut mismatched_count = 0;
        let mut tight_count = 0;
        for pair in concentric_pairs(&corners) {
            let (inner, outer) = (corners[pair.inner], corners[pair.outer]);
            let inner_radius = match (radius, inner.radius) {
                (Some(radius), _) => radius,
                // Smoothing alone changes only fillets, so the pair needs two.
                (None, Some(radius)) if outer.fillet => radius,
                (None, _) => continue,
            };
            let (mut tangent_offset, mut inner_smoothing) =
                concentric_fit(&pair, &inner, &outer, inner_radius, smoothing);
            // Even around a sharp inner corner, the outer fillet is cut short here.
            let tight = concentric_room(&pair, &outer) < -1e-9;
            if tight || tangent_offset * (1.0 + inner_smoothing) < RADIUS_GRID {
                if radius.is_none() {
                    // Smoothing alone never removes a fillet, so these two ease independently.
                    continue;
                }
                // The bend has no room for an inner fillet, so the inner corner stays sharp and
                // the outer fillet turns around it.
                (tangent_offset, inner_smoothing) = (0.0, 0.0);
            }
            plan.corners.insert(
                inner.key,
                RoundProfile::Radius {
                    radius: Some(tangent_offset * inner.half_tangent),
                    smoothing: inner_smoothing,
                    stretch: 1.0,
                    outgoing_smoothing: None,
                },
            );
            plan.corners.insert(
                outer.key,
                concentric_outer_profile(&pair, &outer, tangent_offset, inner_smoothing),
            );
            if tight {
                tight_count += 1;
                continue;
            }
            concentric_count += 1;
            if pair.mismatched(tangent_offset) {
                mismatched_count += 1;
            }
        }
        Ok(self
            .round_with_plan(&plan)?
            .map(|selection| ConcentricRounding {
                selection,
                concentric_pairs: concentric_count,
                mismatched_pairs: mismatched_count,
                tight_pairs: tight_count,
            }))
    }

    fn round_to_shape(
        &mut self,
        selected: &[PointId],
        radius: Option<f64>,
        smoothing: f64,
    ) -> Result<Option<Vec<PointId>>, DocumentEditError> {
        validate_smoothing(smoothing)?;
        if selected.is_empty() {
            return Ok(None);
        }
        validate_selected_points(self, selected)?;
        self.round_with_profile(
            selected,
            RoundProfile::Radius {
                radius,
                smoothing,
                stretch: 1.0,
                outgoing_smoothing: None,
            },
        )
    }

    fn round_with_profile(
        &mut self,
        selected: &[PointId],
        profile: RoundProfile,
    ) -> Result<Option<Vec<PointId>>, DocumentEditError> {
        self.round_with_plan(&RoundPlan {
            selected: selected.iter().copied().collect(),
            profile,
            corners: HashMap::new(),
        })
    }

    fn round_with_plan(
        &mut self,
        plan: &RoundPlan,
    ) -> Result<Option<Vec<PointId>>, DocumentEditError> {
        let mut staged = self.clone();
        let mut next_selection = Vec::new();
        let mut changed = false;

        for shape in &mut staged.layer.shapes {
            let Shape::Path(path) = shape else {
                continue;
            };
            let contour_id = read_id(&path.format_specific).expect("canonical contour identity");
            let preserved_index = staged
                .preserved
                .contours
                .iter()
                .position(|contour| contour.id.0 == contour_id)
                .expect("canonical contour preservation");
            if staged.preserved.contours[preserved_index].hyper {
                continue;
            }
            let preserved = &mut staged.preserved.contours[preserved_index];
            let Some(replacement) = round_contour(path, preserved, plan)? else {
                continue;
            };
            path.nodes = replacement
                .points
                .iter()
                .map(|point| point.node.clone())
                .collect();
            preserved.points = replacement
                .points
                .into_iter()
                .map(|point| point.preserved)
                .collect();
            next_selection.extend(replacement.selection);
            changed = true;
        }
        if !changed {
            return Ok(None);
        }
        *self = staged;
        Ok(Some(next_selection))
    }

    /// Harmonize the handles around selected smooth on-curve points.
    ///
    /// An empty selection considers every eligible smooth join on closed ordinary contours.
    /// Open, hyperbezier and non-cubic joins remain untouched. Surviving point identities and all
    /// source metadata stay attached to the moved handles.
    pub fn harmonize_handles(&mut self, selected: &[PointId]) -> Result<bool, DocumentEditError> {
        validate_selected_points(self, selected)?;
        let selected: HashSet<_> = selected.iter().copied().collect();
        let all = selected.is_empty();
        let mut staged = self.clone();
        let mut changed = false;

        for shape_index in 0..staged.layer.shapes.len() {
            let Shape::Path(path) = &staged.layer.shapes[shape_index] else {
                continue;
            };
            let contour_id = read_id(&path.format_specific).expect("canonical contour identity");
            let hyper = staged
                .preserved
                .contours
                .iter()
                .find(|contour| contour.id.0 == contour_id)
                .expect("canonical contour preservation")
                .hyper;
            if hyper || !path.closed || path.nodes.len() < 6 {
                continue;
            }
            let Shape::Path(path) = &mut staged.layer.shapes[shape_index] else {
                unreachable!("shape kind was checked above");
            };
            let original = path.nodes.clone();
            let length = original.len();
            let mut updates = Vec::new();
            for index in 0..length {
                let node = &original[index];
                let id = PointId(read_id(&node.format_specific).expect("canonical point identity"));
                if node.nodetype != NodeType::Curve
                    || !node.smooth
                    || (!all && !selected.contains(&id))
                {
                    continue;
                }
                let [
                    previous_endpoint,
                    first_incoming,
                    adjacent_incoming,
                    adjacent_outgoing,
                    second_outgoing,
                    next_endpoint,
                ] = [
                    (index + length - 3) % length,
                    (index + length - 2) % length,
                    (index + length - 1) % length,
                    (index + 1) % length,
                    (index + 2) % length,
                    (index + 3) % length,
                ];
                if original[previous_endpoint].nodetype == NodeType::OffCurve
                    || [
                        first_incoming,
                        adjacent_incoming,
                        adjacent_outgoing,
                        second_outgoing,
                    ]
                    .into_iter()
                    .any(|candidate| original[candidate].nodetype != NodeType::OffCurve)
                    || original[next_endpoint].nodetype != NodeType::Curve
                {
                    continue;
                }
                let Some((incoming, outgoing)) = crate::analysis::curve::harmonize(
                    node_position(&original[first_incoming]),
                    node_position(&original[adjacent_incoming]),
                    node_position(node),
                    node_position(&original[adjacent_outgoing]),
                    node_position(&original[second_outgoing]),
                ) else {
                    continue;
                };
                let incoming = incoming.round();
                let outgoing = outgoing.round();
                ensure_points_finite(&[incoming, outgoing])?;
                updates.push((adjacent_incoming, incoming));
                updates.push((adjacent_outgoing, outgoing));
            }
            for (index, position) in updates {
                let node = &mut path.nodes[index];
                if node.x != position.x || node.y != position.y {
                    node.x = position.x;
                    node.y = position.y;
                    changed = true;
                }
            }
        }
        if changed {
            *self = staged;
        }
        Ok(changed)
    }

    /// Preserve the edited handle and solve the opposite handle length at its smooth join.
    /// A node edit keeps the outgoing handle. Only an ordinary cubic pair is eligible.
    pub fn maintain_g2_at(&mut self, edited: PointId) -> Result<bool, DocumentEditError> {
        use super::LayerPointType::{Curve, OffCurve};
        let update = self
            .view()
            .contours()
            .filter(|c| !c.is_hyper())
            .find_map(|c| {
                let points: Vec<_> = c.points().collect();
                let count = points.len();
                let hit = points.iter().position(|p| p.id() == edited)?;
                for (i, node) in points.iter().enumerate() {
                    if !node.is_smooth()
                        || node.point_type() != Curve
                        || count < 6
                        || (!c.is_closed() && (i < 3 || i + 3 >= count))
                    {
                        continue;
                    }
                    let prev = (i + count - 1) % count;
                    let next = (i + 1) % count;
                    if hit != i && hit != prev && hit != next {
                        continue;
                    }
                    let p = |offset: usize| points[(i + offset) % count];
                    let left = p(count - 2);
                    let right = p(2);
                    if p(count - 3).point_type() == OffCurve
                        || p(3).point_type() != Curve
                        || [left, points[prev], points[next], right]
                            .iter()
                            .any(|p| p.point_type() != OffCurve)
                    {
                        continue;
                    }
                    let (fixed, moving, far_fixed, far_moving) = if hit == prev {
                        (points[prev], points[next], left, right)
                    } else {
                        (points[next], points[prev], right, left)
                    };
                    let origin = node.position();
                    let offset = fixed.position() - origin;
                    let length = offset.hypot();
                    if length < 1e-8 {
                        return None;
                    }
                    let direction = offset / length;
                    // Endpoint curvature is proportional to the signed perpendicular distance
                    // of the far control divided by the square of the near handle length.
                    let a = direction.cross(far_fixed.position() - origin);
                    let b = direction.cross(far_moving.position() - origin);
                    let opposite = if a.abs() < 1e-8 && b.abs() < 1e-8 {
                        moving.position().distance(origin)
                    } else if a * b > 0.0 {
                        length * (b / a).sqrt()
                    } else {
                        return None;
                    };
                    let target = origin - direction * opposite;
                    if target.is_finite() {
                        return Some((moving.id(), target));
                    }
                }
                None
            });
        match update {
            Some((id, target)) => self.set_point_position(id, target),
            None => Ok(false),
        }
    }

    /// Balance the handles of selected cubic segments.
    ///
    /// Selecting any point belonging to an explicit cubic segment puts that segment in scope.
    /// An empty selection considers every eligible segment on closed ordinary contours. Open,
    /// hyperbezier and non-cubic segments remain untouched, and surviving point identities and
    /// metadata stay attached to the moved handles.
    pub fn balance_handles(&mut self, selected: &[PointId]) -> Result<bool, DocumentEditError> {
        validate_selected_points(self, selected)?;
        let selected: HashSet<_> = selected.iter().copied().collect();
        let all = selected.is_empty();
        let mut staged = self.clone();
        let mut changed = false;

        for shape_index in 0..staged.layer.shapes.len() {
            let Shape::Path(path) = &staged.layer.shapes[shape_index] else {
                continue;
            };
            let contour_id = read_id(&path.format_specific).expect("canonical contour identity");
            let hyper = staged
                .preserved
                .contours
                .iter()
                .find(|contour| contour.id.0 == contour_id)
                .expect("canonical contour preservation")
                .hyper;
            if hyper || !path.closed || path.nodes.len() < 4 {
                continue;
            }
            let Shape::Path(path) = &mut staged.layer.shapes[shape_index] else {
                unreachable!("shape kind was checked above");
            };
            let original = path.nodes.clone();
            let length = original.len();
            let mut updates = Vec::new();
            for start in 0..length {
                let first = (start + 1) % length;
                let second = (start + 2) % length;
                let end = (start + 3) % length;
                if original[start].nodetype == NodeType::OffCurve
                    || original[first].nodetype != NodeType::OffCurve
                    || original[second].nodetype != NodeType::OffCurve
                    || original[end].nodetype != NodeType::Curve
                {
                    continue;
                }
                let segment_ids = [start, first, second, end].map(|index| {
                    PointId(
                        read_id(&original[index].format_specific)
                            .expect("canonical point identity"),
                    )
                });
                if !all && !segment_ids.iter().any(|id| selected.contains(id)) {
                    continue;
                }
                let Some((first_position, second_position)) = crate::analysis::curve::balance(
                    node_position(&original[start]),
                    node_position(&original[first]),
                    node_position(&original[second]),
                    node_position(&original[end]),
                ) else {
                    continue;
                };
                let first_position = first_position.round();
                let second_position = second_position.round();
                ensure_points_finite(&[first_position, second_position])?;
                updates.push((first, first_position));
                updates.push((second, second_position));
            }
            for (index, position) in updates {
                let node = &mut path.nodes[index];
                if node.x != position.x || node.y != position.y {
                    node.x = position.x;
                    node.y = position.y;
                    changed = true;
                }
            }
        }
        if changed {
            *self = staged;
        }
        Ok(changed)
    }

    /// Optimize cubic handles on selected closed contours.
    ///
    /// Selecting any point puts its whole contour in scope, while an empty selection considers
    /// every eligible contour. The shared optimizer may inspect the full contour, but only handles
    /// belonging to explicit cubic segments are written back. This keeps quadratic controls exact
    /// on mixed contours. Open and hyperbezier contours remain untouched.
    pub fn optimize_handles(
        &mut self,
        selected: &[PointId],
        tolerance: f64,
    ) -> Result<bool, DocumentEditError> {
        if !tolerance.is_finite() {
            return Err(DocumentEditError::NonFinite);
        }
        if tolerance < 0.0 {
            return Err(DocumentEditError::Rejected);
        }
        validate_selected_points(self, selected)?;
        let selected: HashSet<_> = selected.iter().copied().collect();
        let all = selected.is_empty();
        let mut staged = self.clone();
        let mut changed = false;

        for shape_index in 0..staged.layer.shapes.len() {
            let Shape::Path(path) = &staged.layer.shapes[shape_index] else {
                continue;
            };
            let contour_id = read_id(&path.format_specific).expect("canonical contour identity");
            let hyper = staged
                .preserved
                .contours
                .iter()
                .find(|contour| contour.id.0 == contour_id)
                .expect("canonical contour preservation")
                .hyper;
            if hyper || !path.closed || path.nodes.len() < 4 {
                continue;
            }
            if !all
                && !path.nodes.iter().any(|node| {
                    selected.contains(&PointId(
                        read_id(&node.format_specific).expect("canonical point identity"),
                    ))
                })
            {
                continue;
            }
            let cubic_handles = explicit_cubic_handles(&path.nodes);
            if !cubic_handles.iter().any(|eligible| *eligible) {
                continue;
            }
            let input: Vec<_> = path
                .nodes
                .iter()
                .map(|node| crate::analysis::curve::OptPoint {
                    p: node_position(node),
                    on: node.nodetype != NodeType::OffCurve,
                    smooth: node.smooth,
                })
                .collect();
            ensure_points_finite(&input.iter().map(|point| point.p).collect::<Vec<_>>())?;
            let output = crate::analysis::curve::optimize_contour(&input, tolerance);
            if output.len() != path.nodes.len() {
                return Err(DocumentEditError::Rejected);
            }
            ensure_points_finite(&output)?;
            let Shape::Path(path) = &mut staged.layer.shapes[shape_index] else {
                unreachable!("shape kind was checked above");
            };
            for (index, position) in output.into_iter().enumerate() {
                let node = &mut path.nodes[index];
                if cubic_handles[index] && node_position(node).distance(position) > 1e-6 {
                    node.x = position.x;
                    node.y = position.y;
                    changed = true;
                }
            }
        }
        if changed {
            *self = staged;
        }
        Ok(changed)
    }
}

struct RoundedContour {
    points: Vec<StoredPoint>,
    selection: Vec<PointId>,
}

fn round_contour(
    path: &babelfont::Path,
    preserved: &PreservedContour,
    plan: &RoundPlan,
) -> Result<Option<RoundedContour>, DocumentEditError> {
    let reshaped = reshape_fillets(&stored_points(path, preserved), path.closed, plan)?;
    let mut changed = reshaped.changed;
    let mut selection = reshaped.selection;
    let points = reshaped.points;
    let length = points.len();
    if length < 3 {
        return Ok(changed.then_some(RoundedContour { points, selection }));
    }
    let limits = FilletLimits::new(&points, path.closed, &plan.selected, plan.rounds_sharp());
    let mut replacement = Vec::with_capacity(length + plan.selected.len() * 3);
    for (index, point) in points.iter().enumerate() {
        // A selected point where two lines meet.
        let corner = plan
            .selected
            .contains(&point.id())
            .then(|| corner_neighbors(index, length, path.closed))
            .flatten()
            .filter(|&(previous, next)| {
                point.is_on_curve() && points[previous].is_on_curve() && points[next].is_on_curve()
            });
        let rounded = corner.and_then(|(previous, next)| {
            rounded_corner(
                limits.corners[previous],
                point.position(),
                limits.corners[next],
                limits.limit(point.position(), previous, next),
                plan.profile_for(point.id()),
            )
        });
        let Some([first_on, first_handle, second_handle, second_on]) = rounded else {
            // A corner that stays sharp stays selected, so that the next radius reaches it too.
            if corner.is_some() && !selection.contains(&point.id()) {
                selection.push(point.id());
            }
            replacement.push(point.clone());
            continue;
        };
        ensure_points_finite(&[first_on, first_handle, second_handle, second_on])?;
        let mut lead = point.clone();
        lead.node.x = first_on.x;
        lead.node.y = first_on.y;
        lead.node.smooth = true;
        selection.push(lead.id());
        replacement.push(lead);
        replacement.push(fresh_point(first_handle, NodeType::OffCurve, false));
        replacement.push(fresh_point(second_handle, NodeType::OffCurve, false));
        let tail = fresh_point(second_on, NodeType::Curve, true);
        selection.push(tail.id());
        replacement.push(tail);
        changed = true;
    }
    Ok(changed.then_some(RoundedContour {
        points: replacement,
        selection,
    }))
}

/// A contour after its selected fillets were reshaped.
struct ReshapedFillets {
    points: Vec<StoredPoint>,
    selection: Vec<PointId>,
    changed: bool,
}

/// Recompute every selected fillet of a contour at the radius and smoothing its plan profile
/// gives, or at its own measured radius when the profile has none.
///
/// With an explicit radius, a fillet whose new tangent offset is under one unit collapses into
/// its sharp corner. Fillets whose profile is inferred stay unchanged.
fn reshape_fillets(
    points: &[StoredPoint],
    closed: bool,
    plan: &RoundPlan,
) -> Result<ReshapedFillets, DocumentEditError> {
    let mut replacement = points.to_vec();
    let mut inserted = HashMap::new();
    let mut removed = HashSet::new();
    let mut selection = Vec::new();
    let mut changed = false;
    let limits = FilletLimits::new(points, closed, &plan.selected, plan.rounds_sharp());
    for fillet in &limits.fillets {
        if !fillet.selected {
            continue;
        }
        let [begin, first, second, end] = fillet.indices;
        let RoundProfile::Radius {
            radius,
            smoothing,
            stretch,
            outgoing_smoothing,
        } = plan.profile_for(points[begin].id())
        else {
            continue;
        };
        let Some(fillet_radius) =
            radius.or_else(|| fillet.measure(points, &limits).map(|shape| shape.radius))
        else {
            continue;
        };
        let curve = if let Some(cap) = &fillet.cap
            && fillet_radius >= cap.radius
            && !plan.corners.contains_key(&points[begin].id())
        {
            // Keep the imported handles when the arc already fills the cap.
            Some(fillet.curve(points))
        } else {
            let mut limit = fillet.limit(&limits);
            if let Some(cap) = &fillet.cap {
                // After a split, smoothing must leave a measurable line between the arcs.
                limit = limit.min((cap.radius * MAX_ROUND_SIDE_FRACTION).max(fillet_radius));
            }
            rounded_corner(
                limits.corners[fillet.previous],
                fillet.corner,
                limits.corners[fillet.next],
                limit,
                RoundProfile::Radius {
                    radius: Some(fillet_radius),
                    smoothing,
                    stretch,
                    outgoing_smoothing,
                },
            )
        };
        if curve.is_none() && radius.is_none_or(|radius| radius >= RADIUS_GRID) {
            continue;
        }
        let start = curve.map_or_else(|| snap(fillet.corner, RADIUS_GRID), |curve| curve[0]);
        ensure_points_finite(&[start])?;
        let mut lead = &mut replacement[begin];
        // The first arc has already written its end at the second arc's start.
        // Reuse it after sharpening, or split it only when the arcs now end apart.
        if fillet.cap.is_some() && lead.node.nodetype == NodeType::Curve {
            if removed.remove(&begin) {
                lead.node.nodetype = NodeType::Line;
            } else if lead.position().distance(start) > RESHAPE_TOLERANCE {
                lead = inserted
                    .entry(begin)
                    .or_insert_with(|| fresh_point(start, NodeType::Line, curve.is_some()));
                changed = true;
            }
        }
        changed |= lead.move_to(start);
        if curve.is_none() {
            lead.node.smooth = false;
        }
        if selection.last() != Some(&lead.id()) {
            selection.push(lead.id());
        }
        if let Some([_, first_handle, second_handle, finish]) = curve {
            ensure_points_finite(&[first_handle, second_handle, finish])?;
            for (index, position) in [
                (first, first_handle),
                (second, second_handle),
                (end, finish),
            ] {
                changed |= replacement[index].move_to(position);
            }
            selection.push(points[end].id());
        } else {
            removed.extend([first, second, end]);
            changed = true;
        }
    }
    let points = replacement
        .into_iter()
        .enumerate()
        .filter(|(index, _)| !removed.contains(index))
        .flat_map(|(index, point)| std::iter::once(point).chain(inserted.remove(&index)))
        .collect();
    Ok(ReshapedFillets {
        points,
        selection,
        changed,
    })
}

/// How far the fillets of one contour may reach along their sides in one edit.
///
/// A side keeps a tenth of its length straight. A fillet may take the rest of a side whose other
/// end stays as it is in the edit: a sharp corner, a curve, or a fillet outside the selection,
/// whose own length on the side is taken off first. Two corners that the edit rounds or reshapes
/// together share a side half each, so the result does not depend on their order.
struct FilletLimits {
    /// A fillet's endpoints stand for its sharp corner when measuring a neighbouring side.
    corners: Vec<Point>,
    /// What stands at each point when it ends a side.
    ends: Vec<SideEnd>,
    /// The same arcs and selection are used for measurement, pairing and editing.
    fillets: Vec<Fillet>,
}

struct Fillet {
    indices: [usize; 4],
    previous: usize,
    next: usize,
    corner: Point,
    selected: bool,
    /// The two halves share a radius but each has its own adjoining line.
    cap: Option<CapHalf>,
}

struct CapHalf {
    radius: f64,
    line_end: usize,
}

impl Fillet {
    fn curve(&self, points: &[StoredPoint]) -> [Point; 4] {
        self.indices.map(|index| points[index].position())
    }

    fn limit(&self, limits: &FilletLimits) -> f64 {
        if let Some(cap) = &self.cap {
            // There is no straight portion to reserve on the shared tangent.
            return cap.radius.min(limits.reach(self.corner, cap.line_end));
        }
        // A small reduction of a semicircle can leave less than the usual tenth straight.
        // Keep that space available on the next edit without letting either arc grow into it.
        let reach = |endpoint: usize, other: usize| {
            let mut reach = limits.reach(self.corner, other);
            if let (SideEnd::Rounded(here), SideEnd::Rounded(there)) =
                (limits.ends[endpoint], limits.ends[other])
            {
                reach = reach.max(here.min(there));
            }
            reach
        };
        reach(self.indices[0], self.previous).min(reach(self.indices[3], self.next))
    }

    fn measure(&self, points: &[StoredPoint], limits: &FilletLimits) -> Option<FilletShape> {
        if let Some(cap) = &self.cap {
            return Some(FilletShape {
                radius: cap.radius,
                smoothing: 0.0,
                smoothing_tolerance: 0.5 * RADIUS_GRID / cap.radius,
                limited: true,
            });
        }
        let half_tangent = half_angle_tangent(
            points[self.previous].position(),
            self.corner,
            points[self.next].position(),
        )?;
        let bulge = 1.0 / half_tangent.atan().sin() - 1.0;
        if bulge < 1e-9 {
            return None;
        }
        let curve = self.curve(points);
        let radius = self.corner.distance(fillet_middle(curve)) / bulge;
        let tangent_offset = radius / half_tangent;
        if !tangent_offset.is_finite() || tangent_offset <= 0.0 {
            return None;
        }
        let offset = (self.corner.distance(curve[0]) + self.corner.distance(curve[3])) * 0.5;
        Some(FilletShape {
            radius,
            smoothing: (offset / tangent_offset - 1.0).clamp(0.0, 1.0),
            smoothing_tolerance: 0.5 * RADIUS_GRID / tangent_offset,
            // Snapping can leave an endpoint up to half a unit short of the limit.
            limited: offset >= self.limit(limits) - 0.5 * RADIUS_GRID - 1e-6,
        })
    }
}

/// What a fillet meets at the other end of one of its sides.
#[derive(Clone, Copy)]
enum SideEnd {
    /// A point that the edit leaves alone.
    Fixed,
    /// A corner or fillet that the edit rounds too, with its current tangent offset.
    Rounded(f64),
    /// A fillet outside the edit that already takes this much of the side.
    Fillet(f64),
}

impl FilletLimits {
    fn new(
        points: &[StoredPoint],
        closed: bool,
        selected: &HashSet<PointId>,
        rounds_sharp: bool,
    ) -> Self {
        let mut corners: Vec<_> = points.iter().map(StoredPoint::position).collect();
        let mut fillets = Vec::new();
        for window in fillet_windows(points.len(), closed) {
            let [previous, begin, first, second, end, next] = window;
            if let Some(corner) = fillet_corner(points, window) {
                let indices = [begin, first, second, end];
                fillets.push(Fillet {
                    indices,
                    previous,
                    next,
                    corner,
                    selected: indices
                        .iter()
                        .any(|&index| selected.contains(&points[index].id())),
                    cap: None,
                });
            } else if let Some(cap) = round_cap(points, closed, begin, selected) {
                fillets.extend(cap);
            }
        }
        let mut ends: Vec<_> = points
            .iter()
            .map(|point| {
                if rounds_sharp && point.is_on_curve() && selected.contains(&point.id()) {
                    SideEnd::Rounded(0.0)
                } else {
                    SideEnd::Fixed
                }
            })
            .collect();
        for fillet in &fillets {
            let [begin, _, _, end] = fillet.indices;
            for index in [begin, end] {
                corners[index] = fillet.corner;
                let offset = fillet.corner.distance(points[index].position());
                ends[index] = if fillet.selected {
                    SideEnd::Rounded(offset)
                } else {
                    SideEnd::Fillet(offset)
                };
            }
        }
        Self {
            corners,
            ends,
            fillets,
        }
    }

    /// The farthest the ends of a fillet at `corner` may lie from it, between the points at
    /// `previous` and `next`.
    fn limit(&self, corner: Point, previous: usize, next: usize) -> f64 {
        self.reach(corner, previous).min(self.reach(corner, next))
    }

    fn reach(&self, corner: Point, index: usize) -> f64 {
        let side = self.corners[index].distance(corner);
        match self.ends[index] {
            SideEnd::Fixed => side * MAX_ROUND_SIDE_FRACTION,
            SideEnd::Rounded(_) => side * SHARED_ROUND_SIDE_FRACTION,
            SideEnd::Fillet(taken) => (side * MAX_ROUND_SIDE_FRACTION - taken).max(0.0),
        }
    }
}

/// Recover the two corners of a semicircle from the tangent at its shared extremum.
///
/// Check the entire pair against quarter circles so a smooth join in an ordinary outline
/// cannot by itself make both curves editable as corners.
fn round_cap(
    points: &[StoredPoint],
    closed: bool,
    begin: usize,
    selected: &HashSet<PointId>,
) -> Option<[Fillet; 2]> {
    let length = points.len();
    if length < 9
        || (!closed && begin + 7 >= length)
        || points[begin].node.nodetype != NodeType::Line
    {
        return None;
    }
    let indices = std::array::from_fn::<_, 7, _>(|offset| (begin + offset) % length);
    let [_, first, second, middle, third, fourth, end] = indices;
    let previous = (begin + length - 1) % length;
    let next = (end + 1) % length;
    if !points[previous].is_on_curve()
        || points[next].node.nodetype != NodeType::Line
        || points[middle].node.nodetype != NodeType::Curve
        || points[end].node.nodetype != NodeType::Curve
        || [first, second, third, fourth]
            .iter()
            .any(|&index| points[index].is_on_curve())
    {
        return None;
    }
    let [
        start,
        start_handle,
        incoming,
        tip,
        outgoing,
        end_handle,
        finish,
    ] = indices.map(|index| points[index].position());
    let tangent = outgoing - incoming;
    let before = points[previous].position();
    let after = points[next].position();
    let first_corner = line_intersection(before, start, tip, tip + tangent)?;
    let second_corner = line_intersection(finish, after, tip, tip + tangent)?;
    let radius = first_corner.distance(second_corner) * 0.5;
    if radius < RADIUS_GRID || !radius.is_finite() {
        return None;
    }
    let axis = (second_corner - first_corner) / (2.0 * radius);
    let mut outward = Vec2::new(axis.y, -axis.x);
    if outward.dot(start - before) < 0.0 {
        outward = -outward;
    }
    let handle = DEFAULT_ROUND_HANDLE_RATIO * radius;
    // Allow whole-unit rounding or a scaled copy of it, but not a visibly elliptical cap.
    let tolerance = RADIUS_GRID.clamp(radius * 0.01, radius * 0.05);
    if (finish - after).dot(outward) <= 0.0
        || start.distance(first_corner - outward * radius) > tolerance
        || finish.distance(second_corner - outward * radius) > tolerance
        || tip.distance(first_corner.midpoint(second_corner)) > tolerance
        || start_handle.distance(start + outward * handle) > tolerance
        || incoming.distance(tip - axis * handle) > tolerance
        || outgoing.distance(tip + axis * handle) > tolerance
        || end_handle.distance(finish + outward * handle) > tolerance
    {
        return None;
    }
    let selected = indices
        .iter()
        .any(|&index| selected.contains(&points[index].id()));
    Some([
        Fillet {
            indices: [begin, first, second, middle],
            previous,
            next: end,
            corner: first_corner,
            selected,
            cap: Some(CapHalf {
                radius,
                line_end: previous,
            }),
        },
        Fillet {
            indices: [middle, third, fourth, end],
            previous: begin,
            next,
            corner: second_corner,
            selected,
            cap: Some(CapHalf {
                radius,
                line_end: next,
            }),
        },
    ])
}

/// The six indices around every possible cubic fillet of a contour: the line start, the
/// fillet's incoming endpoint, its two handles, its outgoing endpoint and the line end.
fn fillet_windows(length: usize, closed: bool) -> Vec<[usize; 6]> {
    if length < 6 {
        return Vec::new();
    }
    if closed {
        (0..length)
            .map(|begin| {
                [
                    (begin + length - 1) % length,
                    begin,
                    (begin + 1) % length,
                    (begin + 2) % length,
                    (begin + 3) % length,
                    (begin + 4) % length,
                ]
            })
            .collect()
    } else {
        (1..length - 4)
            .map(|begin| [begin - 1, begin, begin + 1, begin + 2, begin + 3, begin + 4])
            .collect()
    }
}

/// The sharp corner a cubic fillet replaced, when the window holds one.
///
/// The fillet must join two lines, each handle must leave its endpoint along that endpoint's
/// line, and the lines must meet beyond both endpoints.
fn fillet_corner(points: &[StoredPoint], window: [usize; 6]) -> Option<Point> {
    let [previous, begin, first, second, end, next] = window;
    if !points[previous].is_on_curve()
        || !points[begin].is_on_curve()
        || points[first].is_on_curve()
        || points[second].is_on_curve()
        || points[end].node.nodetype != NodeType::Curve
        || !points[next].is_on_curve()
    {
        return None;
    }
    let [previous, begin, first, second, end, next] = window.map(|index| points[index].position());
    let corner = line_intersection(previous, begin, end, next)?;
    let ahead = |from: Point, toward: Point, target: Point| (toward - from).dot(target - toward);
    if ahead(previous, begin, corner) <= 0.0 || ahead(next, end, corner) <= 0.0 {
        return None;
    }
    let tangent = |line_start: Point, endpoint: Point, handle: Point| {
        let line = endpoint - line_start;
        let handle = handle - endpoint;
        let lengths = line.hypot() * handle.hypot();
        lengths == 0.0 || (line.cross(handle).abs() / lengths <= FILLET_TANGENT_TOLERANCE)
    };
    (tangent(previous, begin, first) && tangent(next, end, second)).then_some(corner)
}

/// The tangent of half the angle that two lines enclose at `corner`.
fn half_angle_tangent(previous: Point, corner: Point, next: Point) -> Option<f64> {
    let previous_vector = previous - corner;
    let next_vector = next - corner;
    let lengths = previous_vector.hypot() * next_vector.hypot();
    if lengths == 0.0 {
        return None;
    }
    let angle = (previous_vector.dot(next_vector) / lengths)
        .clamp(-1.0, 1.0)
        .acos();
    let tangent = (angle * 0.5).tan();
    (tangent.is_finite() && tangent > 1e-6).then_some(tangent)
}

fn rounded_corner(
    previous: Point,
    corner: Point,
    next: Point,
    limit: f64,
    profile: RoundProfile,
) -> Option<[Point; 4]> {
    let previous_vector = previous - corner;
    let next_vector = next - corner;
    let previous_length = previous_vector.hypot();
    let next_length = next_vector.hypot();
    if previous_length < ROUND_GRID * 2.0 || next_length < ROUND_GRID * 2.0 {
        return None;
    }
    let previous_unit = previous_vector / previous_length;
    let next_unit = next_vector / next_length;
    let (offset, handle_ratio) = match profile {
        RoundProfile::Inferred {
            offset,
            handle_ratio,
        } => (offset.min(limit), handle_ratio),
        RoundProfile::Radius {
            radius,
            smoothing,
            stretch,
            outgoing_smoothing,
        } => {
            return smoothed_fillet(
                corner,
                [previous_unit, next_unit],
                radius?,
                [smoothing, outgoing_smoothing.unwrap_or(smoothing)],
                stretch,
                limit,
            );
        }
    };
    if offset < ROUND_GRID {
        return None;
    }
    let handle_length = offset * handle_ratio;
    let first_on = snap(corner + previous_unit * offset, ROUND_GRID);
    let second_on = snap(corner + next_unit * offset, ROUND_GRID);
    let first_handle = snap(first_on - previous_unit * handle_length, ROUND_GRID);
    let second_handle = snap(second_on - next_unit * handle_length, ROUND_GRID);
    (first_on != corner && second_on != corner && first_on != second_on).then_some([
        first_on,
        first_handle,
        second_handle,
        second_on,
    ])
}

/// The endpoints and handles of a fillet of `radius` at a corner whose lines leave along
/// `units`, the incoming and then the outgoing line, eased into those lines by `smoothing`.
///
/// The fillet's middle stays where a circular arc's middle would be while each end moves out to
/// `(1 + smoothing)` times the arc's tangent offset along its line. Where that exceeds `limit`,
/// the smoothing shrinks first and then the radius. A `stretch` other than 1 scales the arc
/// along the outgoing line by that factor, which keeps its centre and makes it elliptical.
fn smoothed_fillet(
    corner: Point,
    units: [Vec2; 2],
    radius: f64,
    smoothing: [f64; 2],
    stretch: f64,
    limit: f64,
) -> Option<[Point; 4]> {
    let [previous_unit, next_unit] = units;
    let [incoming_smoothing, outgoing_smoothing] = smoothing;
    if !stretch.is_finite() || stretch <= 0.0 {
        return None;
    }
    let half_tangent = half_angle_tangent(corner + previous_unit, corner, corner + next_unit)?;
    let (sine, cosine) = half_tangent.atan().sin_cos();
    // Each end must stay within the limit, and the outgoing end lies `stretch` times as far.
    let outgoing_limit = limit / stretch;
    let requested = radius / half_tangent;
    let tangent_offset = fitted_fillet(requested, incoming_smoothing, limit)
        .0
        .min(fitted_fillet(requested, outgoing_smoothing, outgoing_limit).0);
    let (_, incoming_smoothing) = fitted_fillet(tangent_offset, incoming_smoothing, limit);
    let (_, outgoing_smoothing) = fitted_fillet(tangent_offset, outgoing_smoothing, outgoing_limit);
    let incoming_offset = tangent_offset * (1.0 + incoming_smoothing);
    let outgoing_offset = tangent_offset * (1.0 + outgoing_smoothing) * stretch;
    if incoming_offset.min(outgoing_offset) < RADIUS_GRID {
        return None;
    }
    let radius = tangent_offset * half_tangent;
    // The arc's middle lies on the bisector, this far from the corner.
    let middle = radius / sine - radius;
    // A cubic with endpoints `p` along each line and handles `h` back toward the corner has its
    // middle at `(4p - 3h) / 8` along each line independently, so this handle keeps that middle
    // on the arc whatever the other end does. Stretching scales the middle's coordinate along
    // the outgoing line too.
    let handle = |endpoint: Point, scale: f64| {
        4.0 / 3.0 * (endpoint.distance(corner) - scale * middle / cosine)
    };
    // The ends keep their exact positions: rounding them to whole units would change the
    // smoothing by up to half a unit over the tangent offset, which is many percent on a small
    // radius. Snap to Grid rounds them on request.
    let first_on = along_line(corner, previous_unit, incoming_offset);
    let second_on = along_line(corner, next_unit, outgoing_offset);
    let first_handle = first_on - previous_unit * handle(first_on, 1.0);
    let second_handle = second_on - next_unit * handle(second_on, stretch);
    (first_on != corner && second_on != corner && first_on != second_on).then_some([
        first_on,
        first_handle,
        second_handle,
        second_on,
    ])
}

/// The tangent offset and smoothing of a fillet whose ends may lie at most `limit` from its
/// corner.
///
/// Where `(1 + smoothing)` tangent offsets exceed the limit, the smoothing shrinks first and
/// then the tangent offset.
fn fitted_fillet(tangent_offset: f64, smoothing: f64, limit: f64) -> (f64, f64) {
    if tangent_offset > limit {
        (limit, 0.0)
    } else if tangent_offset * (1.0 + smoothing) > limit {
        (tangent_offset, limit / tangent_offset - 1.0)
    } else {
        (tangent_offset, smoothing)
    }
}

/// The tangent offset and smoothing of a bend's inner fillet of `inner_radius` and `smoothing`
/// that leave room for both of the bend's fillets.
///
/// The outer fillet ends one leg width, measured along its lines, beyond the inner fillet. A
/// limit on the outer corner's sides therefore limits the inner fillet too: shrinking only the
/// outer fillet would move its centre away from the inner one and thicken the stroke in the
/// bend. As in [`fitted_fillet`], the smoothing shrinks first and then the radius.
fn concentric_fit(
    pair: &ConcentricPair,
    inner: &SelectedCorner,
    outer: &SelectedCorner,
    inner_radius: f64,
    smoothing: f64,
) -> (f64, f64) {
    let tangent_offset =
        (inner_radius / inner.half_tangent).min(concentric_limit(pair, inner, outer));
    if tangent_offset <= 0.0 {
        return (0.0, 0.0);
    }
    // Smoothing adds the same length to the ends of both fillets.
    let room = [0, 1]
        .map(|side| (outer.limit - pair.base[side]) / tangent_offset - pair.gain[side])
        .into_iter()
        .fold(inner.limit / tangent_offset - 1.0, f64::min);
    (tangent_offset, smoothing.min(room).max(0.0))
}

/// The largest tangent offset of a bend's inner fillet for which both of the bend's fillets fit
/// their sides.
fn concentric_limit(pair: &ConcentricPair, inner: &SelectedCorner, outer: &SelectedCorner) -> f64 {
    [0, 1]
        .map(|side| (outer.limit - pair.base[side]) / pair.gain[side])
        .into_iter()
        .fold(inner.limit, f64::min)
        .max(0.0)
}

/// How far beyond a sharp inner corner the outer corner's sides let a concentric outer fillet
/// reach. A negative value means that the sides are too short even for the fillet around a
/// sharp inner corner, whose radius is the stroke width.
fn concentric_room(pair: &ConcentricPair, outer: &SelectedCorner) -> f64 {
    outer.limit - pair.base[0].max(pair.base[1])
}

/// The profile that makes an outer corner's fillet concentric with an inner fillet whose arc
/// leaves its lines `tangent_offset` from the inner corner, eased by `inner_smoothing`.
fn concentric_outer_profile(
    pair: &ConcentricPair,
    outer: &SelectedCorner,
    tangent_offset: f64,
    inner_smoothing: f64,
) -> RoundProfile {
    let [incoming_offset, outgoing_offset] = pair.outer_offsets(tangent_offset);
    let extension = inner_smoothing * tangent_offset;
    RoundProfile::Radius {
        radius: Some(incoming_offset * outer.half_tangent),
        // Both fillets leave each line the same length beyond their arcs, so both start at the
        // same place across the stroke.
        smoothing: extension / incoming_offset,
        stretch: outgoing_offset / incoming_offset,
        outgoing_smoothing: Some(extension / outgoing_offset),
    }
}

/// Whether an outer fillet lies where concentric rounding around an inner fillet would put it,
/// at its ends and at its middle.
fn is_concentric(pair: &ConcentricPair, inner: &SelectedCorner, outer: &SelectedCorner) -> bool {
    let (Some(inner_radius), Some(actual)) = (inner.radius, outer.curve) else {
        return false;
    };
    let RoundProfile::Radius {
        radius: Some(radius),
        smoothing,
        stretch,
        outgoing_smoothing,
    } = concentric_outer_profile(
        pair,
        outer,
        inner_radius / inner.half_tangent,
        inner.smoothing,
    )
    else {
        return false;
    };
    // No side limit applies here: an outer fillet that its sides cut short has another centre
    // than the inner fillet and must not count as concentric.
    let Some(expected) = smoothed_fillet(
        outer.position,
        [outer.incoming, outer.outgoing],
        radius,
        [smoothing, outgoing_smoothing.unwrap_or(smoothing)],
        stretch,
        f64::INFINITY,
    ) else {
        return false;
    };
    [
        (expected[0], actual[0]),
        (expected[3], actual[3]),
        (fillet_middle(expected), fillet_middle(actual)),
    ]
    .into_iter()
    .all(|(expected, actual)| expected.distance(actual) <= CONCENTRIC_MATCH_TOLERANCE)
}

/// Pair selected corners into stroke bends, nearest pairs first. Each corner joins at most one
/// pair.
fn concentric_pairs(corners: &[SelectedCorner]) -> Vec<ConcentricPair> {
    let mut candidates = Vec::new();
    for (outer, outer_corner) in corners.iter().enumerate() {
        for (inner, inner_corner) in corners.iter().enumerate() {
            if outer == inner {
                continue;
            }
            if let Some((base, gain)) = concentric_reach(outer_corner, inner_corner) {
                let distance = outer_corner.position.distance(inner_corner.position);
                candidates.push((
                    ConcentricPair {
                        inner,
                        outer,
                        base,
                        gain,
                    },
                    distance,
                ));
            }
        }
    }
    candidates.sort_by(|(_, first_distance), (_, second_distance)| {
        first_distance.total_cmp(second_distance)
    });
    let mut used = vec![false; corners.len()];
    let mut pairs = Vec::new();
    for (pair, _) in candidates {
        if used[pair.inner] || used[pair.outer] {
            continue;
        }
        used[pair.inner] = true;
        used[pair.outer] = true;
        pairs.push(pair);
    }
    pairs
}

/// The `base` and `gain` of the [`ConcentricPair`] that an outer and an inner corner form, or
/// `None` when the corners do not form a bend.
///
/// The centre of the inner fillet lies on the inner corner's bisector. The outer fillet around
/// that centre touches each outer line at the point nearest to the centre, which moves along
/// the line as the inner fillet grows. Between parallel edges that is the tangent point of the
/// circle one stroke width larger.
fn concentric_reach(
    outer: &SelectedCorner,
    inner: &SelectedCorner,
) -> Option<([f64; 2], [f64; 2])> {
    // With a consistent ink side, the contour turns one way around the outside of a bend and the
    // other way around its inside, whether both corners share a contour or not.
    if outer.turn() * inner.turn() >= 0.0 {
        return None;
    }
    let parallel = |first: Vec2, second: Vec2| {
        first.dot(second) > 0.0 && first.cross(second).abs() <= CONCENTRIC_ANGLE_TOLERANCE
    };
    if !(parallel(outer.incoming, inner.incoming) && parallel(outer.outgoing, inner.outgoing)
        || parallel(outer.incoming, inner.outgoing) && parallel(outer.outgoing, inner.incoming))
    {
        return None;
    }
    let sine = outer.incoming.cross(outer.outgoing);
    if sine.abs() < 1e-6 {
        return None;
    }
    // The inner corner must lie inside the outer corner's angle, where both lines lead.
    let offset = inner.position - outer.position;
    if offset.cross(outer.outgoing) / sine <= 0.0 || outer.incoming.cross(offset) / sine <= 0.0 {
        return None;
    }
    let incoming_width = outer.incoming.cross(offset).abs();
    let outgoing_width = outer.outgoing.cross(offset).abs();
    if incoming_width.min(outgoing_width) < RADIUS_GRID {
        return None;
    }
    let bisector = inner.incoming + inner.outgoing;
    let length = bisector.hypot();
    if length < 1e-9 {
        return None;
    }
    // The centre lies this far along the bisector for every unit of tangent offset.
    let centre = bisector / length * inner.half_tangent.hypot(1.0);
    let base = [offset.dot(outer.incoming), offset.dot(outer.outgoing)];
    let gain = [centre.dot(outer.incoming), centre.dot(outer.outgoing)];
    // The outer fillet must touch both lines beyond the outer corner and grow with the inner one.
    (base[0].min(base[1]) >= RADIUS_GRID && gain[0].min(gain[1]) > 1e-6).then_some((base, gain))
}

/// The neighbours of the point at `index` that a corner there joins, or `None` at the ends of an
/// open contour and on contours too short to hold a corner.
fn corner_neighbors(index: usize, length: usize, closed: bool) -> Option<(usize, usize)> {
    if length < 3 {
        None
    } else if closed {
        Some(((index + length - 1) % length, (index + 1) % length))
    } else if index > 0 && index + 1 < length {
        Some((index - 1, index + 1))
    } else {
        None
    }
}

fn validate_smoothing(smoothing: f64) -> Result<(), DocumentEditError> {
    if !smoothing.is_finite() {
        return Err(DocumentEditError::NonFinite);
    }
    if !(0.0..=1.0).contains(&smoothing) {
        return Err(DocumentEditError::Rejected);
    }
    Ok(())
}

/// The point `distance` from `start` along `unit`.
///
/// On a horizontal or vertical line the point keeps the start's other coordinate exactly, and
/// its coordinate along the line is rounded to a millionth of a unit. That removes
/// floating-point noise such as 49.99999999999999 while keeping intended fractions such as 12.8.
/// Points on other lines keep their exact position, so that they stay on the line.
fn along_line(start: Point, unit: Vec2, distance: f64) -> Point {
    const PRECISION: f64 = 1e6;
    let clean = |value: f64| (value * PRECISION).round() / PRECISION;
    if unit.y.abs() < 1e-9 {
        Point::new(clean(start.x + unit.x.signum() * distance), start.y)
    } else if unit.x.abs() < 1e-9 {
        Point::new(start.x, clean(start.y + unit.y.signum() * distance))
    } else {
        start + unit * distance
    }
}

fn fillet_middle([begin, first, second, end]: [Point; 4]) -> Point {
    ((begin.to_vec2() + first.to_vec2() * 3.0 + second.to_vec2() * 3.0 + end.to_vec2()) / 8.0)
        .to_point()
}

fn infer_round_profile(draft: &LayerEditDraft) -> (f64, f64) {
    let mut offsets = Vec::new();
    let mut ratios = Vec::new();
    for contour in draft
        .view()
        .contours()
        .filter(|contour| !contour.is_hyper())
    {
        let points: Vec<_> = contour
            .points()
            .map(|point| {
                (
                    point.position(),
                    point.point_type() != super::LayerPointType::OffCurve,
                )
            })
            .collect();
        let length = points.len();
        if length < 6 {
            continue;
        }
        let starts: Box<dyn Iterator<Item = usize>> = if contour.is_closed() {
            Box::new(0..length)
        } else {
            Box::new(1..length.saturating_sub(4))
        };
        for start in starts {
            let [previous, begin, first, second, end, next] = if contour.is_closed() {
                [
                    (start + length - 1) % length,
                    start,
                    (start + 1) % length,
                    (start + 2) % length,
                    (start + 3) % length,
                    (start + 4) % length,
                ]
            } else {
                [start - 1, start, start + 1, start + 2, start + 3, start + 4]
            };
            let mut unique = [previous, begin, first, second, end, next];
            unique.sort_unstable();
            if unique.windows(2).any(|pair| pair[0] == pair[1])
                || !points[previous].1
                || !points[begin].1
                || points[first].1
                || points[second].1
                || !points[end].1
                || !points[next].1
            {
                continue;
            }
            let Some(corner) = line_intersection(
                points[previous].0,
                points[begin].0,
                points[end].0,
                points[next].0,
            ) else {
                continue;
            };
            let start_offset = corner.distance(points[begin].0);
            let end_offset = corner.distance(points[end].0);
            if start_offset < ROUND_GRID || end_offset < ROUND_GRID {
                continue;
            }
            let first_handle = points[first].0.distance(points[begin].0);
            let second_handle = points[end].0.distance(points[second].0);
            offsets.push((start_offset + end_offset) * 0.5);
            if first_handle > 0.0 {
                ratios.push(first_handle / start_offset);
            }
            if second_handle > 0.0 {
                ratios.push(second_handle / end_offset);
            }
        }
    }
    (
        median_or_default(offsets, DEFAULT_ROUND_OFFSET),
        median_or_default(ratios, DEFAULT_ROUND_HANDLE_RATIO).clamp(0.1, 1.0),
    )
}

fn validate_selected_points(
    draft: &LayerEditDraft,
    selected: &[PointId],
) -> Result<(), DocumentEditError> {
    let available: HashSet<_> = draft
        .layer
        .paths()
        .flat_map(|path| &path.nodes)
        .map(|node| PointId(read_id(&node.format_specific).expect("canonical point identity")))
        .collect();
    for point in selected {
        if !available.contains(point) {
            return Err(DocumentEditError::MissingPoint(*point));
        }
    }
    Ok(())
}

fn stored_points(path: &babelfont::Path, preserved: &PreservedContour) -> Vec<StoredPoint> {
    path.nodes
        .iter()
        .map(|node| {
            let id = PointId(read_id(&node.format_specific).expect("canonical point identity"));
            StoredPoint {
                node: node.clone(),
                preserved: preserved
                    .points
                    .iter()
                    .find(|point| point.id == id)
                    .expect("canonical point preservation")
                    .clone(),
            }
        })
        .collect()
}

fn fresh_point(position: Point, point_type: NodeType, smooth: bool) -> StoredPoint {
    let (_, node, preserved) = new_document_point(position, point_type, smooth);
    StoredPoint { node, preserved }
}

fn snap(point: Point, grid: f64) -> Point {
    Point::new(
        (point.x / grid).round() * grid,
        (point.y / grid).round() * grid,
    )
}

fn line_intersection(a: Point, b: Point, c: Point, d: Point) -> Option<Point> {
    let first = b - a;
    let second = d - c;
    let cross = first.x * second.y - first.y * second.x;
    if cross.abs() < 1e-6 {
        return None;
    }
    let delta = c - a;
    let parameter = (delta.x * second.y - delta.y * second.x) / cross;
    Some(a + first * parameter)
}

fn median_or_default(mut values: Vec<f64>, default: f64) -> f64 {
    values.retain(|value| value.is_finite() && *value > 0.0);
    if values.is_empty() {
        return default;
    }
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

fn ensure_points_finite(points: &[Point]) -> Result<(), DocumentEditError> {
    points
        .iter()
        .all(|point| point.x.is_finite() && point.y.is_finite())
        .then_some(())
        .ok_or(DocumentEditError::NonFinite)
}

fn node_position(node: &Node) -> Point {
    Point::new(node.x, node.y)
}

fn explicit_cubic_handles(nodes: &[Node]) -> Vec<bool> {
    let length = nodes.len();
    let mut handles = vec![false; length];
    for start in 0..length {
        let first = (start + 1) % length;
        let second = (start + 2) % length;
        let end = (start + 3) % length;
        if nodes[start].nodetype != NodeType::OffCurve
            && nodes[first].nodetype == NodeType::OffCurve
            && nodes[second].nodetype == NodeType::OffCurve
            && nodes[end].nodetype == NodeType::Curve
        {
            handles[first] = true;
            handles[second] = true;
        }
    }
    handles
}
