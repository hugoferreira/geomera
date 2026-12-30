//! Small polynomial operations shared by topology intersection tests.
use smallvec::SmallVec;

pub(super) type Polynomial = SmallVec<[f64; 8]>;

pub(super) fn evaluate(coefficients: &[f64], t: f64) -> f64 {
    coefficients
        .iter()
        .rev()
        .fold(0.0_f64, |sum, &term| sum.mul_add(t, term))
}

pub(super) fn product(a: &[f64], b: &[f64]) -> Polynomial {
    let mut result = Polynomial::from_elem(0.0, a.len() + b.len() - 1);
    for (i, &a) in a.iter().enumerate() {
        for (j, &b) in b.iter().enumerate() {
            result[i + j] += a * b;
        }
    }
    result
}

/// Numerator of the derivative of P/W^power.
pub(super) fn rational_derivative(p: &[f64], w: &[f64], power: f64) -> Polynomial {
    let mut derivative = Polynomial::from_elem(0.0, p.len() + w.len() - 2);
    for (i, &p) in p.iter().enumerate() {
        for (j, &w) in w.iter().enumerate() {
            if i + j != 0 {
                derivative[i + j - 1] += (i as f64 - power * j as f64) * p * w;
            }
        }
    }
    derivative
}

/// Convert Bernstein controls into power coefficients with q in [-1, 1].
pub(super) fn bernstein_power(controls: impl Iterator<Item = f64>) -> Polynomial {
    let mut work: Vec<Polynomial> = controls
        .map(|value| Polynomial::from_slice(&[value]))
        .collect();
    for end in (1..work.len()).rev() {
        for i in 0..end {
            let (left, right) = work.split_at_mut(i + 1);
            let a = &mut left[i];
            let b = &right[0];
            a.push(0.0);
            for degree in (0..a.len()).rev() {
                let mut sum = if degree < b.len() {
                    a[degree] + b[degree]
                } else {
                    0.0
                };
                if degree != 0 {
                    sum += b[degree - 1] - a[degree - 1];
                }
                a[degree] = 0.5 * sum;
            }
        }
    }
    work.into_iter().next().unwrap_or_default()
}

// Isolate all real roots in [-1, 1]. The roots of the derivative partition
// the interval into monotone pieces, including stationary (tangent) roots.
pub(super) fn polynomial_roots(coefficients: &[f64]) -> SmallVec<[f64; 4]> {
    let scale = coefficients
        .iter()
        .map(|value| value.abs())
        .fold(0.0, f64::max);
    if scale == 0.0 {
        return SmallVec::new();
    }
    let tolerance = 64.0 * f64::EPSILON;
    let mut polynomial: SmallVec<[f64; 5]> =
        coefficients.iter().map(|value| value / scale).collect();
    while polynomial
        .last()
        .is_some_and(|value| value.abs() <= tolerance)
    {
        polynomial.pop();
    }
    match polynomial.as_slice() {
        [] | [_] => return SmallVec::new(),
        [constant, slope] => {
            let root = -constant / slope;
            return if (-1.0 - tolerance..=1.0 + tolerance).contains(&root) {
                SmallVec::from_slice(&[root.clamp(-1.0, 1.0)])
            } else {
                SmallVec::new()
            };
        }
        _ => {}
    }
    let derivative: SmallVec<[f64; 4]> = polynomial
        .iter()
        .enumerate()
        .skip(1)
        .map(|(degree, value)| degree as f64 * value)
        .collect();
    let evaluate = |x| evaluate(&polynomial, x);
    let mut roots = SmallVec::new();
    let mut lo = -1.0;
    let mut a = evaluate(lo);
    if a.abs() <= tolerance {
        roots.push(lo);
    }
    for hi in polynomial_roots(&derivative)
        .into_iter()
        .filter(|root| root.abs() < 1.0)
        .chain([1.0])
    {
        let b = evaluate(hi);
        if b.abs() <= tolerance {
            roots.push(hi);
        } else if a.abs() > tolerance && a.is_sign_positive() != b.is_sign_positive() {
            let (mut left, mut right) = (lo, hi);
            for _ in 0..52 {
                let mid = (left + right) * 0.5;
                if evaluate(mid).is_sign_positive() == a.is_sign_positive() {
                    left = mid;
                } else {
                    right = mid;
                }
            }
            roots.push((left + right) * 0.5);
        }
        lo = hi;
        a = b;
    }
    roots
}
