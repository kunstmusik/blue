//! Bounded Score sample readers. Timing follows Electron's AudioClip excerpt
//! contract. DSP uses stock Csound GEN01, mincer and linear interpolation.
//! See Csound's analysis wrap and hop behavior at
//! <https://csound.com/manual/opcodes/mincer/>.
use super::{
    CompileError, Generation, GenericInstrument, finite, number, render_host::append_track_fades,
};
use crate::project::{
    AudioClipSpeedMode,
    audio_clip::{BoundedTrackAudio, TrackFades},
    host::AudioSource,
    opcode::OpcodeList,
};
use crate::time::TimeContext;
use std::{fmt::Write, ops::Range};

pub(super) const PATH: &str = "/blueData/score/trackLayerGroup/tracks/track/audioClip/audioTiming";
pub(super) const MAX_STRETCH_SAMPLES: u64 = 1 << 24;
const MAX_GEN01_PATH_BYTES: usize = 511;
const MAX_FFT_FRAMES: u64 = 1024;
const MIN_FFT_FRAMES: u64 = 128;
const DECIMATION: u64 = 4;
const MINCER_OPCODE: &str = "BlueScoreSyncMincer";

impl Generation<'_, '_> {
    pub(super) fn stretched_voice(
        &mut self,
        source: BoundedTrackAudio<'_>,
        mode: AudioClipSpeedMode,
        media: &AudioSource,
        post: &str,
    ) -> Result<String, CompileError> {
        let repitch = mode == AudioClipSpeedMode::Repitch;
        let start = source.source.offset;
        let end = source
            .source_end
            .expect("synchronized clip owns a source end");
        let rate = f64::from(media.sample_rate);
        let from = (start * rate).round();
        let to = (end * rate).round();
        if !(0. ..=f64::from(i32::MAX)).contains(&from) || to <= from || to > media.frames as f64 {
            return Err(CompileError::new(
                PATH,
                "Select a nonempty excerpt within the verified recording.",
            ));
        }
        if media.path.len() > MAX_GEN01_PATH_BYTES {
            return Err(CompileError::new(
                PATH,
                "Relink the recording from a shorter path for Csound GEN01.",
            ));
        }
        let frames = (to - from) as u64;
        let fft = if frames >= 2 * MAX_FFT_FRAMES {
            MAX_FFT_FRAMES
        } else {
            frames.next_power_of_two() / 2
        };
        if !repitch && fft < MIN_FFT_FRAMES {
            return Err(CompileError::new(
                PATH,
                "Select a longer source excerpt for pitch-preserving Sync.",
            ));
        }
        // The circular analysis table uses a shared silent gap. Read-ahead at
        // the end and wrapped read-behind at the beginning both land here.
        // mincer's interpolated window spans FFT * source rate / output rate.
        let padding = if repitch {
            0
        } else {
            (fft as f64 * (rate / self.sample_rate).max(1.)).ceil() as u64
        };
        let budget_error =
            || CompileError::new(PATH, "The render exceeds the AudioClip table budget.");
        let length = frames.checked_add(padding).ok_or_else(budget_error)?;
        let samples = length
            .checked_add(1) // GEN01 guard point
            .and_then(|length| length.checked_mul(u64::from(media.channels)))
            .ok_or_else(budget_error)?;
        self.stretch_samples = self
            .stretch_samples
            .checked_sub(samples)
            .ok_or_else(budget_error)?;

        let path = media.path.replace('$', "\\$");
        let mut body = format!(
            "SRecording = \"{path}\"\n\
             iRate filesr SRecording\n\
             iChannels filenchnls SRecording\n\
             iFileSeconds filelen SRecording\n\
             if iRate != {} || iChannels != {} || round(iFileSeconds * iRate) < {to} then\n\
                 prints \"AudioClip source layout changed after generation.\\n\"\n\
                 exitnow -1\n\
             endif\n\
             aClipTime line p4, 1, p4 + 1\n\
             aClipRemaining limit (p5 - aClipTime) * sr, 0, 1\n",
            media.sample_rate, media.channels,
        );
        let seek = number(from / rate);
        if repitch {
            writeln!(
                body,
                "aReadFrame limit aClipTime * {frames} / p5, 0, {}\n\
                 aReadFloor = int(aReadFrame)\n\
                 aReadNext limit aReadFloor + 1, 0, {}\n\
                 aReadFraction = aReadFrame - aReadFloor",
                frames - 1,
                frames - 1,
            )
            .unwrap();
        } else {
            writeln!(
                body,
                "if ceil({fft} * max(1, iRate / sr)) > {padding} then\n\
                     prints \"AudioClip Sync output sample rate is lower than the compiled rate.\\n\"\n\
                     exitnow -1\n\
                 endif\n\
                 iLocalBlock = min(ksmps, {})\n\
                 while ksmps % iLocalBlock != 0 do\n\
                     iLocalBlock -= 1\n\
                 od\n\
                 aCursor limit aClipTime * {frames} / (p5 * iRate), 0, ({} / iRate)",
                fft / DECIMATION,
                frames - 1,
            )
            .unwrap();
        }
        for channel in 1..=media.channels {
            let id = self.lines.next_audio_table().ok_or_else(|| {
                CompileError::new(
                    PATH,
                    "AudioClip requires an available timeline table number.",
                )
            })?;
            self.stretch_tables.push(id);
            // Separate mono tables keep interpolation and analysis independent.
            writeln!(
                body,
                "iClipOccupied{channel} ftexists {id}\n\
                 if iClipOccupied{channel} != 0 then\n\
                     prints \"AudioClip table {id} already in use.\\n\"\n\
                     exitnow -1\n\
                 endif\n\
                 iClipTable{channel} ftgen {id}, 0, -{length}, -1, SRecording, {seek}, 0, {channel}\n\
                 ftfree iClipTable{channel}, 1",
            )
            .unwrap();
            if repitch {
                writeln!(
                    body,
                    "aClipFirst{channel} table aReadFloor, iClipTable{channel}\n\
                     aClipNext{channel} table aReadNext, iClipTable{channel}\n\
                     aChannel{channel} = aClipFirst{channel} + aReadFraction * (aClipNext{channel} - aClipFirst{channel})",
                )
                .unwrap();
            } else {
                // GEN01 can read past the selected source end when allocating
                // the gap. Replace those samples before mincer can see them.
                writeln!(
                    body,
                    "iPad{channel} = {frames}\n\
                     while iPad{channel} <= {length} do\n\
                         tableiw 0, iPad{channel}, iClipTable{channel}\n\
                         iPad{channel} += 1\n\
                     od\n\
                     aChannel{channel} {MINCER_OPCODE} aCursor, iClipTable{channel}, {fft}, iLocalBlock",
                )
                .unwrap();
            }
            writeln!(body, "aChannel{channel} *= aClipRemaining").unwrap();
        }
        append_track_fades(&mut body, media.channels, source.fades, "p5");
        writeln!(body, "{post}").unwrap();
        let mut voice = GenericInstrument::audio(source.source.name, body);
        if !repitch {
            // mincer reapplies sample-rate conversion on each hop in one
            // opcode block. Keep at most one hop per block inside the UDO so
            // the rest of the voice stays at the orchestra block size.
            voice.opcodes = OpcodeList::generated(
                MINCER_OPCODE,
                "a",
                "aiii",
                format!(
                    "aCursor, iTable, iFft, iLocalBlock xin\n\
                     setksmps iLocalBlock\n\
                     aSignal mincer aCursor, 1, 1, iTable, 1, iFft, {DECIMATION}\n\
                     xout aSignal"
                ),
            );
        }
        self.reserve(&voice)
    }
}

pub(super) fn score_fields(
    clock: &TimeContext,
    pass: Range<f64>,
    entry: f64,
    fades: TrackFades,
) -> Result<Vec<String>, CompileError> {
    let seconds_per_beat = clock
        .tempo
        .constant_seconds_per_beat(pass.start, pass.end)
        .ok_or_else(|| {
            CompileError::new(
                PATH,
                "Use a constant project tempo over the AudioClip pass.",
            )
        })?;
    let pass_seconds = finite((pass.end - pass.start) * seconds_per_beat)?;
    if pass_seconds <= 0. || fades.fade_in + fades.fade_out > pass_seconds + 1e-9 {
        return Err(CompileError::new(
            PATH,
            "The fades must fit within a positive AudioClip pass.",
        ));
    }
    let entry = finite((entry - pass.start) * seconds_per_beat)?;
    Ok(vec![number(entry), number(pass_seconds)])
}
