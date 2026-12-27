//! A transient write is a lease on one acknowledged control. Keep that
//! handle through restoration, even if a newer gesture has already begun.
use super::{Arc, DeliveryError, Queue};

#[derive(Clone)]
pub(super) struct Drag<T> {
    pub identity: Arc<()>,
    pub control: T,
    pub value: f64,
    pub committed: f64,
}

/// Publication replaces any old override on the same audio block. A
/// no-op or explicit refusal leaves it active and requires restoration.
/// An unresolved publication stops the pass without another write.
pub(super) fn publish<T>(
    sounding: &mut Option<Drag<T>>,
    queue: &Queue,
    write: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if sounding.is_none() {
        return write();
    }
    let before = queue.desired()?.dynamic_adoption;
    write()?;
    if queue.desired()?.dynamic_adoption != before {
        *sounding = None;
    }
    Ok(())
}

pub(super) fn restore<T>(
    sounding: &mut Option<Drag<T>>,
    write: &mut impl FnMut(T, f64) -> Result<(), DeliveryError>,
) -> Result<(), String> {
    if let Some(previous) = sounding.take() {
        write(previous.control, previous.committed).map_err(|error| {
            format!("Cannot restore the confirmed Mixer value. Playback stopped. {error}")
        })?;
    }
    Ok(())
}

pub(super) fn apply<T: Clone>(
    queue: &Queue,
    sounding: &mut Option<Drag<T>>,
    next: Option<Drag<T>>,
    write: &mut impl FnMut(T, f64) -> Result<(), DeliveryError>,
) -> Result<(), String> {
    let Some(next) = next else {
        return restore(sounding, write);
    };
    if let Some(previous) = sounding {
        if !Arc::ptr_eq(&previous.identity, &next.identity) {
            restore(sounding, write)?;
        } else if previous.value == next.value {
            return Ok(());
        }
    }
    if next.value == next.committed {
        return restore(sounding, write);
    }
    match write(next.control.clone(), next.value) {
        Ok(()) => *sounding = Some(next),
        Err(DeliveryError::Unresolved(error)) => return Err(error.to_string()),
        Err(error) => {
            // A subsequent update can be refused after a successful first
            // write. Restore before reporting, without cancelling a successor.
            restore(sounding, write)?;
            let mut desired = queue.desired()?;
            if desired
                .preview
                .as_ref()
                .is_some_and(|p| Arc::ptr_eq(&p.identity, &next.identity))
            {
                desired.preview = None;
                desired.changed = true;
            }
            desired.notice = Some(format!(
                "Live Mixer preview was refused. {error} The committed mix continues."
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_never_bounces_to_old_gain_before_adoption() {
        use std::cell::RefCell;
        for adopted in [true, false] {
            let queue = Queue::default();
            let mut active = Some(drag(1, 0.01));
            let writes = RefCell::new(Vec::new());
            publish(&mut active, &queue, || {
                writes.borrow_mut().push("publish");
                if adopted {
                    queue.desired()?.dynamic_adoption = Some(1);
                }
                Ok(())
            })
            .unwrap();
            restore(&mut active, &mut |_, _| {
                writes.borrow_mut().push("restore");
                Ok(())
            })
            .unwrap();
            if adopted {
                assert_eq!(writes.into_inner(), ["publish"]);
            } else {
                assert_eq!(writes.into_inner(), ["publish", "restore"]);
            }
        }
    }

    fn drag(control: u8, value: f64) -> Drag<u8> {
        Drag {
            identity: Arc::new(()),
            control,
            value,
            committed: 0.5,
        }
    }

    #[test]
    fn repeated_values_cancel_and_a_new_lease_restore_the_correct_owner() {
        let queue = Queue::default();
        let mut active = None;
        let mut writes = vec![];
        let first = drag(1, 0.3);
        let second = drag(2, 0.7);
        for next in [Some(first.clone()), Some(first), Some(second), None, None] {
            apply(&queue, &mut active, next, &mut |key, value| {
                writes.push((key, value));
                Ok(())
            })
            .unwrap();
        }
        assert_eq!(writes, [(1, 0.3), (1, 0.5), (2, 0.7), (2, 0.5)]);
    }

    #[test]
    fn refused_motion_clears_the_previous_override_and_failed_restore_is_terminal() {
        let queue = Queue::default();
        let first = drag(1, 0.4);
        let mut active = Some(first.clone());
        let mut writes = vec![];
        apply(
            &queue,
            &mut active,
            Some(Drag {
                value: 0.9,
                ..first.clone()
            }),
            &mut |_, value| {
                writes.push(value);
                if value == 0.9 {
                    Err(DeliveryError::Rejected("refused".into()))
                } else {
                    Ok(())
                }
            },
        )
        .unwrap();
        assert_eq!(writes, [0.9, 0.5]);
        assert!(active.is_none());
        assert!(queue.take_notice().unwrap().contains("refused"));
        assert!(restore(&mut Some(first), &mut |_, _| Err(DeliveryError::Fenced)).is_err());
    }

    #[test]
    fn an_uncertain_preview_never_attempts_a_second_write() {
        let queue = Queue::default();
        let mut movement = drag(1, 0.2);
        let mut active = Some(movement.clone());
        movement.value = 0.4;
        let mut calls = 0;
        assert!(
            apply(&queue, &mut active, Some(movement), &mut |_, _| {
                calls += 1;
                Err(DeliveryError::Unresolved(
                    blue_host::engine::EngineError::Timeout("preview"),
                ))
            })
            .is_err()
        );
        assert_eq!(calls, 1);
    }
}
