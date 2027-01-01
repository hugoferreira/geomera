//! Resolve default sweep directions before generating solver samples.
use crate::planar::BoundDirection;
use crate::{Planar, Relation, Sketch};
use smallvec::SmallVec;

pub(super) struct ArcDirection {
    pub(super) default_counterclockwise: bool,
    pub(super) seed_clockwise: bool,
}

pub(super) fn directions(sketch: &Sketch) -> Vec<ArcDirection> {
    let count = sketch.arcs.len();
    let mut links = vec![SmallVec::<[(usize, bool); 2]>::new(); count];
    let mut dependent = vec![false; count];
    let mut explicit = vec![None; count];
    for constraint in sketch.active_constraints().filter(|row| !row.soft) {
        let Relation::Planar(relation) = &constraint.relation else {
            continue;
        };
        let (guide, part, flips) = match *relation {
            Planar::Sweep(arc, degrees) => {
                explicit[arc] = Some(degrees < 0.0);
                continue;
            }
            Planar::SweepBound(arc, BoundDirection::AtLeast, degrees) if degrees >= 0.0 => {
                explicit[arc] = Some(true);
                continue;
            }
            Planar::SweepBound(arc, BoundDirection::AtMost, degrees) if degrees <= 0.0 => {
                explicit[arc] = Some(false);
                continue;
            }
            Planar::ArcFrom(part, guide)
            | Planar::ArcAlong(part, guide)
            | Planar::ArcContinue(part, guide) => (guide, part, false),
            Planar::ArcSymmetric {
                first,
                second,
                flips_direction,
                ..
            } => (first, second, flips_direction),
            _ => continue,
        };
        links[guide].push((part, flips));
        links[part].push((guide, flips));
        dependent[part] = true;
    }

    // A hard sweep or sign-selecting bound determines the direction for its
    // connected arcs. Otherwise start with the guide (or the first arc of a cycle).
    // The authored constraints still check every link and diagnose conflicts.
    let anchors = (0..count)
        .filter(|&arc| explicit[arc].is_some())
        .chain((0..count).filter(|&arc| !dependent[arc]))
        .chain(0..count);
    let mut resolved = (0..count).map(|_| None).collect::<Vec<_>>();
    let mut pending = Vec::new();
    for anchor in anchors {
        if resolved[anchor].is_some() {
            continue;
        }
        let seed_clockwise = explicit[anchor].unwrap_or(false);
        resolved[anchor] = Some(ArcDirection {
            default_counterclockwise: explicit[anchor].is_none(),
            seed_clockwise,
        });
        pending.push((anchor, seed_clockwise));
        while let Some((arc, clockwise)) = pending.pop() {
            for &(other, flips) in &links[arc] {
                if resolved[other].is_none() {
                    let seed_clockwise = clockwise ^ flips;
                    resolved[other] = Some(ArcDirection {
                        default_counterclockwise: false,
                        seed_clockwise,
                    });
                    pending.push((other, seed_clockwise));
                }
            }
        }
    }
    resolved.into_iter().flatten().collect()
}
