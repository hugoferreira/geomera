//! Snell's law for directed planar rays meeting a straight interface.
use super::{
    Direction, Evaluation, Locus, Measurements, ParameterValues, PointRef, Position,
    ResidualValues, Residuals,
};
use serde::Serialize;

// A grazing direction does not cross the interface. Reserve an angular
// margin above the solver's feasibility tolerance to reject that singularity.
const MIN_NORMAL_COMPONENT: f64 = 1e-6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "line", rename_all = "snake_case")]
pub(crate) enum RefractionInterface {
    Segment(usize),
    SupportingLine(usize),
}

impl RefractionInterface {
    pub(super) fn direction(self) -> Direction {
        let (Self::Segment(line) | Self::SupportingLine(line)) = self;
        Direction::Line(line)
    }

    fn locus(self) -> Locus {
        match self {
            Self::Segment(line) => Locus::Segment(line),
            Self::SupportingLine(line) => Locus::Line(line),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub(crate) struct Refraction {
    pub incident: usize,
    pub refracted: usize,
    pub interface: RefractionInterface,
    pub contact: PointRef,
    /// Ratio of the outgoing refractive index to the incoming index.
    pub ratio: f64,
}

struct Sample {
    incident_start: Position,
    incident_end: Position,
    refracted_start: Position,
    refracted_end: Position,
    interface_start: Position,
    tangent: Position,
}

impl Sample {
    fn directions(&self) -> [Position; 2] {
        [
            self.incident_end.minus(self.incident_start).unit(),
            self.refracted_end.minus(self.refracted_start).unit(),
        ]
    }

    fn normals(&self, directions: [Position; 2]) -> [f64; 2] {
        directions.map(|direction| self.tangent.cross(direction))
    }
}

impl Refraction {
    fn sample(&self, state: &Evaluation<'_, impl ParameterValues>) -> Sample {
        let (incident_start, incident_end) = state.endpoints(self.incident);
        let (refracted_start, refracted_end) = state.endpoints(self.refracted);
        let (interface_start, tangent) = state.frame(self.interface.direction());
        Sample {
            incident_start,
            incident_end,
            refracted_start,
            refracted_end,
            interface_start,
            tangent,
        }
    }

    pub(super) fn residual(&self, state: &Evaluation<'_, impl ParameterValues>) -> Residuals {
        let sample = self.sample(state);
        let point = state.point(self.contact);
        let incident_gap = sample.incident_end.minus(point);
        let refracted_gap = sample.refracted_start.minus(point);
        let incidence = state.incidence(point, self.interface.locus());
        let directions = sample.directions();
        let [incident_tangent, refracted_tangent] =
            directions.map(|direction| sample.tangent.dot(direction));
        // Signed tangential components are signed sines of the angles from
        // the interface normal. Scale the coefficients to avoid overflow.
        let scale = self.ratio.max(1.0);
        let snell = incident_tangent / scale - refracted_tangent * (self.ratio / scale);
        let [incoming_normal, outgoing_normal] = sample.normals(directions);
        let forward = MIN_NORMAL_COMPONENT - incoming_normal.min(outgoing_normal);
        let reverse = MIN_NORMAL_COMPONENT + incoming_normal.max(outgoing_normal);
        let crossing_deficit = forward.min(reverse).max(0.0);

        let mut equalities = ResidualValues::from_slice(&[
            incident_gap.x,
            incident_gap.y,
            refracted_gap.x,
            refracted_gap.y,
            snell,
        ]);
        equalities.extend_from_slice(incidence.equalities_slice());
        Residuals::equalities(equalities).with_bounds(
            incidence
                .bounds_slice()
                .iter()
                .copied()
                .chain([crossing_deficit]),
        )
    }

    pub(super) fn valid(&self, state: &Evaluation<'_, impl ParameterValues>) -> bool {
        let sample = self.sample(state);
        let directions = sample.directions();
        let [from, to] = directions.map(|direction| sample.tangent.dot(direction));
        // At extreme ratios, the scaled solver residual can be small while
        // the direction in the lower-index medium is still wrong.
        let mismatch = if self.ratio < 1.0 {
            from / self.ratio - to
        } else {
            from - to * self.ratio
        };
        if !mismatch.is_finite() || mismatch.abs() > 1e-8 {
            return false;
        }
        let [incoming, outgoing] = sample.normals(directions);
        let before = sample
            .tangent
            .cross(sample.incident_start.minus(sample.interface_start));
        let after = sample
            .tangent
            .cross(sample.refracted_end.minus(sample.interface_start));
        // Check the actual half-planes as well as the directions. Endpoint
        // coincidence residuals alone allow a small positional tolerance.
        let margin = MIN_NORMAL_COMPONENT / 2.0;
        (incoming >= margin && outgoing >= margin && before < 0.0 && after > 0.0)
            || (incoming <= -margin && outgoing <= -margin && before > 0.0 && after < 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;
    use rstest::rstest;

    fn evaluate(
        incident_start: [f64; 2],
        refracted_end: [f64; 2],
        interface: [[f64; 2]; 2],
        kind: RefractionInterface,
        ratio: f64,
    ) -> (Residuals, bool) {
        let sketch = parse(
            "sketch optics
    point A, B, C, D, P, E, F
    line In = A -- B
    line Out = C -- D
    line Interface = E -- F",
        )
        .unwrap();
        let values = [
            incident_start,
            [0.0; 2],
            [0.0; 2],
            refracted_end,
            [0.0; 2],
            interface[0],
            interface[1],
        ];
        let state = Evaluation {
            sketch: &sketch,
            scale: 1.0,
            values: values.as_flattened(),
        };
        let refraction = Refraction {
            incident: 0,
            refracted: 1,
            interface: kind,
            contact: PointRef::Point(4),
            ratio,
        };
        (refraction.residual(&state), refraction.valid(&state))
    }

    #[rstest]
    #[case::forward([[-1.0, 0.0], [1.0, 0.0]])]
    #[case::reverse([[1.0, 0.0], [-1.0, 0.0]])]
    fn refraction_is_invariant_to_interface_direction(#[case] interface: [[f64; 2]; 2]) {
        let (residuals, valid) = evaluate(
            [-3.0, -4.0],
            [2.0, 21.0_f64.sqrt()],
            interface,
            RefractionInterface::Segment(2),
            1.5,
        );
        assert!(valid);
        assert!(residuals.equalities_slice().iter().all(|r| r.abs() < 1e-12));
        assert!(residuals.bounds_slice().iter().all(|r| r.abs() < 1e-12));
    }

    #[test]
    fn reflected_or_grazing_directions_do_not_transmit() {
        let interface = [[-1.0, 0.0], [1.0, 0.0]];
        for (incoming, outgoing, ratio) in [
            ([-3.0, -4.0], [2.0, -21.0_f64.sqrt()], 1.5),
            ([-1.0, 0.0], [1.0, 0.0], 1.0),
        ] {
            let (residuals, valid) = evaluate(
                incoming,
                outgoing,
                interface,
                RefractionInterface::Segment(2),
                ratio,
            );
            assert!(!valid);
            assert!(residuals.equalities_slice().iter().all(|r| r.abs() < 1e-12));
            assert!(*residuals.bounds_slice().last().unwrap() > 0.0);
        }
    }

    #[test]
    fn snell_residual_keeps_the_sign_of_the_tangential_direction() {
        let (residuals, valid) = evaluate(
            [-3.0, -4.0],
            [-2.0, 21.0_f64.sqrt()],
            [[-1.0, 0.0], [1.0, 0.0]],
            RefractionInterface::Segment(2),
            1.5,
        );
        assert!(!valid);
        assert!(residuals.equalities_slice().iter().any(|r| r.abs() > 0.5));
        assert!(residuals.bounds_slice().iter().all(|r| r.abs() < 1e-12));
    }

    #[test]
    fn a_bounded_interface_rejects_a_contact_beyond_its_end() {
        let (residuals, _) = evaluate(
            [-3.0, -4.0],
            [2.0, 21.0_f64.sqrt()],
            [[1.0, 0.0], [2.0, 0.0]],
            RefractionInterface::Segment(2),
            1.5,
        );
        assert!(residuals.bounds_slice().iter().any(|r| r.abs() > 0.5));
        let (residuals, valid) = evaluate(
            [-3.0, -4.0],
            [2.0, 21.0_f64.sqrt()],
            [[1.0, 0.0], [2.0, 0.0]],
            RefractionInterface::SupportingLine(2),
            1.5,
        );
        assert!(valid);
        assert!(residuals.bounds_slice().iter().all(|r| r.abs() < 1e-12));
    }
}
