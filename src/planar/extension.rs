//! First isolated hits on a line's open forward ray.
use super::{Evaluation, ExtensionTarget, Locus, Measurements, Planar, PointRef, Position};
use crate::solver::{ResidualValues, Residuals};

const HIT_TOLERANCE: f64 = 1e-9;

pub(super) enum HitFailure {
    DegenerateGuide,
    OffRay,
    Missing,
    Overlap,
}

impl HitFailure {
    fn message(self) -> &'static str {
        match self {
            Self::DegenerateGuide => "extended point needs a nonzero line guide",
            Self::OffRay => "extended target point must lie on the forward ray past the guide end",
            Self::Missing => "extended ray has no forward hit on the bounded target",
            Self::Overlap => {
                "extended ray overlaps the target segment instead of meeting an isolated hit"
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
        let offset = center.minus(self.end);
        let along = self.direction.dot(offset);
        let lateral = self.direction.cross(offset).abs();
        let half_chord = ((radius - lateral).max(0.0) * (radius + lateral)).sqrt();
        [along - half_chord, along + half_chord]
            .into_iter()
            .filter(move |&distance| {
                radius > 0.0 && lateral <= radius + self.tolerance && distance > self.tolerance
            })
            .map(|distance| self.point_at(distance))
    }
}

impl Evaluation<'_> {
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
        guide: usize,
        target: ExtensionTarget,
    ) -> Result<Position, HitFailure> {
        self.extension_target(&self.extension_ray(guide), target)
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
            ExtensionTarget::Path(_) => unreachable!("extension targets are bounded curves"),
        }
    }

    pub(super) fn extension_residual(
        &self,
        hit: PointRef,
        guide: usize,
        target: ExtensionTarget,
    ) -> Residuals {
        let ray = self.extension_ray(guide);
        let hit = self.point(hit);
        let forward = (ray.tolerance - ray.distance(hit)).max(0.0);
        let offset = ray.direction.cross(hit.minus(ray.end));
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
                let equalities = match self.extension_target(&ray, target) {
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
    pub(crate) fn extended_seed(&self, state: &Evaluation<'_>) -> Option<(PointRef, Position)> {
        let Self::Extended { hit, guide, target } = *self else {
            return None;
        };
        state
            .extension_hit(guide, target)
            .ok()
            .map(|position| (hit, position))
    }

    pub(crate) fn extension_failure(&self, state: &Evaluation<'_>) -> Option<&'static str> {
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
