//! Map an authored clip's timeline interval to the visible source passage.
use super::AudioClipMediaView;
use std::ops::Range;

impl AudioClipMediaView {
    /// Source seconds for one timeline interval, split at most once on a legacy loop.
    pub fn source_ranges(
        &self,
        progress: Range<f64>,
        elapsed: Range<f64>,
        recording_duration: f64,
    ) -> [Option<Range<f64>>; 2] {
        let empty = [None, None];
        if !recording_duration.is_finite() || recording_duration <= 0. {
            return empty;
        }
        let start = self.source_start_seconds;
        if let Some(end) = self.source_end_seconds {
            let length = end - start;
            if length <= 0. || !length.is_finite() {
                return empty;
            }
            let (from, to) = if self.synchronized {
                (progress.start * length, progress.end * length)
            } else {
                (elapsed.start, elapsed.end)
            };
            let within_pass = from.max(0.)..to.min(length);
            if within_pass.is_empty() {
                return empty;
            }
            let source = if self.reverse {
                end - within_pass.end..end - within_pass.start
            } else {
                start + within_pass.start..start + within_pass.end
            };
            return [bounded(source, recording_duration), None];
        }
        if elapsed.is_empty() {
            return empty;
        }

        let wrap = |range| {
            bounded(
                if self.reverse {
                    let range: Range<f64> = range;
                    recording_duration - range.end..recording_duration - range.start
                } else {
                    range
                },
                recording_duration,
            )
        };
        if !self.looping {
            return [wrap(start + elapsed.start..start + elapsed.end), None];
        }

        let span = elapsed.end - elapsed.start;
        if span >= recording_duration {
            return [Some(0. ..recording_duration), None];
        }
        let from = (start.rem_euclid(recording_duration)
            + elapsed.start.rem_euclid(recording_duration))
        .rem_euclid(recording_duration);
        let to = from + span;
        [
            wrap(from..to.min(recording_duration)),
            wrap(0. ..to - recording_duration),
        ]
    }
}

fn bounded(range: Range<f64>, duration: f64) -> Option<Range<f64>> {
    if range.start.is_nan() || range.end.is_nan() {
        return None;
    }
    let within = range.start.max(0.)..range.end.min(duration);
    (!within.is_empty()).then_some(within)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(start: f64) -> AudioClipMediaView {
        AudioClipMediaView {
            path: "source.wav".into(),
            source_start_seconds: start,
            source_end_seconds: None,
            synchronized: false,
            speed_mode: super::super::AudioClipSpeedMode::Original,
            source_bpm: None,
            reverse: false,
            looping: true,
            fade_in_seconds: 0.,
            fade_out_seconds: 0.,
        }
    }

    #[test]
    fn legacy_loop_wraps_the_full_recording_even_for_offsets_past_eof() {
        for start in [3.5, 7.5] {
            let mut media = view(start);
            assert_eq!(
                media.source_ranges(0. ..0.25, 0. ..1., 4.),
                [Some(3.5..4.), Some(0. ..0.5)]
            );
            assert_eq!(
                media.source_ranges(0. ..0.25, 0. ..5., 4.),
                [Some(0. ..4.), None]
            );
            media.reverse = true;
            assert_eq!(
                media.source_ranges(0. ..0.25, 0. ..1., 4.),
                [Some(0. ..0.5), Some(3.5..4.)]
            );
        }
    }

    #[test]
    fn finite_excerpts_use_tempo_or_sync_and_stop_at_their_authored_ends() {
        let mut media = view(1.);
        assert_eq!(
            media.source_ranges(0. ..0.25, 0. ..1., 4.),
            [Some(1. ..2.), None]
        );
        media.looping = false;
        assert_eq!(media.source_ranges(0. ..0.25, 3. ..4., 4.), [None, None]);
        media.source_end_seconds = Some(3.);
        media.reverse = true;
        assert_eq!(
            media.source_ranges(0. ..0.25, 1. ..3., 4.),
            [Some(1. ..2.), None]
        );
        media.synchronized = true;
        assert_eq!(
            media.source_ranges(0. ..0.25, 1. ..3., 4.),
            [Some(2.5..3.), None]
        );
    }
}
