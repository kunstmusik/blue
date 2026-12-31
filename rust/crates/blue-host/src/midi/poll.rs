//! Loss checks shared by the ALSA and WinMM adapters.
use super::{AMBIGUOUS, inbox};
use std::time::{Duration, Instant};

pub(super) const SOURCE_CHANGED: &str =
    "MIDI input changed or disconnected. Scan again to reconnect.";
const CHECK_INTERVAL: Duration = Duration::from_millis(100);

// Never fall back to a label, ordinal or a different port. Look up only
// this endpoint's label so an unrelated failure cannot retire it.
pub(super) fn select<P>(
    id: &str,
    name: &str,
    ports: impl Iterator<Item = (String, P)>,
    label: impl FnOnce(&P) -> Result<String, String>,
) -> Result<P, String> {
    let mut matches = ports.filter(|(candidate, _)| candidate == id);
    let (_, port) = matches.next().ok_or(SOURCE_CHANGED)?;
    if id.trim().is_empty() || matches.next().is_some() {
        return Err(AMBIGUOUS.into());
    }
    if label(&port)? != name {
        return Err(SOURCE_CHANGED.into());
    }
    Ok(port)
}

pub(super) fn drain(
    inbox: &inbox::Inbox,
    checked_at: &mut Instant,
    out: &mut Vec<[u8; 3]>,
    verify: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    out.clear();
    inbox.check()?;
    if checked_at.elapsed() >= CHECK_INTERVAL {
        verify().inspect_err(|_| inbox.retire())?;
        *checked_at = Instant::now();
    }
    inbox.drain(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_id_and_label_survive_reordering_but_not_reuse_or_duplicates() {
        let resolve = |ports: &[(&str, &str)]| {
            select(
                "B",
                "Piano",
                ports
                    .iter()
                    .enumerate()
                    .map(|(i, (id, _))| (id.to_string(), i)),
                |i| Ok(ports[*i].1.to_owned()),
            )
        };
        assert_eq!(resolve(&[("A", "Piano"), ("B", "Piano")]), Ok(1));
        assert_eq!(resolve(&[("B", "Piano"), ("A", "Piano")]), Ok(0));
        assert_eq!(resolve(&[("B", "Other")]).unwrap_err(), SOURCE_CHANGED);
        assert_eq!(resolve(&[("A", "Piano")]).unwrap_err(), SOURCE_CHANGED);
        assert_eq!(
            resolve(&[("B", "Piano"), ("B", "Other")]).unwrap_err(),
            AMBIGUOUS
        );
        let unnamed = [(String::new(), ())];
        assert_eq!(
            select("", "Piano", unnamed.into_iter(), |_| unreachable!()).unwrap_err(),
            AMBIGUOUS
        );
    }

    #[test]
    fn idle_or_queued_loss_is_terminal_and_does_not_poison_another_source() {
        for queued in [false, true] {
            let (input, source) = inbox::channel();
            let (other, second) = inbox::channel();
            if queued {
                source.receive(&[0x90, 60, 90]);
            }
            let mut output = vec![[0xff, 0, 0]];
            let mut checked = Instant::now() - CHECK_INTERVAL;
            assert_eq!(
                drain(&input, &mut checked, &mut output, || Err(
                    SOURCE_CHANGED.into()
                ))
                .unwrap_err(),
                SOURCE_CHANGED
            );
            assert!(output.is_empty());
            source.receive(&[0x90, 61, 90]);
            assert!(drain(&input, &mut checked, &mut output, || Ok(())).is_err());
            assert!(output.is_empty());
            second.receive(&[0x90, 62, 90]);
            drain(&other, &mut checked, &mut output, || Ok(())).unwrap();
            assert_eq!(output, [[0x90, 62, 90]]);
        }
    }
}
