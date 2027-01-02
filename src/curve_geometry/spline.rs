//! Homogeneous evaluation, knot insertion, and bounded Bézier spans.
use super::*;
use smallvec::{Array, SmallVec};
use std::borrow::Cow;
use std::ops::{Add, Mul, Sub};

type ControlRow = SmallVec<[Weighted; MAX_SKETCH_SPLINE_DEGREE + 1]>;
// The squared-distance derivative numerator has degree 3p - 1.
const ROOT_COEFFICIENTS: usize = 3 * MAX_SKETCH_SPLINE_DEGREE;
type RootRow = SmallVec<[f64; ROOT_COEFFICIENTS]>;

const BINOMIALS: [[f64; ROOT_COEFFICIENTS]; ROOT_COEFFICIENTS] = {
    let mut rows = [[0.0; ROOT_COEFFICIENTS]; ROOT_COEFFICIENTS];
    rows[0][0] = 1.0;
    let mut degree = 1;
    while degree < ROOT_COEFFICIENTS {
        rows[degree][0] = 1.0;
        let mut index = 1;
        while index <= degree {
            rows[degree][index] = rows[degree - 1][index - 1] + rows[degree - 1][index];
            index += 1;
        }
        degree += 1;
    }
    rows
};

#[derive(Clone, Copy)]
struct Weighted {
    xy: Position,
    w: f64,
}

impl Weighted {
    fn new(point: Position, weight: f64) -> Self {
        Self {
            xy: point.scaled(weight),
            w: weight,
        }
    }

    fn point(self) -> Position {
        Position::new(self.xy.x / self.w, self.xy.y / self.w)
    }
}

impl Add for Weighted {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self {
            xy: self.xy.plus(rhs.xy),
            w: self.w + rhs.w,
        }
    }
}

impl Sub for Weighted {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self {
            xy: self.xy.minus(rhs.xy),
            w: self.w - rhs.w,
        }
    }
}

impl Mul<f64> for Weighted {
    type Output = Self;
    fn mul(self, rhs: f64) -> Self {
        Self {
            xy: self.xy.scaled(rhs),
            w: self.w * rhs,
        }
    }
}

#[derive(Clone)]
struct Span {
    domain: [f64; 2],
    points: ControlRow,
}

impl Span {
    fn split(&self, t: f64) -> (Self, Self) {
        let [first, second] = subdivide(self.points.clone(), |a, b| a * (1.0 - t) + b * t);
        let [start, end] = self.domain;
        let mid = start + (end - start) * t;
        (
            Self {
                domain: [start, mid],
                points: first,
            },
            Self {
                domain: [mid, end],
                points: second,
            },
        )
    }

    fn clipped(self, [start, end]: [f64; 2]) -> Option<Self> {
        let [a, b] = self.domain;
        if a >= end || b <= start {
            return None;
        }
        let span = if start > a {
            self.split((start - a) / (b - a)).1
        } else {
            self
        };
        let [a, b] = span.domain;
        Some(if end < b {
            span.split((end - a) / (b - a)).0
        } else {
            span
        })
    }

    fn eval(&self, t: f64) -> Position {
        bernstein(&self.points, t).point()
    }

    fn speed(&self, t: f64, differences: &[Weighted]) -> f64 {
        let point = bernstein(&self.points, t);
        let derivative = bernstein(differences, t);
        (derivative.xy.minus(point.point().scaled(derivative.w))).norm() / point.w
    }

    fn closest_parameters(&self, target: Position) -> Vec<f64> {
        // In homogeneous coordinates the derivative of squared distance
        // has numerator (X-pW)·((X-pW)'W-(X-pW)W').
        let mut x = Vec::with_capacity(self.points.len());
        let mut y = Vec::with_capacity(self.points.len());
        let mut w = Vec::with_capacity(self.points.len());
        for point in &self.points {
            let offset = point.xy.minus(target.scaled(point.w));
            x.push(offset.x);
            y.push(offset.y);
            w.push(point.w);
        }
        let derivative = |values: &[f64]| -> Vec<f64> {
            values
                .windows(2)
                .map(|pair| (pair[1] - pair[0]) * (values.len() - 1) as f64)
                .collect()
        };
        let wd = derivative(&w);
        let term = |axis: &[f64]| {
            let first = multiply(&derivative(axis), &w);
            let second = multiply(axis, &wd);
            let difference: Vec<_> = first.iter().zip(second).map(|(a, b)| a - b).collect();
            multiply(axis, &difference)
        };
        let mut stationary = term(&x);
        for (value, second) in stationary.iter_mut().zip(term(&y)) {
            *value += second;
        }
        let max = stationary.iter().map(|x| x.abs()).fold(0.0, f64::max);
        let mut roots = vec![0.0, 1.0];
        if max > 0.0 && max.is_finite() {
            stationary.iter_mut().for_each(|value| *value /= max);
            isolate_roots(&stationary, 0.0, 1.0, 0, &mut roots);
        }
        roots
    }

    fn extrema(&self, x: bool) -> Vec<f64> {
        let axis: Vec<_> = self
            .points
            .iter()
            .map(|p| if x { p.xy.x } else { p.xy.y })
            .collect();
        let weights: Vec<_> = self.points.iter().map(|p| p.w).collect();
        let derivative =
            |values: &[f64]| -> Vec<f64> { values.windows(2).map(|w| w[1] - w[0]).collect() };
        let first = multiply(&derivative(&axis), &weights);
        let second = multiply(&axis, &derivative(&weights));
        let stationary: Vec<_> = first.iter().zip(second).map(|(a, b)| a - b).collect();
        let mut roots = vec![0.0, 1.0];
        isolate_roots(&stationary, 0.0, 1.0, 0, &mut roots);
        roots
    }

    fn flatness(&self) -> f64 {
        let a = self.points[0].point();
        let edge = self.points.last().unwrap().point().minus(a);
        let scale = edge.dot(edge);
        self.points
            .iter()
            .map(|point| {
                let delta = point.point().minus(a);
                let location = if scale > 0.0 {
                    (edge.dot(delta) / scale).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                delta.minus(edge.scaled(location)).norm()
            })
            .fold(0.0, f64::max)
    }
}

fn binomial(n: usize, k: usize) -> f64 {
    (1..=k.min(n - k)).fold(1.0, |value, i| value * (n + 1 - i) as f64 / i as f64)
}

fn binomial_row(degree: usize) -> Cow<'static, [f64]> {
    if let Some(row) = BINOMIALS.get(degree) {
        Cow::Borrowed(&row[..=degree])
    } else {
        Cow::Owned((0..=degree).map(|k| binomial(degree, k)).collect())
    }
}

fn multiply(a: &[f64], b: &[f64]) -> Vec<f64> {
    let n = a.len() - 1;
    let m = b.len() - 1;
    let left = binomial_row(n);
    let right = binomial_row(m);
    let total = binomial_row(n + m);
    let mut product = vec![0.0; n + m + 1];
    for (i, (&x, &choose_left)) in a.iter().zip(left.iter()).enumerate() {
        for (j, (&y, &choose_right)) in b.iter().zip(right.iter()).enumerate() {
            product[i + j] += x * y * choose_left * choose_right / total[i + j];
        }
    }
    product
}

fn isolate_roots(values: &[f64], a: f64, b: f64, depth: usize, roots: &mut Vec<f64>) {
    if values[0] == 0.0 {
        roots.push(a);
    }
    if *values.last().unwrap() == 0.0 {
        roots.push(b);
    }
    let positive = values.iter().any(|&value| value > 0.0);
    let negative = values.iter().any(|&value| value < 0.0);
    if !positive || !negative {
        return;
    }
    let midpoint = (a + b) / 2.0;
    if b - a <= 1e-12 || depth == 48 {
        roots.push(midpoint);
        return;
    }
    let [left, right] = subdivide(RootRow::from_slice(values), |a, b| (a + b) * 0.5);
    isolate_roots(&left, a, midpoint, depth + 1, roots);
    isolate_roots(&right, midpoint, b, depth + 1, roots);
}

fn subdivide<A: Array>(
    mut work: SmallVec<A>,
    blend: impl Fn(A::Item, A::Item) -> A::Item,
) -> [SmallVec<A>; 2]
where
    A::Item: Copy,
{
    let mut left = SmallVec::with_capacity(work.len());
    let mut right = SmallVec::with_capacity(work.len());
    let work = work.as_mut_slice();
    for width in (0..work.len()).rev() {
        left.push(work[0]);
        right.push(work[width]);
        for i in 0..width {
            work[i] = blend(work[i], work[i + 1]);
        }
    }
    right.reverse();
    [left, right]
}

fn bernstein(values: &[Weighted], t: f64) -> Weighted {
    let mut work = ControlRow::from_slice(values);
    let row = work.as_mut_slice();
    for width in (1..row.len()).rev() {
        for i in 0..width {
            row[i] = row[i] * (1.0 - t) + row[i + 1] * t;
        }
    }
    row[0]
}

pub(crate) struct Spline<'a> {
    pub(crate) degree: usize,
    pub(crate) controls: &'a [Position],
    pub(crate) weights: &'a [f64],
    pub(crate) knots: &'a [f64],
}

fn parameter_roundoff(t: f64, a: f64, b: f64) -> f64 {
    32.0 * f64::EPSILON * t.abs().max(a.abs()).max(b.abs()).max((b - a).abs())
}

/// A clamped spline with coincident controls has equally close candidates
/// at each nonempty knot span's endpoints.
pub(crate) fn collapsed_spline_is_ambiguous(knots: &[f64]) -> bool {
    let mut spans = knots.windows(2).filter(|span| span[0] < span[1]);
    let first = spans.clone().next().expect("nonempty spline domain");
    let start = first[0];
    let best_error = parameter_roundoff(start, start, first[1]);
    spans.any(|span| {
        let (a, b) = (span[0], span[1]);
        [a, b]
            .into_iter()
            .any(|t| (t - start).abs() > best_error + parameter_roundoff(t, a, b))
    })
}

impl Spline<'_> {
    pub(crate) fn domain(&self) -> [f64; 2] {
        [self.knots[self.degree], self.knots[self.controls.len()]]
    }

    fn homogeneous(&self) -> impl Iterator<Item = Weighted> {
        self.controls
            .iter()
            .zip(self.weights)
            .map(|(&p, &w)| Weighted::new(p, w))
    }

    pub(crate) fn point(&self, t: f64) -> Position {
        de_boor(
            self.controls.len().min(self.weights.len()),
            |i| Weighted::new(self.controls[i], self.weights[i]),
            self.knots,
            self.degree,
            t,
            true,
        )
        .point()
    }

    pub(crate) fn derivatives(&self, t: f64, from_right: bool) -> (Position, Position) {
        let controls: ControlRow = self.homogeneous().collect();
        let p = self.degree;
        let first = differentiate(&controls, self.knots, p);
        let position = de_boor(
            controls.len(),
            |i| controls[i],
            self.knots,
            p,
            t,
            from_right,
        );
        let velocity = de_boor(
            first.len(),
            |i| first[i],
            &self.knots[1..self.knots.len() - 1],
            p - 1,
            t,
            from_right,
        );
        let velocity_vector = velocity
            .xy
            .minus(position.point().scaled(velocity.w))
            .scaled(position.w.recip());
        let second = if p > 1 {
            let derivative_knots = &self.knots[1..self.knots.len() - 1];
            let second = differentiate(&first, derivative_knots, p - 1);
            de_boor(
                second.len(),
                |i| second[i],
                &self.knots[2..self.knots.len() - 2],
                p - 2,
                t,
                from_right,
            )
        } else {
            Weighted {
                xy: Position::new(0.0, 0.0),
                w: 0.0,
            }
        };
        let acceleration = second
            .xy
            .minus(position.point().scaled(second.w))
            .minus(velocity_vector.scaled(2.0 * velocity.w))
            .scaled(position.w.recip());
        (velocity_vector, acceleration)
    }

    fn spans(&self, [start, end]: [f64; 2]) -> Vec<Span> {
        let mut points: Vec<_> = self.homogeneous().collect();
        let mut knots = self.knots.to_vec();
        let [min, max] = self.domain();
        let mut interior = Vec::new();
        for &knot in self.knots {
            if knot > min && knot < max && interior.last() != Some(&knot) {
                interior.push(knot);
            }
        }
        let degree = self.degree;
        for knot in interior {
            let left = knots.partition_point(|u| *u < knot);
            let mut right = knots.partition_point(|u| *u <= knot);
            while right - left < degree {
                let span = right - 1;
                let multiplicity = right - left;
                let mut next = Vec::with_capacity(points.len() + 1);
                next.extend_from_slice(&points[..=span - degree]);
                for i in span - degree + 1..=span - multiplicity {
                    let alpha = (knot - knots[i]) / (knots[i + degree] - knots[i]);
                    next.push(points[i - 1] * (1.0 - alpha) + points[i] * alpha);
                }
                next.extend_from_slice(&points[span - multiplicity..]);
                points = next;
                knots.insert(right, knot);
                right += 1;
            }
        }
        let mut spans: Vec<_> = (degree..points.len())
            .filter(|&i| knots[i] < knots[i + 1])
            .filter_map(|i| {
                Span {
                    domain: [knots[i], knots[i + 1]],
                    points: ControlRow::from_slice(&points[i - degree..=i]),
                }
                .clipped([start.min(end), start.max(end)])
            })
            .collect();
        if start > end {
            spans.reverse();
            for span in &mut spans {
                span.points.reverse();
                span.domain.reverse();
            }
        }
        spans
    }

    pub(crate) fn bezier_spans(&self, interval: [f64; 2]) -> Vec<Vec<(Position, f64)>> {
        self.spans(interval)
            .into_iter()
            .map(|span| {
                span.points
                    .into_iter()
                    .map(|point| (point.point(), point.w))
                    .collect()
            })
            .collect()
    }

    /// Closest point parameter and whether equally close, distinct locations
    /// in the authored domain make the answer ambiguous.
    pub(crate) fn nearest(&self, point: Position, interval: [f64; 2]) -> Option<(f64, bool)> {
        let mut candidates = Vec::new();
        for span in self.spans(interval) {
            let [a, b] = span.domain;
            for fraction in span.closest_parameters(point) {
                let t = if fraction == 0.0 {
                    a
                } else if fraction == 1.0 {
                    b
                } else {
                    a + (b - a) * fraction
                };
                let roundoff = parameter_roundoff(t, a, b);
                let isolation = if fraction == 0.0 || fraction == 1.0 {
                    0.0
                } else {
                    (a - b).abs() * 1e-11
                };
                candidates.push((
                    span.eval(fraction).minus(point).norm(),
                    t,
                    roundoff + isolation,
                ));
            }
        }
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let &(distance, best, best_error) = candidates.first()?;
        let tolerance = self
            .controls
            .iter()
            .map(|p| p.minus(point).norm())
            .fold(0.0, f64::max)
            * 1e-9;
        let ambiguous = candidates
            .iter()
            .skip(1)
            .take_while(|(d, _, _)| *d - distance <= tolerance)
            .any(|(_, t, error)| (t - best).abs() > best_error + error);
        distance.is_finite().then_some((best, ambiguous))
    }

    pub(crate) fn contact_direction(
        &self,
        point: Position,
        interval: [f64; 2],
        winding: f64,
    ) -> Option<Position> {
        let (t, false) = self.nearest(point, interval)? else {
            return None;
        };
        let lo = interval[0].min(interval[1]);
        let hi = interval[0].max(interval[1]);
        let [a, b] = self.domain();
        let roundoff = |value: f64| {
            let spacing = self
                .knots
                .iter()
                .map(|&knot| (knot - value).abs())
                .filter(|&distance| distance > 0.0)
                .fold(f64::INFINITY, f64::min);
            (64.0 * f64::EPSILON * value.abs().max(b - a)).min(0.25 * spacing)
        };
        let unit = |direction: Position| {
            let speed = direction.norm();
            (speed > 0.0 && speed.is_finite()).then(|| direction.unit())
        };
        let tangent = if (t - lo).abs() <= roundoff(lo) {
            unit(self.derivatives(lo, true).0)?
        } else if (t - hi).abs() <= roundoff(hi) {
            unit(self.derivatives(hi, false).0)?
        } else if let Some(&knot) = self
            .knots
            .iter()
            .find(|&&knot| knot > lo && knot < hi && (t - knot).abs() <= roundoff(knot))
        {
            let left = unit(self.derivatives(knot, false).0)?;
            let right = unit(self.derivatives(knot, true).0)?;
            if left.minus(right).norm() > 1e-7 {
                return None;
            }
            right
        } else {
            unit(self.derivatives(t, winding > 0.0).0)?
        };
        Some(tangent.scaled(winding))
    }

    pub(crate) fn bounds(&self, interval: [f64; 2], mut bounds: Bounds) -> Bounds {
        for span in self.spans(interval) {
            for t in span.extrema(true).into_iter().chain(span.extrema(false)) {
                let point = span.eval(t);
                bounds.min.x = bounds.min.x.min(point.x);
                bounds.min.y = bounds.min.y.min(point.y);
                bounds.max.x = bounds.max.x.max(point.x);
                bounds.max.y = bounds.max.y.max(point.y);
            }
        }
        bounds
    }

    pub(crate) fn polyline(&self, interval: [f64; 2], tolerance: f64) -> (Vec<Position>, f64) {
        fn flatten(
            span: Span,
            tolerance: f64,
            points: &mut Vec<Position>,
            error: &mut f64,
            depth: usize,
        ) {
            let flatness = span.flatness();
            if flatness <= tolerance || depth == 16 || points.len() >= 16_384 {
                *error = error.max(flatness);
                points.push(span.points.last().unwrap().point());
                return;
            }
            let (a, b) = span.split(0.5);
            flatten(a, tolerance, points, error, depth + 1);
            flatten(b, tolerance, points, error, depth + 1);
        }
        let mut points = Vec::new();
        let mut error: f64 = 0.0;
        for span in self.spans(interval) {
            if points.is_empty() {
                points.push(span.points[0].point());
            }
            flatten(span, tolerance, &mut points, &mut error, 0);
        }
        (points, error)
    }

    pub(crate) fn length(&self, interval: [f64; 2]) -> f64 {
        self.spans(interval)
            .iter()
            .map(|span| {
                let tolerance = span
                    .points
                    .iter()
                    .zip(span.points.iter().skip(1))
                    .map(|(a, b)| a.point().minus(b.point()).norm())
                    .sum::<f64>()
                    * 1e-10;
                let differences = bezier_derivative(&span.points);
                integrate(&|t| span.speed(t, &differences), 0.0, 1.0, tolerance)
            })
            .sum()
    }

    pub(crate) fn twice_area(&self, interval: [f64; 2], origin: Position) -> f64 {
        self.spans(interval)
            .iter()
            .map(|span| {
                let local: ControlRow = span
                    .points
                    .iter()
                    .map(|p| Weighted::new(p.point().minus(origin), p.w))
                    .collect();
                let differences = bezier_derivative(&local);
                let scale = local
                    .iter()
                    .map(|point| point.point().norm())
                    .fold(0.0, f64::max);
                integrate(
                    &|t| {
                        let position = bernstein(&local, t);
                        let derivative = bernstein(&differences, t);
                        position.xy.cross(derivative.xy) / position.w.powi(2)
                    },
                    0.0,
                    1.0,
                    scale * scale * 1e-11,
                )
            })
            .sum()
    }
}

fn bezier_derivative(points: &[Weighted]) -> ControlRow {
    points
        .windows(2)
        .map(|pair| (pair[1] - pair[0]) * (points.len() - 1) as f64)
        .collect()
}

fn differentiate(points: &[Weighted], knots: &[f64], degree: usize) -> ControlRow {
    points
        .windows(2)
        .enumerate()
        .map(|(i, pair)| {
            let width = knots[i + degree + 1] - knots[i + 1];
            let scale = if width > 0.0 {
                degree as f64 / width
            } else {
                0.0
            };
            (pair[1] - pair[0]) * scale
        })
        .collect()
}

fn de_boor(
    count: usize,
    control: impl Fn(usize) -> Weighted,
    knots: &[f64],
    degree: usize,
    t: f64,
    from_right: bool,
) -> Weighted {
    let t = t.clamp(knots[degree], knots[count]);
    let span = knots
        .partition_point(|&value| value < t || from_right && value == t)
        .saturating_sub(1)
        .clamp(degree, count - 1);
    let mut row: ControlRow = (span - degree..=span).map(control).collect();
    let work = row.as_mut_slice();
    for step in 1..=degree {
        for j in (step..=degree).rev() {
            let i = span - degree + j;
            let width = knots[i + degree + 1 - step] - knots[i];
            let alpha = if width > 0.0 {
                (t - knots[i]) / width
            } else {
                0.0
            };
            work[j] = work[j - 1] * (1.0 - alpha) + work[j] * alpha;
        }
    }
    work[degree]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authored_degrees_keep_the_same_bernstein_coefficients() {
        for (degree, row) in BINOMIALS.iter().enumerate() {
            for (index, value) in row.iter().enumerate().take(degree + 1) {
                assert_eq!(value.to_bits(), binomial(degree, index).to_bits());
            }
        }
    }
}
