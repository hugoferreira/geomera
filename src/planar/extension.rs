//! First isolated hits on a line's forward ray or an arc's remaining sweep.
use super::{
    ArcSample, Evaluation, ExtensionGuide, ExtensionTarget, Locus, Measurements, ParameterValues,
    Planar, PointRef, Position,
};
use crate::arc_geometry::outside_sweep;
use crate::solver::{ResidualValues, Residuals};
use std::f64::consts::TAU;

const HIT_TOLERANCE: f64 = 1e-9;

pub(super) enum HitFailure {
    DegenerateGuide,
    OffRay,
    OffArc,
    Missing,
    Overlap,
}

impl HitFailure {
    fn message(self) -> &'static str {
        match self {
            Self::DegenerateGuide => "extended point needs a nondegenerate guide",
            Self::OffRay => "extended target point must lie on the forward ray past the guide end",
            Self::Missing => "extension has no forward hit on the bounded target",
            Self::Overlap => "extension overlaps the target instead of meeting an isolated hit",
            Self::OffArc => {
                "extended target point must lie on the remaining sweep past the guide end"
            }
        }
    }
}

struct Ray {
    end: Position,
    direction: Position,
    tolerance: f64,
    degenerate: bool,
}

impl Ray {
    fn point_at(&self, distance: f64) -> Position {
        self.end.plus(self.direction.scaled(distance))
    }

    fn distance(&self, point: Position) -> f64 {
        self.direction.dot(point.minus(self.end))
    }

    fn segment_hit(&self, first: Position, last: Position) -> Result<Position, HitFailure> {
        let segment = last.minus(first);
        let length = segment.norm();
        let tangent = segment.unit();
        let offset = first.minus(self.end);
        let crossing = self.direction.cross(tangent);
        if crossing.abs() <= 32.0 * f64::EPSILON {
            let overlaps = length > 0.0
                && self.direction.cross(offset).abs() <= self.tolerance
                && self.distance(first).max(self.distance(last)) > self.tolerance;
            return Err(if overlaps {
                HitFailure::Overlap
            } else {
                HitFailure::Missing
            });
        }
        let along_ray = offset.cross(tangent) / crossing;
        let along_segment = offset.cross(self.direction) / crossing;
        if along_ray > self.tolerance
            && (-self.tolerance..=length + self.tolerance).contains(&along_segment)
        {
            Ok(self.point_at(along_ray))
        } else {
            Err(HitFailure::Missing)
        }
    }

    fn round_hits(&self, center: Position, radius: f64) -> impl Iterator<Item = Position> + '_ {
        circle_line(center, radius, self.end, self.direction, self.tolerance)
            .into_iter()
            .flatten()
            .filter(|&distance| distance > self.tolerance)
            .map(|distance| self.point_at(distance))
    }
}

fn circle_line(
    center: Position,
    radius: f64,
    origin: Position,
    direction: Position,
    tolerance: f64,
) -> Option<[f64; 2]> {
    let offset = center.minus(origin);
    let along = direction.dot(offset);
    let lateral = direction.cross(offset).abs();
    if radius <= 0.0 || lateral > radius + tolerance {
        return None;
    }
    let half_chord = ((radius - lateral).max(0.0) * (radius + lateral)).sqrt();
    Some([along - half_chord, along + half_chord])
}

struct ArcExtension {
    guide: ArcSample,
    tolerance: f64,
}

impl ArcExtension {
    fn remaining(&self) -> f64 {
        TAU - self.guide.sweep.abs()
    }

    fn phase(&self, radial: Position) -> f64 {
        (self.guide.to.angle_to(radial) * self.guide.sweep.signum()).rem_euclid(TAU)
    }

    fn travel(&self, point: Position) -> Option<f64> {
        let phase = self.phase(point.minus(self.guide.center));
        (phase.min(TAU - phase) > HIT_TOLERANCE && phase <= self.remaining() + HIT_TOLERANCE)
            .then_some(phase)
    }

    fn first(&self, points: impl IntoIterator<Item = Position>) -> Result<Position, HitFailure> {
        points
            .into_iter()
            .filter_map(|point| self.travel(point).map(|travel| (travel, point)))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, point)| point)
            .ok_or(HitFailure::Missing)
    }

    fn round_hit(
        &self,
        center: Position,
        radius: f64,
        arc: Option<ArcSample>,
    ) -> Result<Position, HitFailure> {
        let offset = center.minus(self.guide.center);
        let distance = offset.norm();
        let guide_radius = self.guide.radius();
        if distance <= self.tolerance && (guide_radius - radius).abs() <= self.tolerance {
            let Some(arc) = arc else {
                return Err(HitFailure::Overlap);
            };
            let same_direction = arc.sweep * self.guide.sweep > 0.0;
            let first = if same_direction { arc.from } else { arc.to };
            let start = self.phase(first);
            for start in [start - TAU, start] {
                let overlap = (start + arc.sweep.abs()).min(self.remaining()) - start.max(0.0);
                if overlap > HIT_TOLERANCE {
                    return Err(HitFailure::Overlap);
                }
            }
            return self.first([arc.center.plus(arc.from), arc.center.plus(arc.to)]);
        }
        if radius <= 0.0
            || distance <= self.tolerance
            || distance > guide_radius + radius + self.tolerance
            || distance < (guide_radius - radius).abs() - self.tolerance
        {
            return Err(HitFailure::Missing);
        }
        let direction = offset.unit();
        let along = (distance * distance + (guide_radius - radius) * (guide_radius + radius))
            / (2.0 * distance);
        let half_chord = ((guide_radius - along) * (guide_radius + along))
            .max(0.0)
            .sqrt();
        let middle = self.guide.center.plus(direction.scaled(along));
        let normal = Position::new(-direction.y, direction.x).scaled(half_chord);
        self.first(
            [middle.plus(normal), middle.minus(normal)]
                .into_iter()
                .filter(|&hit| {
                    arc.is_none_or(|arc| arc.outside(hit.minus(arc.center)) <= HIT_TOLERANCE)
                }),
        )
    }
}

impl<R: ParameterValues> Evaluation<'_, R> {
    fn extension_ray(&self, guide: usize) -> Ray {
        let (start, end) = self.endpoints(guide);
        let run = end.minus(start);
        Ray {
            end,
            direction: run.unit(),
            tolerance: HIT_TOLERANCE.max(16.0 * f64::EPSILON * end.norm()),
            degenerate: run.norm() * self.scale <= HIT_TOLERANCE,
        }
    }

    pub(super) fn extension_hit(
        &self,
        guide: ExtensionGuide,
        target: ExtensionTarget,
    ) -> Result<Position, HitFailure> {
        match guide {
            ExtensionGuide::Line(guide) => {
                self.extension_target(&self.extension_ray(guide), target)
            }
            ExtensionGuide::Arc(guide) => self.arc_extension_hit(self.arc(guide), target),
        }
    }

    fn arc_extension_hit(
        &self,
        guide: ArcSample,
        target: ExtensionTarget,
    ) -> Result<Position, HitFailure> {
        let radius = guide.radius();
        if radius * self.scale <= HIT_TOLERANCE
            || !(0.0 < guide.sweep.abs() && guide.sweep.abs() < TAU)
        {
            return Err(HitFailure::DegenerateGuide);
        }
        let arc = ArcExtension {
            guide,
            tolerance: HIT_TOLERANCE.max(16.0 * f64::EPSILON * guide.center.norm()),
        };
        match target {
            ExtensionTarget::Point(point) => {
                let point = self.point(point);
                if (point.minus(guide.center).norm() - radius).abs() <= arc.tolerance
                    && arc.travel(point).is_some()
                {
                    Ok(point)
                } else {
                    Err(HitFailure::OffArc)
                }
            }
            ExtensionTarget::Path(Locus::Segment(index)) => {
                let (start, end) = self.endpoints(index);
                let run = end.minus(start);
                let length = run.norm();
                let direction = run.unit();
                let roots = circle_line(guide.center, radius, start, direction, arc.tolerance)
                    .ok_or(HitFailure::Missing)?;
                arc.first(
                    roots
                        .into_iter()
                        .filter(|distance| {
                            (-arc.tolerance..=length + arc.tolerance).contains(distance)
                        })
                        .map(|distance| start.plus(direction.scaled(distance))),
                )
            }
            ExtensionTarget::Path(Locus::Circle(index)) => arc.round_hit(
                self.point(PointRef::Center(index)),
                self.radius(index),
                None,
            ),
            ExtensionTarget::Path(Locus::Arc(index)) => {
                let target = self.arc(index);
                arc.round_hit(target.center, target.radius(), Some(target))
            }
            ExtensionTarget::Path(_) => unreachable!("extension targets are bounded paths"),
        }
    }

    fn extension_target(&self, ray: &Ray, target: ExtensionTarget) -> Result<Position, HitFailure> {
        if ray.degenerate {
            return Err(HitFailure::DegenerateGuide);
        }
        match target {
            ExtensionTarget::Point(point) => {
                let point = self.point(point);
                if ray.direction.cross(point.minus(ray.end)).abs() <= ray.tolerance
                    && ray.distance(point) > ray.tolerance
                {
                    Ok(point)
                } else {
                    Err(HitFailure::OffRay)
                }
            }
            ExtensionTarget::Path(Locus::Segment(index)) => {
                let (first, last) = self.endpoints(index);
                ray.segment_hit(first, last)
            }
            ExtensionTarget::Path(Locus::Circle(index)) => ray
                .round_hits(self.point(PointRef::Center(index)), self.radius(index))
                .next()
                .ok_or(HitFailure::Missing),
            ExtensionTarget::Path(Locus::Arc(index)) => {
                let arc = self.arc(index);
                ray.round_hits(arc.center, arc.radius())
                    .find(|hit| arc.outside(hit.minus(arc.center)) <= HIT_TOLERANCE)
                    .ok_or(HitFailure::Missing)
            }
            ExtensionTarget::Path(_) => unreachable!("extension targets are bounded paths"),
        }
    }

    pub(super) fn extension_residual(
        &self,
        hit: PointRef,
        guide: ExtensionGuide,
        target: ExtensionTarget,
    ) -> Residuals {
        let hit = self.point(hit);
        let (offset, forward) = match guide {
            ExtensionGuide::Line(index) => {
                let ray = self.extension_ray(index);
                (
                    ray.direction.cross(hit.minus(ray.end)),
                    (ray.tolerance - ray.distance(hit)).max(0.0),
                )
            }
            ExtensionGuide::Arc(index) => {
                let arc = self.arc(index);
                let radial = hit.minus(arc.center);
                let sweep = (TAU - arc.sweep.abs()) * arc.sweep.signum();
                (
                    radial.norm() - arc.radius(),
                    outside_sweep(arc.to, radial, sweep),
                )
            }
        };
        match target {
            ExtensionTarget::Point(point) => {
                let delta = hit.minus(self.point(point));
                Residuals::equalities(ResidualValues::from_slice(&[delta.x, delta.y, offset]))
                    .with_bounds([forward])
            }
            ExtensionTarget::Path(locus) => {
                // Incidence provides differentiable guidance when a trial ray
                // misses and also records every target parameter for the graph.
                let incidence = self.incidence(hit, locus);
                let equalities = match self.extension_hit(guide, target) {
                    Ok(first) => {
                        let delta = hit.minus(first);
                        [delta.x, delta.y]
                    }
                    Err(_) => [offset, incidence.equalities_slice()[0]],
                };
                Residuals::equalities(ResidualValues::from_slice(&equalities))
                    .with_bounds(incidence.bounds_slice().iter().copied().chain([forward]))
            }
        }
    }
}

impl Planar {
    pub(crate) fn extended_seed(
        &self,
        state: &Evaluation<'_, impl ParameterValues>,
    ) -> Option<(PointRef, Position)> {
        let Self::Extended { hit, guide, target } = *self else {
            return None;
        };
        state
            .extension_hit(guide, target)
            .ok()
            .map(|position| (hit, position))
    }

    pub(crate) fn extension_failure(
        &self,
        state: &Evaluation<'_, impl ParameterValues>,
    ) -> Option<&'static str> {
        if let Self::Extended { guide, target, .. } = *self {
            state
                .extension_hit(guide, target)
                .err()
                .map(HitFailure::message)
        } else {
            None
        }
    }
}
