use crate::planar::Locus;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ContactPath {
    Line,
    Circle,
    Arc,
    Curve,
    Axis,
}

impl ContactPath {
    pub(super) fn of(locus: Locus) -> Self {
        match locus {
            Locus::Line(_) | Locus::Segment(_) => Self::Line,
            Locus::Circle(_) => Self::Circle,
            Locus::Arc(_) | Locus::SupportingArc(_) => Self::Arc,
            Locus::Curve(_) | Locus::SupportingCurve(_) => Self::Curve,
            Locus::XAxis | Locus::YAxis => Self::Axis,
        }
    }

    pub(super) fn pair(
        self,
        other: Self,
        tangent: bool,
        legacy_support: bool,
    ) -> Option<ContactForm> {
        use ContactForm as Form;
        use ContactPath::*;
        match (self, other) {
            (Line, Line) if !tangent && !legacy_support => Some(Form::Lines),
            (Line, Arc) | (Arc, Line) => Some(Form::Side),
            (Line, Circle) | (Circle, Line) if tangent || !legacy_support => Some(Form::Side),
            (Circle, Circle) if !legacy_support => Some(Form::Branch),
            (Arc | Circle, Arc) | (Arc, Circle) => Some(Form::Branch),
            (Curve, _) | (_, Curve) if tangent && !legacy_support => Some(Form::CurveAt),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ContactForm {
    Lines,
    Side,
    Branch,
    CurveAt,
}
