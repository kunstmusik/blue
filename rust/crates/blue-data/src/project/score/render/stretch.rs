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
use serde::Serialize;
use std::{fmt::Write, ops::Range};

pub(super) const PATH: &str = "/blueData/score/trackLayerGroup/tracks/track/audioClip/audioTiming";
pub(super) const MAX_STRETCH_SAMPLES: u64 = 1 << 24;
const MAX_GEN01_PATH_BYTES: usize = 511;
const MAX_FFT_FRAMES: u64 = 1024;
const MIN_FFT_FRAMES: u64 = 128;
const DECIMATION: u64 = 4;
const MINCER_OPCODE: &str = "BlueScoreSyncMincer";

#[derive(Clone, Copy, Debug, PartialEq)]
struct Layout {
    from: f64,
    to: f64,
    frames: u64,
    fft: u64,
    padding: u64,
    length: u64,
    samples: u64,
    repitch: bool,
}

impl Layout {
    fn qualify(
        mode: AudioClipSpeedMode,
        start: f64,
        end: f64,
        media: &AudioSource,
        output_sample_rate: f64,
    ) -> Result<Self, CompileError> {
        let repitch = mode == AudioClipSpeedMode::Repitch;
        let rate = f64::from(media.sample_rate);
        let from = (start * rate).round();
        let to = (end * rate).round();
        if !(0. ..=f64::from(i32::MAX)).contains(&from) || to <= from || to > media.frames as f64 {
            return Err(CompileError::new(
                PATH,
                "Select a nonempty excerpt within the verified recording.",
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
            (fft as f64 * (rate / output_sample_rate).max(1.)).ceil() as u64
        };
        let length = frames.checked_add(padding).ok_or_else(budget_error)?;
        let samples = length
            .checked_add(1) // GEN01 guard point
            .and_then(|length| length.checked_mul(u64::from(media.channels)))
            .ok_or_else(budget_error)?;
        Ok(Self {
            from,
            to,
            frames,
            fft,
            padding,
            length,
            samples,
            repitch,
        })
    }
}

fn budget_error() -> CompileError {
    CompileError::new(PATH, "The render exceeds the AudioClip table budget.")
}

fn qualify_path(path: &str) -> Result<(), CompileError> {
    if path.is_empty() || path.chars().any(char::is_control) {
        return Err(CompileError::new(PATH, "Invalid AudioClip recording path."));
    }
    if path.len() > MAX_GEN01_PATH_BYTES {
        return Err(CompileError::new(
            PATH,
            "Relink the recording from a shorter path for Csound GEN01.",
        ));
    }
    Ok(())
}

/// Private one-pass render recipe for a calibrated Score excerpt. It makes
/// no host calls and writes no files. The caller supplies an immutable copy
/// of the recording and owns rendering, verification and cleanup.
#[derive(Clone, Debug, PartialEq)]
pub struct PreparedTrackStretch {
    pub output_sample_rate: u32,
    pub output_ksmps: u32,
    pub output_frames: u64,
    pub channels: u32,
    source_rate: u32,
    source_frames: u64,
    reference_level: f64,
    seconds: f64,
    layout: Layout,
}

// JS consumers can inspect the exact source range and speed mode. The
// dry CSD and engine-side materialization remain native responsibilities.
impl Serialize for PreparedTrackStretch {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut s = serializer.serialize_struct("PreparedTrackStretch", 7)?;
        s.serialize_field("outputSampleRate", &self.output_sample_rate)?;
        s.serialize_field("outputKsmps", &self.output_ksmps)?;
        s.serialize_field("outputFrames", &self.output_frames)?;
        s.serialize_field("channels", &self.channels)?;
        s.serialize_field(
            "mode",
            if self.layout.repitch {
                "repitch"
            } else {
                "sync"
            },
        )?;
        s.serialize_field("sourceStartFrame", &(self.layout.from as u64))?;
        s.serialize_field("sourceEndFrame", &(self.layout.to as u64))?;
        s.end()
    }
}

impl PreparedTrackStretch {
    pub(in crate::project) fn new(
        source_bounds: Range<f64>,
        mode: AudioClipSpeedMode,
        media: &AudioSource,
        output: (u32, u32, f64),
        span: (f64, u64),
    ) -> Result<Self, CompileError> {
        let (output_sample_rate, output_ksmps, reference_level) = output;
        let (seconds, output_frames) = span;
        let layout = Layout::qualify(
            mode,
            source_bounds.start,
            source_bounds.end,
            media,
            f64::from(output_sample_rate),
        )?;
        if layout.samples > MAX_STRETCH_SAMPLES {
            return Err(budget_error());
        }
        Ok(Self {
            output_sample_rate,
            output_ksmps,
            output_frames,
            channels: media.channels,
            source_rate: media.sample_rate,
            source_frames: media.frames,
            reference_level,
            seconds,
            layout,
        })
    }

    /// Generate the same stretch reader used by the ordinary CSD in an
    /// isolated, dry orchestra. No project instruments or opcodes are run.
    pub fn compile(&self, immutable_source_path: &str) -> Result<String, CompileError> {
        let path = immutable_source_path
            .replace('\\', "/")
            .replace('"', "\\\"");
        qualify_path(&path)?;
        let media = AudioSource {
            path,
            channels: self.channels,
            seconds: self.source_frames as f64 / f64::from(self.source_rate),
            sample_rate: self.source_rate,
            frames: self.source_frames,
        };
        let (tables, post) = match self.channels {
            1 => (&[1][..], "out aChannel1"),
            2 => (&[1, 2][..], "outs aChannel1, aChannel2"),
            _ => {
                return Err(CompileError::new(
                    PATH,
                    "Prepared stretch requires mono or stereo audio.",
                ));
            }
        };
        let fades = TrackFades {
            fade_in: 0.,
            fade_out: 0.,
            in_type: "Linear",
            out_type: "Linear",
        };
        let instrument = voice("Prepared stretch", &media, self.layout, tables, fades, post);
        // Give the worker enough time to emit the rounded final sample. The
        // host bounds control-block padding before exposing the private WAV.
        let block = u64::from(self.output_ksmps);
        if block == 0 || self.output_sample_rate == 0 || self.output_frames == 0 {
            return Err(CompileError::new(
                PATH,
                "Invalid prepared stretch output profile.",
            ));
        }
        let frames = self
            .output_frames
            .div_ceil(block)
            .checked_mul(block)
            .ok_or_else(budget_error)?;
        let duration = frames as f64 / f64::from(self.output_sample_rate);
        Ok(format!(
            "<CsoundSynthesizer>\n<CsInstruments>\nsr = {}\nksmps = {}\nnchnls = {}\n0dbfs = {}\n{}\ninstr 1\n{}endin\n</CsInstruments>\n<CsScore>\ni1 0 {} 0 {}\ne\n</CsScore>\n</CsoundSynthesizer>\n",
            self.output_sample_rate,
            self.output_ksmps,
            self.channels,
            number(self.reference_level),
            instrument.opcodes.render(),
            instrument.text,
            number(duration),
            number(self.seconds),
        ))
    }
}

impl Generation<'_, '_> {
    pub(super) fn stretched_voice(
        &mut self,
        source: BoundedTrackAudio<'_>,
        mode: AudioClipSpeedMode,
        media: &AudioSource,
        post: &str,
    ) -> Result<String, CompileError> {
        let end = source
            .source_end
            .expect("synchronized clip owns a source end");
        let layout = Layout::qualify(mode, source.source.offset, end, media, self.sample_rate)?;
        qualify_path(&media.path)?;
        self.stretch_samples = self
            .stretch_samples
            .checked_sub(layout.samples)
            .ok_or_else(budget_error)?;
        let mut tables = Vec::with_capacity(media.channels as usize);
        for _ in 0..media.channels {
            let id = self.lines.next_audio_table().ok_or_else(|| {
                CompileError::new(
                    PATH,
                    "AudioClip requires an available timeline table number.",
                )
            })?;
            self.stretch_tables.push(id);
            tables.push(id);
        }
        self.reserve(&voice(
            source.source.name,
            media,
            layout,
            &tables,
            source.fades,
            post,
        ))
    }
}

fn voice(
    name: &str,
    media: &AudioSource,
    layout: Layout,
    tables: &[u32],
    fades: TrackFades,
    post: &str,
) -> GenericInstrument {
    let Layout {
        from,
        to,
        frames,
        fft,
        padding,
        length,
        repitch,
        ..
    } = layout;
    let rate = f64::from(media.sample_rate);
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
        // A cold analysis window can erase a transient on source frame zero.
        // Start at native pitch and use a smoothstep into running analysis.
        // p4 is elapsed pass time, so a partial entry never replays the head.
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
                 iAttack = min(0.012, p5 / 4, {frames} / (4 * iRate))\n\
                 aAttackFrame limit aClipTime * iRate, 0, {frames} / 4\n\
                 aAttack limit (iAttack - aClipTime) / (0.75 * iAttack), 0, 1\n\
                 aAttack = aAttack * aAttack * (3 - 2 * aAttack)\n\
                 aCursor limit aClipTime * {frames} / (p5 * iRate), 0, ({} / iRate)",
                fft / DECIMATION,
                frames - 1,
            )
            .unwrap();
    }
    for (index, id) in tables.iter().enumerate() {
        let channel = index + 1;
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
                     aStretch{channel} {MINCER_OPCODE} aCursor, iClipTable{channel}, {fft}, iLocalBlock\n\
                     aHead{channel} tablei aAttackFrame, iClipTable{channel}\n\
                     aChannel{channel} = aHead{channel} * aAttack + aStretch{channel} * (1 - aAttack)",
                )
                .unwrap();
        }
        writeln!(body, "aChannel{channel} *= aClipRemaining").unwrap();
    }
    append_track_fades(&mut body, media.channels, fades, "p5");
    writeln!(body, "{post}").unwrap();
    let mut voice = GenericInstrument::audio(name, body);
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
    voice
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
