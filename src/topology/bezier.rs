//! Clipping and contact tests on positive weighted Bézier spans.
use super::conics::Conic;
use super::polynomial::{
    Polynomial, bernstein_power, evaluate, polynomial_roots, product, rational_derivative,
};
use crate::{Bounds, Position};
use smallvec::SmallVec;

pub(super) struct Spline {
    pieces: Vec<Bezier>,
    endpoints: [Position; 2],
    closed: bool,
}

impl Spline {
    pub(super) fn new(
        mut spans: Vec<Vec<(Position, f64)>>,
        endpoints: [Position; 2],
        reversed: bool,
        closed: bool,
    ) -> Self {
        if reversed {
            spans.reverse();
            for span in &mut spans {
                span.reverse();
            }
        }
        Self {
            pieces: spans.into_iter().map(Bezier::new).collect(),
            endpoints,
            closed,
        }
    }

    pub(super) fn rotated(self, angle: f64) -> Self {
        Self {
            pieces: self
                .pieces
                .into_iter()
                .map(|piece| {
                    Bezier::new(
                        piece
                            .hull
                            .controls
                            .into_iter()
                            .map(|(point, weight)| (point.rotated(angle), weight)),
                    )
                })
                .collect(),
            endpoints: self.endpoints.map(|point| point.rotated(angle)),
            closed: self.closed,
        }
    }

    pub(super) fn size(&self) -> f64 {
        let mut bounds = Bounds {
            min: self.endpoints[0],
            max: self.endpoints[0],
        };
        for piece in &self.pieces {
            bounds.min.x = bounds.min.x.min(piece.hull.bounds.min.x);
            bounds.min.y = bounds.min.y.min(piece.hull.bounds.min.y);
            bounds.max.x = bounds.max.x.max(piece.hull.bounds.max.x);
            bounds.max.y = bounds.max.y.max(piece.hull.bounds.max.y);
        }
        let extent = bounds.max.minus(bounds.min);
        extent.x.max(extent.y)
    }

    pub(super) fn y_extents(&self) -> [f64; 4] {
        let [a, b] = self.endpoints.map(|point| point.y);
        let (low, high) = self
            .pieces
            .iter()
            .flat_map(|piece| piece.cuts.iter().map(|(_, y)| *y))
            .fold((a.min(b), a.max(b)), |(low, high), y| {
                (low.min(y), high.max(y))
            });
        [a, b, low, high]
    }

    pub(super) fn crossings(&self, y: f64) -> SmallVec<[f64; 2]> {
        let mut crossings = SmallVec::new();
        for (index, piece) in self.pieces.iter().enumerate() {
            let ends = [
                if index == 0 {
                    self.endpoints[0].y
                } else {
                    piece.hull.start().y
                },
                if index + 1 == self.pieces.len() {
                    self.endpoints[1].y
                } else {
                    piece.hull.end().y
                },
            ];
            piece.crossings(y, ends, &mut crossings);
        }
        crossings
    }

    pub(super) fn boundary_intervals(&self, y: f64) -> impl Iterator<Item = [f64; 2]> + '_ {
        self.pieces.iter().filter_map(move |piece| {
            if piece.hull.bounds.min.y != y || piece.hull.bounds.max.y != y {
                return None;
            }
            let [a, b] = [piece.hull.start().x, piece.hull.end().x];
            let derivative = rational_derivative(&piece.x, &piece.w, 1.0);
            Some(
                polynomial_roots(&derivative)
                    .into_iter()
                    .map(|t| piece.at(t).x)
                    .fold([a.min(b), a.max(b)], |[min, max], x| {
                        [min.min(x), max.max(x)]
                    }),
            )
        })
    }

    pub(super) fn touches_segment(
        &self,
        a: Position,
        b: Position,
        tolerance: f64,
        unexpected: impl Fn(Position) -> bool,
    ) -> bool {
        self.pieces
            .iter()
            .any(|piece| piece.touches_segment(a, b, tolerance, &unexpected))
    }

    pub(super) fn touches_conic(
        &self,
        conic: Conic,
        tolerance: f64,
        unexpected: impl Fn(Position) -> bool,
    ) -> bool {
        self.pieces
            .iter()
            .any(|piece| piece.touches_conic(conic, tolerance, &unexpected))
    }

    pub(super) fn touches_spline(
        &self,
        other: &Self,
        tolerance: f64,
        unexpected: impl Fn(Position) -> bool,
    ) -> bool {
        let mut budget = 16_384;
        self.pieces.iter().any(|a| {
            other.pieces.iter().any(|b| {
                a.hull
                    .touches(&b.hull, tolerance, &unexpected, 48, &mut budget)
            })
        })
    }

    pub(super) fn invalid_boundary(&self) -> bool {
        let tolerance = 1e-8 * self.size();
        let mut budget = 16_384;
        self.pieces.is_empty()
            || self.pieces.iter().enumerate().any(|(i, piece)| {
                let seam = (self.closed && self.pieces.len() == 1).then_some(self.endpoints[0]);
                if piece.hull.self_touches(tolerance, seam, 48, &mut budget) {
                    return true;
                }
                if let Some(next) = self.pieces.get(i + 1)
                    && piece.hull.end().minus(next.hull.start()).norm() > tolerance
                {
                    return true;
                }
                self.pieces
                    .iter()
                    .enumerate()
                    .skip(i + 1)
                    .any(|(j, other)| {
                        let adjacent = (j == i + 1).then_some(piece.hull.end());
                        let seam = (self.closed && i == 0 && j + 1 == self.pieces.len())
                            .then_some(self.endpoints[0]);
                        let unexpected = |point: Position| {
                            [adjacent, seam]
                                .into_iter()
                                .flatten()
                                .all(|joint| point.minus(joint).norm() > tolerance)
                        };
                        piece
                            .hull
                            .touches(&other.hull, tolerance, &unexpected, 48, &mut budget)
                    })
            })
    }
}

struct Bezier {
    hull: Hull,
    x: Polynomial,
    y: Polynomial,
    w: Polynomial,
    cuts: SmallVec<[(f64, f64); 4]>,
}

impl Bezier {
    fn new(controls: impl IntoIterator<Item = (Position, f64)>) -> Self {
        let mut controls: Vec<_> = controls.into_iter().collect();
        let scale = controls.iter().map(|(_, w)| *w).fold(0.0, f64::max);
        for (_, w) in &mut controls {
            *w /= scale;
        }
        let hull = Hull::new(controls);
        let anchor = hull.start();
        let x = bernstein_power(
            hull.controls
                .iter()
                .map(|(point, w)| (point.x - anchor.x) * w),
        );
        let y = bernstein_power(
            hull.controls
                .iter()
                .map(|(point, w)| (point.y - anchor.y) * w),
        );
        let w = bernstein_power(hull.controls.iter().map(|(_, w)| *w));
        let mut piece = Self {
            hull,
            x,
            y,
            w,
            cuts: SmallVec::new(),
        };
        let derivative = rational_derivative(&piece.y, &piece.w, 1.0);
        piece.cuts = std::iter::once((-1.0, piece.hull.start().y))
            .chain(
                polynomial_roots(&derivative)
                    .into_iter()
                    .filter(|&t| t > -1.0 && t < 1.0)
                    .map(|t| (t, piece.at(t).y)),
            )
            .chain([(1.0, piece.hull.end().y)])
            .collect();
        piece
    }

    fn at(&self, t: f64) -> Position {
        let w = evaluate(&self.w, t);
        self.hull.start().plus(Position::new(
            evaluate(&self.x, t) / w,
            evaluate(&self.y, t) / w,
        ))
    }

    fn crossings(&self, y: f64, [first, last]: [f64; 2], output: &mut SmallVec<[f64; 2]>) {
        let offset = y - self.hull.start().y;
        let implicit: Polynomial = self
            .y
            .iter()
            .zip(&self.w)
            .map(|(&a, &b)| a - offset * b)
            .collect();
        if implicit.iter().all(|term| *term == 0.0) {
            return;
        }
        let roots = polynomial_roots(&implicit);
        for pair in self.cuts.windows(2) {
            let [(mut start, a), (mut end, b)] = [pair[0], pair[1]];
            let a = if start == -1.0 { first } else { a };
            let b = if end == 1.0 { last } else { b };
            if (a > y) == (b > y) {
                continue;
            }
            if let Some(&root) = roots.iter().find(|&&root| root >= start && root <= end) {
                output.push(self.at(root).x);
                continue;
            }
            // A typed shared endpoint can differ slightly from its evaluated
            // position. Match the profile's half-open endpoint convention.
            for _ in 0..52 {
                let middle = (start + end) / 2.0;
                if (self.at(middle).y > y) == (a > y) {
                    start = middle;
                } else {
                    end = middle;
                }
            }
            output.push(self.at((start + end) / 2.0).x);
        }
    }

    fn is_near(&self, point: Position, tolerance: f64) -> bool {
        if !bounds_touch(
            self.hull.bounds,
            Bounds {
                min: point,
                max: point,
            },
            tolerance,
        ) {
            return false;
        }
        let delta = self.hull.start().minus(point);
        let x: Polynomial = self
            .x
            .iter()
            .zip(&self.w)
            .map(|(&x, &w)| x + w * delta.x)
            .collect();
        let y: Polynomial = self
            .y
            .iter()
            .zip(&self.w)
            .map(|(&y, &w)| y + w * delta.y)
            .collect();
        let mut distance = product(&x, &x);
        for (term, add) in distance.iter_mut().zip(product(&y, &y)) {
            *term += add;
        }
        polynomial_roots(&rational_derivative(&distance, &self.w, 2.0))
            .into_iter()
            .chain([-1.0, 1.0])
            .any(|t| point.minus(self.at(t)).norm() <= tolerance)
    }

    fn touches_segment(
        &self,
        a: Position,
        b: Position,
        tolerance: f64,
        unexpected: &impl Fn(Position) -> bool,
    ) -> bool {
        let bounds = Hull::new(vec![(a, 1.0), (b, 1.0)]).bounds;
        if !bounds_touch(bounds, self.hull.bounds, tolerance) {
            return false;
        }
        let direction = b.minus(a).unit();
        let offset = direction.cross(self.hull.start().minus(a));
        let distance: Polynomial = self
            .x
            .iter()
            .zip(&self.y)
            .zip(&self.w)
            .map(|((&x, &y), &w)| direction.cross(Position::new(x, y)) + offset * w)
            .collect();
        polynomial_roots(&distance)
            .into_iter()
            .chain(polynomial_roots(&rational_derivative(
                &distance, &self.w, 1.0,
            )))
            .chain([-1.0, 0.0, 1.0])
            .any(|t| {
                let p = self.at(t);
                unexpected(p) && segment_distance(p, a, b) <= tolerance
            })
            || [a, b]
                .into_iter()
                .any(|p| unexpected(p) && self.is_near(p, tolerance))
    }

    fn touches_conic(
        &self,
        target: Conic,
        tolerance: f64,
        unexpected: &impl Fn(Position) -> bool,
    ) -> bool {
        let u = bernstein_power(
            self.hull
                .controls
                .iter()
                .map(|&(p, w)| target.local(p).x * w),
        );
        let v = bernstein_power(
            self.hull
                .controls
                .iter()
                .map(|&(p, w)| target.local(p).y * w),
        );
        let implicit = target.implicit(&u, &v, &self.w);
        if implicit
            .iter()
            .all(|value| value.abs() <= 64.0 * f64::EPSILON)
        {
            // A rational spline can describe a conic exactly. Check overlap
            // in both directions without treating disjoint trims as a loop.
            return [-1.0, 0.0, 1.0].into_iter().any(|t| {
                let point = self.at(t);
                unexpected(point) && target.covers(point, tolerance)
            }) || target
                .samples()
                .into_iter()
                .any(|p| unexpected(p) && self.is_near(p, tolerance));
        }
        if polynomial_roots(&implicit).into_iter().any(|t| {
            let point = self.at(t);
            unexpected(point) && target.covers(point, tolerance)
        }) {
            return true;
        }
        polynomial_roots(&rational_derivative(&implicit, &self.w, 2.0))
            .into_iter()
            .chain([-1.0, 1.0])
            .any(|t| {
                let point = self.at(t);
                unexpected(point) && target.is_near(point, tolerance)
            })
            || target
                .samples()
                .into_iter()
                .any(|point| unexpected(point) && self.is_near(point, tolerance))
    }
}

struct Hull {
    controls: Vec<(Position, f64)>,
    bounds: Bounds,
}

impl Hull {
    fn new(controls: Vec<(Position, f64)>) -> Self {
        let first = controls[0].0;
        let mut bounds = Bounds {
            min: first,
            max: first,
        };
        for &(point, _) in &controls[1..] {
            bounds.min.x = bounds.min.x.min(point.x);
            bounds.min.y = bounds.min.y.min(point.y);
            bounds.max.x = bounds.max.x.max(point.x);
            bounds.max.y = bounds.max.y.max(point.y);
        }
        Self { controls, bounds }
    }

    fn start(&self) -> Position {
        self.controls[0].0
    }

    fn end(&self) -> Position {
        self.controls[self.controls.len() - 1].0
    }

    fn flatness(&self) -> f64 {
        self.controls
            .iter()
            .map(|&(point, _)| segment_distance(point, self.start(), self.end()))
            .fold(0.0, f64::max)
    }

    fn split(&self) -> (Self, Self) {
        let mut work = self.controls.clone();
        let mut left = Vec::with_capacity(work.len());
        let mut right = Vec::with_capacity(work.len());
        for end in (0..work.len()).rev() {
            left.push(work[0]);
            right.push(work[end]);
            for i in 0..end {
                let ((a, w), (b, v)) = (work[i], work[i + 1]);
                let sum = w + v;
                work[i] = (a.plus(b.minus(a).scaled(v / sum)), sum * 0.5);
            }
        }
        right.reverse();
        (Self::new(left), Self::new(right))
    }

    fn self_touches(
        &self,
        tolerance: f64,
        seam: Option<Position>,
        depth: usize,
        budget: &mut usize,
    ) -> bool {
        let direction = self.end().minus(self.start());
        if direction.norm() > 0.0
            && self
                .controls
                .windows(2)
                .all(|pair| pair[1].0.minus(pair[0].0).dot(direction) >= 0.0)
        {
            // Positive weights and monotone control projections make the
            // curve injective in its chord direction.
            return false;
        }
        if *budget == 0 || depth == 0 {
            return true;
        }
        let (left, right) = self.split();
        let join = left.end();
        left.touches(
            &right,
            tolerance,
            &|p| {
                p.minus(join).norm() > tolerance
                    && seam.is_none_or(|point| p.minus(point).norm() > tolerance)
            },
            depth - 1,
            budget,
        ) || left.self_touches(tolerance, None, depth - 1, budget)
            || right.self_touches(tolerance, None, depth - 1, budget)
    }

    fn touches(
        &self,
        other: &Self,
        tolerance: f64,
        unexpected: &impl Fn(Position) -> bool,
        depth: usize,
        budget: &mut usize,
    ) -> bool {
        if !bounds_touch(self.bounds, other.bounds, tolerance) {
            return false;
        }
        if *budget == 0 || depth == 0 {
            // An unresolved hull overlap must not become a material profile.
            return true;
        }
        *budget -= 1;
        let a = self.flatness();
        let b = other.flatness();
        let bound = tolerance / 8.0;
        if a <= bound && b <= bound {
            return chords_touch(
                [self.start(), self.end()],
                [other.start(), other.end()],
                tolerance + a + b,
                unexpected,
            );
        }
        if a >= b {
            let (left, right) = self.split();
            left.touches(other, tolerance, unexpected, depth - 1, budget)
                || right.touches(other, tolerance, unexpected, depth - 1, budget)
        } else {
            let (left, right) = other.split();
            self.touches(&left, tolerance, unexpected, depth - 1, budget)
                || self.touches(&right, tolerance, unexpected, depth - 1, budget)
        }
    }
}

fn bounds_touch(a: Bounds, b: Bounds, tolerance: f64) -> bool {
    a.max.x + tolerance >= b.min.x
        && b.max.x + tolerance >= a.min.x
        && a.max.y + tolerance >= b.min.y
        && b.max.y + tolerance >= a.min.y
}

fn segment_distance(point: Position, a: Position, b: Position) -> f64 {
    if a == b {
        point.minus(a).norm()
    } else {
        super::distance_to_segment(point, a, b)
    }
}

fn chords_touch(
    [a, b]: [Position; 2],
    [c, d]: [Position; 2],
    tolerance: f64,
    unexpected: &impl Fn(Position) -> bool,
) -> bool {
    let first = b.minus(a);
    let second = d.minus(c);
    let determinant = first.cross(second);
    if determinant != 0.0 {
        let delta = c.minus(a);
        let t = delta.cross(second) / determinant;
        let s = delta.cross(first) / determinant;
        if (0.0..=1.0).contains(&t)
            && (0.0..=1.0).contains(&s)
            && unexpected(a.plus(first.scaled(t)))
        {
            return true;
        }
    }
    [a, b, a.midpoint(b)]
        .into_iter()
        .any(|point| unexpected(point) && segment_distance(point, c, d) <= tolerance)
        || [c, d, c.midpoint(d)]
            .into_iter()
            .any(|point| unexpected(point) && segment_distance(point, a, b) <= tolerance)
}
