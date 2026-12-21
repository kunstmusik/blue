use super::{Midi, Scope};
use blue_data::project::{MidiInputEdit, MidiInputScale};
use gpui_kit::*;
use std::{fs, io::Read, path::Path};

const MAX_BYTES: u64 = 1024 * 1024;
const MAX_INTERVALS: usize = 4096;
const MIDI_SCALA_BASE_FREQUENCY: f64 = 261.6255653005986;

impl Midi {
    pub(super) fn choose_scale(
        &mut self,
        scope: &Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.current(scope, window, cx)
            || self
                .pick
                .as_ref()
                .is_some_and(|(_, pending)| pending == scope)
        {
            return;
        }
        self.last_pick += 1;
        let token = self.last_pick;
        self.pick = Some((token, scope.clone()));
        self.error = None;
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Load .scl scale file".into()),
        });
        let scope = scope.clone();
        let executor = cx.background_executor().clone();
        cx.spawn_in(window, async move |view, cx| {
            let selection = selection
                .await
                .map_err(|error| error.to_string())
                .and_then(|result| result.map_err(|error| error.to_string()));
            let result = match selection {
                Ok(Some(paths)) if paths.len() == 1 => {
                    executor
                        .spawn(async move { read(&paths[0]).map(Some) })
                        .await
                }
                Ok(_) => Ok(None),
                Err(error) => Err(error),
            };
            _ = view.update_in(cx, |view, window, cx| {
                view.finish_scale(token, &scope, result, window, cx);
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn finish_scale(
        &mut self,
        token: u64,
        scope: &Scope,
        result: Result<Option<MidiInputScale>, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.pick.as_ref().is_some_and(|(id, _)| *id == token) {
            return;
        }
        self.pick = None;
        cx.notify();
        if !self.current(scope, window, cx) {
            return;
        }
        match result {
            Ok(Some(scale)) => {
                self.apply(
                    scope,
                    MidiInputEdit {
                        scale: Some(scale),
                        ..Default::default()
                    },
                    window,
                    cx,
                );
            }
            Ok(None) => {}
            Err(error) => self.report(error, cx),
        }
    }
}

pub(in crate::workbench) fn read(path: &Path) -> Result<MidiInputScale, String> {
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("scl"))
    {
        return Err("Choose a Scala file with a .scl extension.".into());
    }
    let error = |error| format!("Cannot read Scala file {}: {error}", path.display());
    if !path.metadata().map_err(error)?.is_file() {
        return Err("Choose a regular Scala file.".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(error)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(error)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("The Scala file exceeds 1 MiB.".into());
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| "The Scala file must be UTF-8 text.")?;
    parse(text)
}

/// Match Electron's MIDI Input and Tracker representation. Its degree list contains the
/// stated intervals, including the final one, and uses a fixed octave of two.
/// Piano Roll uses a separate tuning representation with an implicit unison
/// and derives its period from the last record.
pub(super) fn parse(text: &str) -> Result<MidiInputScale, String> {
    let mut lines = text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('!'));
    let name = lines.next().ok_or("Enter a Scala scale description.")?;
    let count = lines
        .next()
        .and_then(|line| line.split_whitespace().next())
        .and_then(|count| count.parse::<usize>().ok())
        .filter(|count| (1..=MAX_INTERVALS).contains(count))
        .ok_or("The Scala file must declare between 1 and 4096 intervals.")?;
    let mut ratios = Vec::with_capacity(count);
    for (index, line) in lines.enumerate() {
        if index >= count {
            return Err("The Scala interval count does not match the file.".into());
        }
        let token = line.split_whitespace().next().unwrap_or_default();
        let ratio = interval(token)
            .filter(|ratio| ratio.is_finite() && *ratio > 0.)
            .ok_or_else(|| format!("Invalid Scala interval {}.", index + 1))?;
        ratios.push(ratio);
    }
    if ratios.len() != count {
        return Err("The Scala interval count does not match the file.".into());
    }
    Ok(MidiInputScale {
        name: name.into(),
        base_frequency: MIDI_SCALA_BASE_FREQUENCY,
        octave: 2.,
        ratios,
    })
}

fn interval(token: &str) -> Option<f64> {
    if let Some((numerator, denominator)) = token.split_once('/') {
        let numerator = numerator
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())?;
        let denominator = denominator
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())?;
        return Some(numerator / denominator);
    }
    let value = token
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())?;
    if token.contains('.') {
        Some(2_f64.powf(value / 1200.))
    } else {
        Some(value)
    }
}
