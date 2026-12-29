use std::sync::{
    Arc,
    atomic::{AtomicU8, AtomicU64, Ordering},
    mpsc::{self, Receiver, SyncSender},
};

pub(super) const MAX_PENDING: usize = 512;

#[repr(u8)]
pub(super) enum Failure {
    Overflow = 1,
    Malformed,
    Retired,
}

impl Failure {
    fn error(code: u8) -> String {
        match code {
            code if code == Self::Overflow as u8 => {
                "MIDI input messages were lost. Input stopped to release held notes."
            }
            code if code == Self::Malformed as u8 => {
                "MIDI input sent an incomplete or malformed message. Input stopped to release held notes."
            }
            _ => "MIDI input was closed. Scan again to reconnect.",
        }
        .into()
    }
}

fn stop(state: &AtomicU8, failure: Failure) {
    // Keep the first failure and make every subsequent callback a no-op.
    let _ = state.compare_exchange(0, failure as u8, Ordering::AcqRel, Ordering::Acquire);
}

type Packet = (u64, [u8; 3]);

pub(super) struct Inbox {
    receiver: Receiver<Packet>,
    state: Arc<AtomicU8>,
    generation: Arc<AtomicU64>,
}

pub(super) struct Producer {
    sender: SyncSender<Packet>,
    state: Arc<AtomicU8>,
    generation: Arc<AtomicU64>,
}

pub(super) fn channel() -> (Inbox, Producer) {
    let (sender, receiver) = mpsc::sync_channel(MAX_PENDING);
    let state = Arc::new(AtomicU8::new(0));
    let generation = Arc::new(AtomicU64::new(0));
    (
        Inbox {
            receiver,
            generation: generation.clone(),
            state: state.clone(),
        },
        Producer {
            sender,
            state,
            generation,
        },
    )
}

impl Inbox {
    #[cfg(target_os = "macos")]
    pub(super) fn next(&self, wait: std::time::Duration) -> Result<Option<Packet>, String> {
        self.check()?;
        let message = match self.receiver.recv_timeout(wait) {
            Ok(message) => Some(message),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(Failure::error(Failure::Retired as u8));
            }
        };
        self.check()?;
        Ok(message)
    }

    pub(super) fn generation(&self) -> &Arc<AtomicU64> {
        &self.generation
    }

    #[cfg(any(target_os = "linux", target_os = "windows", test))]
    pub(super) fn drain(&self, out: &mut Vec<[u8; 3]>) -> Result<(), String> {
        out.clear();
        self.check()?;
        let generation = self.generation().load(Ordering::Acquire);
        for _ in 0..MAX_PENDING {
            match self.receiver.try_recv() {
                Ok((stamp, bytes)) if stamp == generation => out.push(bytes),
                Ok(_) => continue,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.retire();
                    break;
                }
            }
        }
        self.check().inspect_err(|_| out.clear())
    }

    pub(super) fn check(&self) -> Result<(), String> {
        match self.state.load(Ordering::Acquire) {
            0 => Ok(()),
            code => Err(Failure::error(code)),
        }
    }

    pub(super) fn retire(&self) {
        stop(&self.state, Failure::Retired);
    }
}

impl Drop for Inbox {
    fn drop(&mut self) {
        self.retire();
    }
}

impl Drop for Producer {
    fn drop(&mut self) {
        // A backend handler can disappear with a full queue. Revoke even
        // if the next bounded drain would not yet observe disconnection.
        stop(&self.state, Failure::Retired);
    }
}

impl Producer {
    pub(super) fn receive(&self, bytes: &[u8]) {
        // Capture ownership at callback entry, before parsing or queueing.
        let generation = self.generation.load(Ordering::Acquire);
        if self.state.load(Ordering::Acquire) != 0 {
            return;
        }
        let Some(&status) = bytes.first() else {
            return;
        };
        if status == 0xff {
            if bytes.len() == 1 {
                self.push(generation, [0xff, 0, 0]);
            } else {
                stop(&self.state, Failure::Malformed);
            }
            return;
        }
        let kind = status & 0xf0;
        if !matches!(kind, 0x80 | 0x90 | 0xb0) {
            return;
        }
        let &[status, data1, data2] = bytes else {
            stop(&self.state, Failure::Malformed);
            return;
        };
        if data1 > 127 || data2 > 127 {
            stop(&self.state, Failure::Malformed);
        } else if kind != 0xb0 || matches!(data1, 120 | 123) {
            self.push(generation, [status, data1, data2]);
        }
    }

    fn push(&self, generation: u64, message: [u8; 3]) {
        if self.sender.try_send((generation, message)).is_err() {
            stop(&self.state, Failure::Overflow);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_note_order_repeats_raw_channel_panics_and_reset() {
        let (inbox, source) = channel();
        for packet in [
            &[0xf8][..],
            &[0x92, 60, 100],
            &[0xb2, 64, 127],
            &[0x92, 60, 100],
            &[0x82, 60, 5],
            &[0x92, 61, 0],
            &[0xb3, 120, 0],
            &[0xb2, 123, 0],
            &[0xff],
        ] {
            source.receive(packet);
        }
        let mut output = vec![[0x90, 99, 100]];
        inbox.drain(&mut output).unwrap();
        assert_eq!(
            output,
            [
                [0x92, 60, 100],
                [0x92, 60, 100],
                [0x82, 60, 5],
                [0x92, 61, 0],
                [0xb3, 120, 0],
                [0xb2, 123, 0],
                [0xff, 0, 0],
            ]
        );
        inbox.drain(&mut output).unwrap();
        assert!(output.is_empty());
    }

    #[test]
    fn full_queue_is_bounded_and_overflow_revokes_without_more_input() {
        let (inbox, source) = channel();
        let mut output = Vec::new();
        for _ in 0..MAX_PENDING {
            source.receive(&[0x90, 60, 100]);
        }
        inbox.drain(&mut output).unwrap();
        assert_eq!(output.len(), MAX_PENDING);
        for _ in 0..=MAX_PENDING {
            source.receive(&[0x80, 60, 0]);
        }
        let error = inbox.drain(&mut output).unwrap_err();
        assert!(error.contains("messages were lost"));
        assert!(output.is_empty());
        source.receive(&[0x90, 60, 100]);
        assert_eq!(inbox.drain(&mut output).unwrap_err(), error);
        assert!(output.is_empty());
    }

    #[test]
    fn malformed_note_discards_pending_input() {
        let (inbox, source) = channel();
        source.receive(&[0x90, 60, 100]);
        source.receive(&[0x80, 60]);
        let mut output = Vec::new();
        assert!(inbox.drain(&mut output).unwrap_err().contains("malformed"));
        assert!(output.is_empty());
    }

    #[test]
    fn retired_callbacks_cannot_feed_a_replacement_connection() {
        let (old_inbox, old_source) = channel();
        old_source.receive(&[0x90, 60, 100]);
        old_inbox.retire();
        let (inbox, source) = channel();
        old_source.receive(&[0x90, 61, 100]);
        let mut output = Vec::new();
        assert!(old_inbox.drain(&mut output).is_err());
        drop(old_inbox);
        old_source.receive(&[0x90, 62, 100]);
        source.receive(&[0x90, 63, 100]);
        inbox.drain(&mut output).unwrap();
        assert_eq!(output, [[0x90, 63, 100]]);
    }

    #[test]
    fn route_change_filters_queued_and_late_callbacks_without_touching_other_inputs() {
        let (input, source) = channel();
        let (other, second) = channel();
        source.receive(&[0x90, 60, 90]);
        second.receive(&[0x90, 61, 90]);
        input.generation().store(1, Ordering::Release);
        source.push(0, [0x80, 60, 0]);
        source.receive(&[0x90, 62, 90]);
        let mut output = Vec::new();
        input.drain(&mut output).unwrap();
        assert_eq!(output, [[0x90, 62, 90]]);
        other.drain(&mut output).unwrap();
        assert_eq!(output, [[0x90, 61, 90]]);
    }

    #[test]
    fn callback_disappearance_discards_the_batch() {
        let (input, source) = channel();
        source.receive(&[0x90, 60, 90]);
        drop(source);
        let mut output = Vec::new();
        assert!(input.drain(&mut output).is_err());
        assert!(output.is_empty());
    }
}
