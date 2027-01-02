//! Collect the parameter columns used by each relation's residual and bounds.
use super::*;
use crate::curve_geometry::{CurveDefinition, collapsed_spline_is_ambiguous};

impl Planar {
    pub(crate) fn parameters(&self, sketch: &Sketch) -> Vec<usize> {
        let mut dependencies = Dependencies {
            sketch,
            columns: Vec::new(),
        };
        match *self {
            Self::FixPoint(point, _) => dependencies.point(point),
            Self::Fixed(ref pose) => dependencies.pose(pose),
            Self::Rigid(ref rigid) => dependencies.pose(&rigid.pose),
            Self::Coincident(a, b) | Self::CoordinateDifference(_, a, b, _) => {
                dependencies.points([a, b]);
            }
            Self::Midpoint(a, b, c) | Self::CollinearPoints(a, b, c) => {
                dependencies.points([a, b, c]);
            }
            Self::ArcMidpoint(point, arc) => {
                dependencies.point(point);
                dependencies.arc(arc);
            }
            Self::CircularArc { index, .. } => dependencies.arc(index),
            Self::IntrinsicCurve(index) => return curves::parameters(sketch, index),
            Self::CurveSweep(index, _) => dependencies.curve_sweep(index),
            Self::EllipseFocus(point, index, _) => {
                dependencies.point(point);
                dependencies.ellipse(index);
            }
            Self::HyperbolaFocus(point, index, _) => {
                dependencies.point(point);
                let CurveDefinition::Hyperbola {
                    center,
                    vertex,
                    conjugate,
                    ..
                } = sketch.curves[index].definition
                else {
                    unreachable!("focus receiver checked by parser");
                };
                dependencies.point_indices([center, vertex, conjugate]);
            }
            Self::CurveTangent(a, b, point) | Self::ContactAngleBound(a, b, point, ..) => {
                dependencies.contact(a, b, point);
            }
            Self::ContactAngle(a, b, point, target) => {
                dependencies.contact(a, b, point);
                dependencies.angle_target(target);
            }
            Self::SplineAt(point, index, _, bounded) => {
                dependencies.point(point);
                dependencies.spline(index, bounded);
            }
            Self::SmoothSplines(a, b, _) => {
                dependencies.spline(a, true);
                dependencies.spline(b, true);
                // The join position reads this endpoint even without an interval.
                if let CurveDefinition::SplineTrim { end, .. } = sketch.curves[a].definition {
                    dependencies.point(PointRef::Point(end));
                }
            }
            Self::Sweep(arc, _) | Self::SweepBound(arc, ..) => dependencies.sweep(arc),
            Self::ArcBefore(a, b, arc) => {
                dependencies.arc(arc);
                dependencies.points([a, b]);
            }
            Self::LineAlong(a, b) | Self::LineContinue(a, b) | Self::CollinearLines(a, b) => {
                dependencies.line(a);
                dependencies.line(b);
            }
            Self::ArcAlong(a, b) | Self::ArcFrom(a, b) | Self::ArcContinue(a, b) => {
                dependencies.arc(a);
                dependencies.arc(b);
            }
            Self::Extended { hit, guide, target } => {
                dependencies.point(hit);
                match guide {
                    ExtensionGuide::Line(line) => dependencies.line(line),
                    ExtensionGuide::Arc(arc) => dependencies.arc(arc),
                }
                match target {
                    ExtensionTarget::Point(point) => dependencies.point(point),
                    ExtensionTarget::Path(locus) => dependencies.locus(locus, false),
                }
            }
            Self::On(point, locus) => {
                dependencies.point(point);
                dependencies.locus(locus, false);
            }
            Self::Symmetric(ref pairs, symmetry) => dependencies.symmetry(pairs, symmetry),
            Self::ArcSymmetric {
                ref pairs,
                symmetry,
                first,
                second,
                ..
            } => {
                dependencies.symmetry(pairs, symmetry);
                dependencies.sweep(first);
                dependencies.sweep(second);
            }
            Self::Measure(measure, target) => {
                dependencies.measure(measure);
                dependencies.measure_target(target);
            }
            Self::Bound(subject, _, target) => {
                match subject {
                    BoundSubject::Measure(measure) => dependencies.measure(measure),
                    BoundSubject::Gap(gap) => dependencies.gap(gap),
                }
                dependencies.measure_target(target);
            }
            Self::Angle(angle, target) => {
                dependencies.angle(angle);
                dependencies.angle_target(target);
            }
            Self::AngleBound(angle, ..) => dependencies.angle(angle),
            Self::Gap(gap, _) => dependencies.gap(gap),
            Self::Refract(refraction) => {
                dependencies.line(refraction.incident);
                dependencies.line(refraction.refracted);
                dependencies.direction(refraction.interface.direction());
                dependencies.point(refraction.contact);
            }
            Self::Tangent { pair, contact, .. } => {
                dependencies.gap(pair);
                if !matches!(pair, Gap::Lines { .. })
                    && let Some(point) = contact
                {
                    dependencies.point(point);
                }
            }
        }
        dependencies.columns
    }
}

struct Dependencies<'a> {
    sketch: &'a Sketch,
    columns: Vec<usize>,
}

impl Dependencies<'_> {
    fn point(&mut self, reference: PointRef) {
        if let Some(offset) = reference.offset(self.sketch) {
            self.columns.extend([offset, offset + 1]);
        }
    }

    fn points(&mut self, points: impl IntoIterator<Item = PointRef>) {
        for point in points {
            self.point(point);
        }
    }

    fn point_indices(&mut self, points: impl IntoIterator<Item = usize>) {
        self.columns.extend(
            points
                .into_iter()
                .flat_map(|point| [2 * point, 2 * point + 1]),
        );
    }

    fn line(&mut self, index: usize) {
        let line = &self.sketch.lines[index];
        self.point_indices([line.start, line.end]);
    }

    fn direction(&mut self, direction: Direction) {
        if let Direction::Line(index) = direction {
            self.line(index);
        }
    }

    fn radius(&mut self, circle: usize) {
        self.columns.push(self.sketch.circle_offset(circle) + 2);
    }

    fn circle(&mut self, index: usize) {
        let offset = self.sketch.circle_offset(index);
        self.columns.extend([offset, offset + 1, offset + 2]);
    }

    fn sweep(&mut self, index: usize) {
        self.columns.push(self.sketch.arc_offset(index));
    }

    fn arc(&mut self, index: usize) {
        let arc = &self.sketch.arcs[index];
        // Keep the full arc sample used by residuals, including its end and sweep.
        self.point_indices([arc.center, arc.start, arc.end]);
        self.sweep(index);
    }

    fn curve_sweep(&mut self, index: usize) {
        if let Some(slot) = self.sketch.curves[index].definition.sweep_slot() {
            self.columns.push(self.sketch.curve_sweep_offset(slot));
        }
    }

    fn ellipse(&mut self, index: usize) {
        self.point_indices(curves::ellipse_tips(self.sketch, index).expect("ellipse receiver"));
    }

    fn spline(&mut self, index: usize, uses_interval: bool) {
        let source = curves::spline_source(self.sketch, index);
        self.point_indices(source.controls.iter().copied());
        if uses_interval
            && let CurveDefinition::SplineTrim { start, end, .. } =
                self.sketch.curves[index].definition
        {
            self.point(PointRef::Point(start));
            // Preserve the graph used by refinement. Its former zero-valued
            // trace skipped the end when the collapsed guide's start was ambiguous.
            if !collapsed_spline_is_ambiguous(source.knots) {
                self.point(PointRef::Point(end));
            }
        }
    }

    fn curve(&mut self, index: usize, bounded: bool, contact: bool) {
        match self.sketch.curves[index].definition {
            CurveDefinition::Ellipse { .. } => self.ellipse(index),
            CurveDefinition::EllipseTrim { start, .. } => {
                self.ellipse(index);
                if bounded {
                    self.point(PointRef::Point(start));
                }
                if bounded || contact {
                    self.curve_sweep(index);
                }
            }
            CurveDefinition::Parabola {
                vertex,
                focus,
                start,
                end,
            } => self.point_indices([vertex, focus, start, end]),
            CurveDefinition::Hyperbola {
                center,
                vertex,
                conjugate,
                start,
                end,
            } => self.point_indices([center, vertex, conjugate, start, end]),
            CurveDefinition::Spline { .. } | CurveDefinition::SplineTrim { .. } => {
                self.spline(index, bounded || contact);
            }
        }
    }

    fn locus(&mut self, locus: Locus, contact: bool) {
        match locus {
            Locus::XAxis | Locus::YAxis => {}
            Locus::Line(index) | Locus::Segment(index) => self.line(index),
            Locus::Circle(index) => self.circle(index),
            Locus::Arc(index) | Locus::SupportingArc(index) => self.arc(index),
            Locus::Curve(index) | Locus::SupportingCurve(index) => {
                self.curve(index, matches!(locus, Locus::Curve(_)), contact);
            }
        }
    }

    fn contact(&mut self, a: Locus, b: Locus, point: PointRef) {
        self.point(point);
        self.locus(a, true);
        self.locus(b, true);
    }

    fn round(&mut self, curve: RoundCurve) {
        match curve {
            RoundCurve::Circle(index) => self.circle(index),
            RoundCurve::Arc(index) | RoundCurve::SupportingArc(index) => self.arc(index),
        }
    }

    fn gap(&mut self, gap: Gap) {
        match gap {
            Gap::Lines { first, second } => {
                self.line(first);
                self.line(second);
            }
            Gap::LineCircle { line, circle, .. } => {
                self.line(line);
                self.circle(circle);
            }
            Gap::LineArc { line, arc, .. } => {
                self.line(line);
                self.arc(arc);
            }
            Gap::Circles { first, second, .. } => {
                self.circle(first);
                self.circle(second);
            }
            Gap::Curves { first, second, .. } => {
                self.round(first);
                self.round(second);
            }
        }
    }

    fn pose(&mut self, pose: &Pose) {
        self.points(pose.points.iter().map(|&(point, _)| point));
        for &(circle, _) in &pose.radii {
            self.radius(circle);
        }
    }

    fn symmetry(&mut self, pairs: &[(PointRef, PointRef)], symmetry: Symmetry) {
        if !pairs.is_empty() {
            self.points(pairs.iter().flat_map(|&(a, b)| [a, b]));
            match symmetry {
                Symmetry::Central(center) => self.point(center),
                Symmetry::Mirror(axis) => self.direction(axis),
            }
        }
    }

    fn measure(&mut self, measure: Measure) {
        match measure {
            Measure::Length(line) => self.line(line),
            Measure::Distance(a, b) => self.points([a, b]),
            Measure::Offset(point, direction) => {
                self.point(point);
                self.direction(direction);
            }
            Measure::Projection(a, b, direction) => {
                self.points([a, b]);
                self.direction(direction);
            }
            Measure::Radius(circle) | Measure::Diameter(circle) => self.radius(circle),
            Measure::ArcLength(arc) | Measure::ArcRadius(arc) | Measure::ArcDiameter(arc) => {
                self.arc(arc);
            }
            Measure::EllipseAxis(index, _) => self.ellipse(index),
            Measure::ConicSize(index, size) => {
                let points = match (&self.sketch.curves[index].definition, size) {
                    (CurveDefinition::Parabola { vertex, focus, .. }, ConicSize::Focal) => {
                        [*vertex, *focus]
                    }
                    (CurveDefinition::Hyperbola { center, vertex, .. }, ConicSize::Transverse) => {
                        [*center, *vertex]
                    }
                    (
                        CurveDefinition::Hyperbola {
                            center, conjugate, ..
                        },
                        ConicSize::Conjugate,
                    ) => [*center, *conjugate],
                    _ => unreachable!("conic size receiver checked by parser"),
                };
                self.point_indices(points);
            }
        }
    }

    fn measure_target(&mut self, target: MeasureTarget) {
        if let Some(measure) = target.measure {
            self.measure(measure);
        }
    }

    fn angle(&mut self, angle: Angle) {
        self.direction(angle.from);
        self.direction(angle.to);
    }

    fn angle_target(&mut self, target: AngleTarget) {
        if let AngleTarget::Angle(angle) = target {
            self.angle(angle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, fs, path::Path};

    fn sorted(mut columns: Vec<usize>) -> Vec<usize> {
        columns.sort_unstable();
        columns.dedup();
        columns
    }

    fn trace(relation: &Planar, sketch: &Sketch, value: impl Fn(usize) -> f64) -> Vec<usize> {
        let columns = RefCell::new(Vec::new());
        relation.residual(&Evaluation {
            sketch,
            scale: 1.0,
            values: (&|index| {
                columns.borrow_mut().push(index);
                value(index)
            }) as &dyn Fn(usize) -> f64,
        });
        sorted(columns.into_inner())
    }

    #[test]
    fn structural_dependencies_match_the_previous_trace_in_the_fixture_corpus() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        for directory in ["examples", "tests/fixtures", "tests/fixtures/drag"] {
            for entry in fs::read_dir(root.join(directory)).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().is_none_or(|ext| ext != "geom") {
                    continue;
                }
                let source = fs::read_to_string(&path).unwrap();
                let Ok(sketch) = parse(&source) else {
                    continue;
                };
                for constraint in sketch.active_constraints() {
                    if let Relation::Planar(relation) = &constraint.relation {
                        assert_eq!(
                            sorted(relation.parameters(&sketch)),
                            trace(relation, &sketch, |_| 0.0),
                            "{} on line {}",
                            path.display(),
                            constraint.line,
                        );
                    }
                }
            }
        }
    }

    #[rstest::rstest]
    #[case("0", "1", false)]
    #[case("1e8", "100000000.00000001", true)]
    fn spline_trim_dependencies_preserve_the_old_interval_probe(
        #[case] a: &str,
        #[case] b: &str,
        #[case] reads_end: bool,
    ) {
        let sketch = parse(&format!(
            "sketch trim
    point A, B, P, Q, R, U, V
    construction spline Guide = controls A, B degree 1 weights 1, 1 knots {a}, {a}, {b}, {b}
    spline Rim = Guide from P to Q
    spline Next = Guide from U to V
    constrain
        on R Rim at {b}
        on R Rim.support at {b}
        tangent X Rim.support at R
        smooth Rim Next tangent",
        ))
        .unwrap();
        let [bounded, supporting, contact, smooth]: [_; 4] = std::array::from_fn(|index| {
            let Relation::Planar(relation) = &sketch.constraints[index].relation else {
                panic!("expected spline incidence");
            };
            relation
        });
        let traced = trace(bounded, &sketch, |_| 0.0);
        assert_eq!(traced.contains(&6), reads_end);
        assert_eq!(traced.contains(&7), reads_end);
        assert_eq!(sorted(bounded.parameters(&sketch)), traced);
        assert_eq!(sorted(supporting.parameters(&sketch)), [0, 1, 2, 3, 8, 9]);
        assert_eq!(sorted(contact.parameters(&sketch)), traced);
        assert_eq!(
            sorted(smooth.parameters(&sketch)),
            trace(smooth, &sketch, |_| 0.0)
        );
        assert!(sorted(smooth.parameters(&sketch)).contains(&6));
    }
}
