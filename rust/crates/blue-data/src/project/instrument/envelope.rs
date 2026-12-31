//! Place normalized Machine controls on a disposable voice after score clipping.
use super::GenericInstrument;
use crate::project::{CompileError, mixer::Automation};

fn invalid_envelope() -> CompileError {
    CompileError::new(
        "/blueData/score",
        "Machine automation requires a finite envelope and a positive sounding interval.",
    )
}

/// Where one voice reads its normalized curves, in score beats. `origin` and
/// `length` scale them, `start` and `end` bound the sounding interval.
#[derive(Retained, Clone, Copy, Debug, PartialEq)]
pub(in crate::project) struct Envelope {
    pub origin: f64,
    pub length: f64,
    pub start: f64,
    pub end: f64,
}

impl Envelope {
    pub(in crate::project) fn place(&self, lane: &mut Automation) -> Result<(), CompileError> {
        place(lane, self.origin, self.length, self.start, self.end)
    }
}

impl GenericInstrument {
    pub(in crate::project) fn place_envelope(
        &mut self,
        envelope: Envelope,
    ) -> Result<(), CompileError> {
        let Envelope {
            origin,
            length,
            start,
            end,
        } = envelope;
        let finish = origin + length;
        if !origin.is_finite()
            || !finish.is_finite()
            || finish <= origin
            || !(end - start).is_finite()
            || end <= start
        {
            return Err(invalid_envelope());
        }
        if let Some(builder) = &mut self.builder {
            for parameter in &mut std::sync::Arc::make_mut(builder).parameters {
                place(&mut parameter.automation, origin, length, start, end)?;
            }
        }
        Ok(())
    }
}

fn place(
    lane: &mut Automation,
    origin: f64,
    length: f64,
    start: f64,
    end: f64,
) -> Result<(), CompileError> {
    if lane.points.is_empty() {
        return Ok(());
    }
    for (time, _) in &mut lane.points {
        *time = origin + *time * length;
        if !time.is_finite() {
            return Err(invalid_envelope());
        }
    }
    // Evaluate both edges on the full line, including duplicate runs. Disabled
    // lines retain authored interior points but use the fixed value at the edges.
    let sample = |time| {
        if lane.enabled {
            lane.value_at(time)
        } else {
            lane.fixed
        }
    };
    let first = sample(start);
    let last = sample(end);
    if !first.is_finite() || !last.is_finite() {
        return Err(invalid_envelope());
    }
    lane.points.retain(|&(time, _)| start < time && time < end);
    lane.points.insert(0, (start, first));
    lane.points.push((end, last));
    lane.evaluation_bounds = Some((start, end));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipped_voice_holds_at_edges_and_preserves_interior_jumps() {
        let mut lane = Automation::default();
        lane.enabled = true;
        lane.points = vec![(0., 0.), (0.5, 4.), (0.5, 8.), (1., 12.)];
        place(&mut lane, 10., 8., 12., 16.).unwrap();
        assert_eq!(lane.points, [(12., 2.), (14., 4.), (14., 8.), (16., 10.)]);
        assert_eq!(lane.value_at(5.), 2.);
        assert_eq!(lane.value_at(14.), 8.);
        assert_eq!(lane.value_at(20.), 10.);
    }

    #[test]
    fn step_uses_last_duplicate_at_start_and_holds_until_next_point() {
        let node = crate::project::xml::Element::parse(
            r#"<parameter curve="STEP" automationEnabled="true"/>"#,
        )
        .unwrap();
        let mut lane = super::super::Parameter::read(&node, "step")
            .unwrap()
            .automation;
        lane.points = vec![(0., 0.), (0.5, 0.25), (0.5, 0.75), (1., 1.)];
        place(&mut lane, 2., 4., 4., 5.).unwrap();
        assert_eq!(lane.points, [(4., 0.75), (5., 0.75)]);
    }

    #[test]
    fn disabled_voice_keeps_fixed_edges_and_rejects_overflow() {
        let mut lane = Automation::default();
        lane.fixed = 7.;
        lane.points = vec![(0., 1.), (0.5, 2.), (1., 3.)];
        place(&mut lane, 1., 4., 2., 4.).unwrap();
        assert_eq!(lane.points, [(2., 7.), (3., 2.), (4., 7.)]);
        let mut invalid = Automation::default();
        invalid.points.push((2., 1.));
        assert!(place(&mut invalid, 0., f64::MAX, 1., 2.).is_err());
    }
}
