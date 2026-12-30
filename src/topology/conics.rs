//! Intersection and scanline calculations for bounded conics.
use super::{offsets, polynomial_roots};
use crate::Position;
use crate::arc_geometry::angle_travel;
use smallvec::SmallVec;
use std::f64::consts::PI;

#[derive(Clone, Copy)]
pub(super) enum Conic {
    Ellipse(EllipseSpan),
    Open(OpenConic),
}

#[derive(Clone, Copy)]
pub(super) enum OpenKind {
    Parabola,
    Hyperbola,
}

#[derive(Clone, Copy)]
pub(super) struct OpenConic {
    pub(super) origin: Position,
    pub(super) x: Position,
    pub(super) y: Position,
    pub(super) kind: OpenKind,
    pub(super) range: [f64; 2],
    pub(super) endpoints: [Position; 2],
}

#[derive(Clone, Copy)]
pub(super) struct EllipseSpan {
    pub(super) center: Position,
    pub(super) major: Position,
    pub(super) minor: Position,
    pub(super) start: f64,
    pub(super) sweep: f64,
    pub(super) endpoints: [Position; 2],
}

impl EllipseSpan {
    pub(super) fn at(self, angle: f64) -> Position {
        let (sine, cosine) = angle.sin_cos();
        self.center
            .plus(self.major.scaled(cosine))
            .plus(self.minor.scaled(sine))
    }

    fn local(self, vector: Position) -> Position {
        Position::new(
            self.major.dot(vector) / self.major.dot(self.major),
            self.minor.dot(vector) / self.minor.dot(self.minor),
        )
    }

    fn covers(self, position: Position, tolerance: f64) -> bool {
        let local = self.local(position.minus(self.center));
        angle_travel(self.start, self.sweep, local.y.atan2(local.x)) <= self.sweep.abs()
            || self
                .endpoints
                .iter()
                .any(|&end| end.minus(position).norm() <= tolerance)
    }

    fn vertical_cuts(self) -> (f64, [f64; 4]) {
        let phase = self.minor.y.atan2(self.major.y);
        let sweep = self.sweep.abs();
        let mut cuts = [
            0.0,
            sweep,
            angle_travel(self.start, self.sweep, phase).min(sweep),
            angle_travel(self.start, self.sweep, phase + PI).min(sweep),
        ];
        cuts.sort_unstable_by(f64::total_cmp);
        (phase, cuts)
    }

    pub(super) fn y_extents(self) -> [f64; 4] {
        let (_, cuts) = self.vertical_cuts();
        let direction = self.sweep.signum();
        [
            self.endpoints[0].y,
            self.endpoints[1].y,
            self.at(self.start + cuts[1] * direction).y,
            self.at(self.start + cuts[2] * direction).y,
        ]
    }

    pub(super) fn crossings(self, y: f64) -> SmallVec<[f64; 2]> {
        let (phase, cuts) = self.vertical_cuts();
        let direction = self.sweep.signum();
        let sweep = self.sweep.abs();
        let amplitude = self.major.y.hypot(self.minor.y);
        let angle = ((y - self.center.y) / amplitude).clamp(-1.0, 1.0).acos();
        let endpoint_y = |travel| {
            if travel == 0.0 {
                self.endpoints[0].y
            } else if travel == sweep {
                self.endpoints[1].y
            } else {
                self.at(self.start + travel * direction).y
            }
        };
        cuts.windows(2)
            .filter_map(|pair| {
                let [lo, hi] = [pair[0], pair[1]];
                if lo >= hi || (endpoint_y(lo) > y) == (endpoint_y(hi) > y) {
                    return None;
                }
                let side = (self.start + (lo + hi) * 0.5 * direction - phase).sin();
                Some(self.at(phase + angle.copysign(side)).x)
            })
            .collect()
    }

    pub(super) fn touches_segment(
        self,
        a: Position,
        b: Position,
        tolerance: f64,
        unexpected: impl Fn(Position) -> bool,
    ) -> bool {
        let edge = b.minus(a);
        let local_edge = self.local(edge);
        let length = local_edge.norm();
        let unit = local_edge.scaled(1.0 / length);
        let center = self.local(self.center.minus(a));
        let projection = unit.dot(center);
        let distance = unit.cross(center).abs();
        let local_tolerance =
            tolerance * (unit.y / self.major.norm()).hypot(unit.x / self.minor.norm());
        offsets(1.0, distance, local_tolerance).is_some_and(|solutions| {
            solutions.into_iter().any(|offset| {
                let t = (projection + offset) / length;
                let margin = tolerance / edge.norm();
                if !(-margin..=1.0 + margin).contains(&t) {
                    return false;
                }
                let point = a.plus(edge.scaled(t));
                self.covers(point, tolerance) && unexpected(point)
            })
        })
    }

    fn is_near(self, point: Position, tolerance: f64) -> bool {
        if self
            .endpoints
            .iter()
            .any(|&end| point.minus(end).norm() <= tolerance)
        {
            return true;
        }
        let local = self.local(point.minus(self.center));
        if (local.norm() - 1.0).abs() * self.major.norm().min(self.minor.norm()) > tolerance {
            return false;
        }

        // Radial projection in unit-circle coordinates is a cheap initial
        // estimate. Refine in world coordinates for eccentric ellipses.
        let mut angle = local.y.atan2(local.x);
        for _ in 0..4 {
            let (sine, cosine) = angle.sin_cos();
            let radial = self.major.scaled(cosine).plus(self.minor.scaled(sine));
            let projected = self.center.plus(radial);
            let offset = projected.minus(point);
            if offset.norm() <= tolerance && self.covers(projected, tolerance) {
                return true;
            }
            let tangent = self.minor.scaled(cosine).minus(self.major.scaled(sine));
            let derivative = tangent.dot(tangent) - offset.dot(radial);
            if derivative <= 0.0 {
                break;
            }
            angle -= offset.dot(tangent) / derivative;
        }
        false
    }

    pub(super) fn touches_ellipse(
        self,
        target: Self,
        tolerance: f64,
        unexpected: impl Fn(Position) -> bool,
    ) -> bool {
        let delta = self.center.minus(target.center);
        let extent = |ellipse: Self| {
            Position::new(
                ellipse.major.x.hypot(ellipse.minor.x),
                ellipse.major.y.hypot(ellipse.minor.y),
            )
        };
        let extent = extent(self).plus(extent(target));
        if delta.x.abs() > extent.x + tolerance || delta.y.abs() > extent.y + tolerance {
            return false;
        }
        let center = target.local(delta);
        let major = target.local(self.major);
        let minor = target.local(self.minor);
        // On each half-turn substitute q = tan(angle / 2). After clearing
        // the denominator, the target's implicit ellipse equation is quartic.
        for rotation in [0.0, PI] {
            let sign = rotation.cos();
            let a = center.plus(major.scaled(sign));
            let b = minor.scaled(2.0 * sign);
            let c = center.minus(major.scaled(sign));
            let coefficients = [
                a.dot(a) - 1.0,
                2.0 * a.dot(b),
                b.dot(b) + 2.0 * a.dot(c) - 2.0,
                2.0 * b.dot(c),
                c.dot(c) - 1.0,
            ];
            if coefficients
                .iter()
                .all(|value| value.abs() <= 64.0 * f64::EPSILON)
            {
                // Coincident supports can still describe disjoint trims or
                // share only their declared endpoints.
                return self
                    .endpoints
                    .into_iter()
                    .chain([self.at(self.start + self.sweep / 2.0)])
                    .any(|point| unexpected(point) && target.covers(point, tolerance))
                    || target
                        .endpoints
                        .into_iter()
                        .chain([target.at(target.start + target.sweep / 2.0)])
                        .any(|point| unexpected(point) && self.covers(point, tolerance));
            }
            if polynomial_roots(&coefficients).into_iter().any(|q| {
                let point = self.at(rotation + 2.0 * q.atan());
                unexpected(point)
                    && self.covers(point, tolerance)
                    && target.covers(point, tolerance)
            }) {
                return true;
            }

            // Solver noise can split a tangent pair or leave a small gap.
            // The stationary points of the uncleared implicit equation
            // P(q)/(1+q²)² identify where to check world-space distance.
            let [d0, d1, d2, d3, d4] = coefficients;
            let stationary = [
                d1,
                2.0 * d2 - 4.0 * d0,
                3.0 * (d3 - d1),
                4.0 * d4 - 2.0 * d2,
                -d3,
            ];
            if polynomial_roots(&stationary).into_iter().any(|q| {
                let point = self.at(rotation + 2.0 * q.atan());
                unexpected(point)
                    && self.covers(point, tolerance)
                    && target.is_near(point, tolerance)
            }) {
                return true;
            }
        }
        self.endpoints
            .into_iter()
            .any(|point| unexpected(point) && target.is_near(point, tolerance))
            || target
                .endpoints
                .into_iter()
                .any(|point| unexpected(point) && self.is_near(point, tolerance))
    }
}

impl OpenConic {
    fn local(self, point: Position) -> Position {
        let delta = point.minus(self.origin);
        let determinant = self.x.cross(self.y);
        Position::new(
            delta.cross(self.y) / determinant,
            self.x.cross(delta) / determinant,
        )
    }

    fn parameter(self, local: Position) -> f64 {
        match self.kind {
            OpenKind::Parabola => local.x,
            OpenKind::Hyperbola => local.y.asinh(),
        }
    }

    fn at(self, t: f64) -> Position {
        let (u, v) = match self.kind {
            OpenKind::Parabola => (t, t * t),
            OpenKind::Hyperbola => (t.cosh(), t.sinh()),
        };
        self.origin.plus(self.x.scaled(u)).plus(self.y.scaled(v))
    }

    fn vertical_turn(self) -> Option<f64> {
        let turn = match self.kind {
            OpenKind::Parabola => -self.x.y / (2.0 * self.y.y),
            OpenKind::Hyperbola => (-self.y.y / self.x.y).atanh(),
        };
        let [a, b] = self.range;
        (turn > a.min(b) && turn < a.max(b)).then_some(turn)
    }

    pub(super) fn y_extents(self) -> [f64; 4] {
        let [a, b] = self.endpoints.map(|point| point.y);
        let turn = self.vertical_turn().map_or(a, |turn| self.at(turn).y);
        [a, b, turn, turn]
    }

    pub(super) fn crossings(self, y: f64) -> SmallVec<[f64; 2]> {
        let [start, end] = self.range;
        let [a, b] = self.endpoints.map(|point| point.y);
        let mut intervals = SmallVec::<[_; 2]>::new();
        if let Some(turn) = self.vertical_turn() {
            let middle = self.at(turn).y;
            intervals.extend([(start, turn, a, middle), (turn, end, middle, b)]);
        } else {
            intervals.push((start, end, a, b));
        }
        let offset = y - self.origin.y;
        let roots = match self.kind {
            OpenKind::Parabola => quadratic_roots(self.y.y, self.x.y, -offset),
            // Substitute q = tanh(t/2) into the horizontal section.
            OpenKind::Hyperbola => {
                quadratic_roots(self.x.y + offset, 2.0 * self.y.y, self.x.y - offset)
                    .into_iter()
                    .filter(|q| q.abs() < 1.0)
                    .map(|q| 2.0 * q.atanh())
                    .collect()
            }
        };
        // Each interval is monotone in y. Use the same endpoint parity
        // rule as line and circle crossings to handle a tangent scanline.
        intervals
            .into_iter()
            .filter(|&(_, _, a, b)| (a > y) != (b > y))
            .map(|(mut start, mut end, start_y, _)| {
                let range = start.min(end)..=start.max(end);
                if let Some(&parameter) =
                    roots.iter().find(|&&parameter| range.contains(&parameter))
                {
                    return self.at(parameter).x;
                }
                // Canonical joint coordinates can differ slightly from the
                // analytic endpoints after solving. Bisect to that joint.
                for _ in 0..52 {
                    let middle = (start + end) / 2.0;
                    if (self.at(middle).y > y) == (start_y > y) {
                        start = middle;
                    } else {
                        end = middle;
                    }
                }
                self.at((start + end) / 2.0).x
            })
            .collect()
    }

    fn covers(self, point: Position, tolerance: f64) -> bool {
        if self
            .endpoints
            .iter()
            .any(|&end| point.minus(end).norm() <= tolerance)
        {
            return true;
        }
        let local = self.local(point);
        if matches!(self.kind, OpenKind::Hyperbola) && local.x <= 0.0 {
            return false;
        }
        let [a, b] = self.range;
        (a.min(b)..=a.max(b)).contains(&self.parameter(local))
    }

    fn is_near(self, point: Position, tolerance: f64) -> bool {
        if self
            .endpoints
            .iter()
            .any(|&end| point.minus(end).norm() <= tolerance)
        {
            return true;
        }
        let [a, b] = self.range;
        let mut t = self.parameter(self.local(point)).clamp(a.min(b), a.max(b));
        for _ in 0..5 {
            let position = self.at(t);
            let offset = position.minus(point);
            if offset.norm() <= tolerance {
                return true;
            }
            let (tangent, acceleration) = match self.kind {
                OpenKind::Parabola => (self.x.plus(self.y.scaled(2.0 * t)), self.y.scaled(2.0)),
                OpenKind::Hyperbola => (
                    self.x.scaled(t.sinh()).plus(self.y.scaled(t.cosh())),
                    position.minus(self.origin),
                ),
            };
            let derivative = tangent.dot(tangent) + offset.dot(acceleration);
            if derivative <= 0.0 {
                break;
            }
            t = (t - offset.dot(tangent) / derivative).clamp(a.min(b), a.max(b));
        }
        false
    }

    pub(super) fn touches(
        self,
        target: Conic,
        controls: [(Position, f64); 3],
        tolerance: f64,
        unexpected: impl Fn(Position) -> bool,
    ) -> bool {
        RationalQuad(controls).touches(target, tolerance, unexpected, |point| {
            self.is_near(point, tolerance)
        })
    }

    pub(super) fn touches_segment(
        self,
        a: Position,
        b: Position,
        tolerance: f64,
        unexpected: impl Fn(Position) -> bool,
    ) -> bool {
        RationalQuad([(a, 1.0), (a.midpoint(b), 1.0), (b, 1.0)]).touches(
            Conic::Open(self),
            tolerance,
            unexpected,
            |point| super::distance_to_segment(point, a, b) <= tolerance,
        )
    }
}

fn quadratic_roots(a: f64, b: f64, c: f64) -> SmallVec<[f64; 2]> {
    if a == 0.0 {
        return if b == 0.0 {
            SmallVec::new()
        } else {
            SmallVec::from_slice(&[-c / b])
        };
    }
    let scale = a.abs().max(b.abs()).max(c.abs());
    let (a, b, c) = (a / scale, b / scale, c / scale);
    let discriminant = b.mul_add(b, -4.0 * a * c);
    if discriminant < 0.0 {
        return SmallVec::new();
    }
    let root = -0.5 * (b + discriminant.sqrt().copysign(b));
    if root == 0.0 {
        SmallVec::from_slice(&[0.0])
    } else {
        SmallVec::from_slice(&[root / a, c / root])
    }
}

impl Conic {
    fn local(self, point: Position) -> Position {
        match self {
            Self::Ellipse(ellipse) => ellipse.local(point.minus(ellipse.center)),
            Self::Open(conic) => conic.local(point),
        }
    }

    fn covers(self, point: Position, tolerance: f64) -> bool {
        match self {
            Self::Ellipse(ellipse) => ellipse.covers(point, tolerance),
            Self::Open(conic) => conic.covers(point, tolerance),
        }
    }

    fn is_near(self, point: Position, tolerance: f64) -> bool {
        match self {
            Self::Ellipse(ellipse) => ellipse.is_near(point, tolerance),
            Self::Open(conic) => conic.is_near(point, tolerance),
        }
    }

    fn samples(self) -> [Position; 3] {
        match self {
            Self::Ellipse(ellipse) => [
                ellipse.endpoints[0],
                ellipse.at(ellipse.start + ellipse.sweep / 2.0),
                ellipse.endpoints[1],
            ],
            Self::Open(curve) => [
                curve.endpoints[0],
                curve.at((curve.range[0] + curve.range[1]) / 2.0),
                curve.endpoints[1],
            ],
        }
    }

    fn implicit(self, u: [f64; 3], v: [f64; 3], w: [f64; 3]) -> [f64; 5] {
        fn product(a: [f64; 3], b: [f64; 3]) -> [f64; 5] {
            let mut result = [0.0; 5];
            for (i, a) in a.into_iter().enumerate() {
                for (j, b) in b.into_iter().enumerate() {
                    result[i + j] += a * b;
                }
            }
            result
        }
        let mut result = product(u, u);
        match self {
            Self::Ellipse(_) => {
                for ((term, y), w) in result.iter_mut().zip(product(v, v)).zip(product(w, w)) {
                    *term += y - w;
                }
            }
            Self::Open(OpenConic {
                kind: OpenKind::Parabola,
                ..
            }) => {
                for (term, y) in result.iter_mut().zip(product(v, w)) {
                    *term -= y;
                }
            }
            Self::Open(OpenConic {
                kind: OpenKind::Hyperbola,
                ..
            }) => {
                for ((term, y), w) in result.iter_mut().zip(product(v, v)).zip(product(w, w)) {
                    *term -= y + w;
                }
            }
        }
        result
    }
}

#[derive(Clone, Copy)]
struct RationalQuad([(Position, f64); 3]);

impl RationalQuad {
    fn at(self, q: f64) -> Position {
        let t = (q + 1.0) / 2.0;
        let bezier = [(1.0 - t).powi(2), 2.0 * t * (1.0 - t), t * t];
        let coefficients = [0, 1, 2].map(|i| self.0[i].1 * bezier[i]);
        let sum: f64 = coefficients.into_iter().sum();
        let anchor = self.0[0].0;
        let offset = |i: usize| self.0[i].0.minus(anchor).scaled(coefficients[i] / sum);
        anchor.plus(offset(1)).plus(offset(2))
    }

    fn touches(
        self,
        target: Conic,
        tolerance: f64,
        unexpected: impl Fn(Position) -> bool,
        source_near: impl Fn(Position) -> bool,
    ) -> bool {
        let scale = self.0.iter().map(|(_, weight)| *weight).fold(0.0, f64::max);
        let weights = self.0.map(|(_, weight)| weight / scale);
        let weighted = self
            .0
            .map(|(point, weight)| target.local(point).scaled(weight / scale));
        // Convert homogeneous Bernstein controls from [0,1] to power
        // coefficients on [-1,1], the interval used by root isolation.
        let power = |[a, b, c]: [f64; 3]| {
            [
                (a + 2.0 * b + c) / 4.0,
                (c - a) / 2.0,
                (a - 2.0 * b + c) / 4.0,
            ]
        };
        let w = power(weights);
        let implicit = target.implicit(
            power(weighted.map(|p| p.x)),
            power(weighted.map(|p| p.y)),
            w,
        );
        if implicit
            .iter()
            .all(|value| value.abs() <= 64.0 * f64::EPSILON)
        {
            // Identical supports may have disjoint trims or opposite
            // hyperbola branches. Check the finite spans in both directions.
            return [-1.0, 0.0, 1.0].into_iter().any(|q| {
                let point = self.at(q);
                unexpected(point) && target.covers(point, tolerance)
            }) || target
                .samples()
                .into_iter()
                .any(|point| unexpected(point) && source_near(point));
        }
        if polynomial_roots(&implicit).into_iter().any(|q| {
            let point = self.at(q);
            unexpected(point) && target.covers(point, tolerance)
        }) {
            return true;
        }

        // Near tangencies may have no exact intersection after solving.
        // Test extrema of the rational implicit equation P(q)/W(q)².
        let mut derivative = [0.0; 6];
        for (i, p) in implicit.into_iter().enumerate() {
            for (j, w) in w.into_iter().enumerate() {
                if i + j != 0 {
                    derivative[i + j - 1] += (i as f64 - 2.0 * j as f64) * p * w;
                }
            }
        }
        polynomial_roots(&derivative)
            .into_iter()
            .chain([-1.0, 1.0])
            .any(|q| {
                let point = self.at(q);
                unexpected(point) && target.is_near(point, tolerance)
            })
            || target
                .samples()
                .into_iter()
                .any(|point| unexpected(point) && source_near(point))
    }
}
