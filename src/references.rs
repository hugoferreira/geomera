//! Read-only measurements of each published solution branch.
use crate::dimensions::{DimensionMeasure, angular_value};
use crate::planar::{Measure, Measurements};
use crate::topology::hatching::HatchBoundary;
use crate::{Geometry, Sketch};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "kind", content = "operand", rename_all = "snake_case")]
pub(crate) enum ReferenceMeasure {
    Dimension(DimensionMeasure),
    DiameterSpan(Measure),
    Area(HatchBoundary),
    Perimeter(HatchBoundary),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct ReferenceDefinition {
    pub name: String,
    pub measure: ReferenceMeasure,
}

/// Unit family for a solved reference. Length and area use the sketch's units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceUnit {
    Length,
    Area,
    Degrees,
}

/// A named measurement evaluated on a single solution branch.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReferenceMeasurement {
    pub name: String,
    pub unit: ReferenceUnit,
    /// Absent when the selected branch has no matching profile or contact.
    pub value: Option<f64>,
}

impl ReferenceMeasure {
    fn evaluate(self, geometry: &Geometry) -> (ReferenceUnit, Option<f64>) {
        match self {
            Self::Dimension(DimensionMeasure::Linear(measure)) => {
                (ReferenceUnit::Length, Some(geometry.measure(measure)))
            }
            Self::DiameterSpan(measure) => {
                (ReferenceUnit::Length, Some(geometry.measure(measure).abs()))
            }
            Self::Dimension(DimensionMeasure::Angular(measure)) => {
                (ReferenceUnit::Degrees, angular_value(geometry, measure))
            }
            Self::Area(selector) | Self::Perimeter(selector) => {
                let mut profiles = geometry
                    .profiles
                    .iter()
                    .filter(|profile| selector.belongs_to(&profile.boundary));
                let profile = profiles.next().filter(|_| profiles.next().is_none());
                if matches!(self, Self::Area(_)) {
                    (
                        ReferenceUnit::Area,
                        profile.map(|profile| profile.area(geometry)),
                    )
                } else {
                    (
                        ReferenceUnit::Length,
                        profile.map(|profile| profile.perimeter(geometry)),
                    )
                }
            }
        }
    }
}

pub(crate) fn refresh(geometry: &mut Geometry, sketch: &Sketch) {
    geometry.reference_measurements = sketch
        .references
        .iter()
        .map(|reference| {
            let (unit, value) = reference.measure.evaluate(geometry);
            ReferenceMeasurement {
                name: reference.name.clone(),
                unit,
                value: value.filter(|value| value.is_finite()),
            }
        })
        .collect();
}
