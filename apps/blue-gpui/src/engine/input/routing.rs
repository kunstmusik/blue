//! The project owns ephemeral focus. Both hardware and on-screen presses
//! resolve against the same mode and the admitted managed input profile.
use blue_data::project::{AssignmentKey, LayerKey, ProjectDocument};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    #[default]
    Focused,
    Direct,
}

impl Mode {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Focused => "Focused Target",
            Self::Direct => "Direct Channel",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FocusedTarget {
    Orchestra(AssignmentKey),
    Track(LayerKey),
}

#[derive(Clone, Default)]
pub(crate) struct Routing(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    mode: Mode,
    target: Option<FocusedTarget>,
    profile: Option<Profile>,
}

pub(crate) type Voice = (AssignmentKey, u32);

struct Profile {
    document: String,
    revision: u32,
    voice: Result<Voice, String>,
}

impl Routing {
    pub(crate) fn mode(&self) -> Mode {
        self.0.lock().map(|state| state.mode).unwrap_or_default()
    }

    pub(crate) fn target(&self) -> Option<FocusedTarget> {
        self.0.lock().ok()?.target.clone()
    }

    pub(crate) fn set_mode(&self, mode: Mode) -> bool {
        self.0
            .lock()
            .is_ok_and(|mut state| std::mem::replace(&mut state.mode, mode) != mode)
    }

    pub(crate) fn focus(&self, target: FocusedTarget) -> bool {
        self.0.lock().is_ok_and(|mut state| {
            if state.target.as_ref() == Some(&target) {
                return false;
            }
            state.target = Some(target);
            true
        })
    }

    pub(crate) fn reconcile(&self, document: &ProjectDocument) {
        if let Ok(mut state) = self.0.lock()
            && state.target.as_ref().is_some_and(|target| match target {
                FocusedTarget::Orchestra(key) => {
                    document.assignment_key(&key.to_opaque_id()).is_none()
                }
                FocusedTarget::Track(key) => document.midi_track_details(key).is_none(),
            })
        {
            state.target = None;
        }
    }

    /// Qualify the current document once for both input panels. The engine
    /// still owns run admission and validates the lease on every attack.
    pub(crate) fn qualified_voice(&self, document: &ProjectDocument) -> Result<Voice, String> {
        let id = document.document_id();
        let revision = document.revision();
        if let Some(profile) = self
            .0
            .lock()
            .map_err(|_| "MIDI routing is unavailable.")?
            .profile
            .as_ref()
            .filter(|profile| profile.document == id && profile.revision == revision)
        {
            return profile.voice.clone();
        }
        let voice = document
            .midi_input_assignment()
            .map_err(|error| error.to_string());
        self.0
            .lock()
            .map_err(|_| "MIDI routing is unavailable.")?
            .profile = Some(Profile {
            document: id.to_owned(),
            revision,
            voice: voice.clone(),
        });
        voice
    }

    pub(crate) fn physical_status(&self, document: &ProjectDocument) -> String {
        let mode = self.mode();
        let voice = self.qualified_voice(document);
        let reason = match self.resolve_voice(voice.as_ref().map_err(String::as_str), None) {
            Ok(channel) if mode == Mode::Direct => format!("Accepts Channel {channel}."),
            Ok(_) => "Accepts all channels for the focused Orchestra assignment.".into(),
            Err(reason) => reason,
        };
        format!("Routing: {}. {reason}", mode.label())
    }

    pub(crate) fn resolve(&self, voice: &Voice, channel: u8) -> Result<u32, String> {
        if !(1..=16).contains(&channel) {
            return Err("MIDI channel is out of range.".into());
        }
        self.resolve_voice(Ok(voice), Some(channel))
    }

    fn resolve_voice(
        &self,
        voice: Result<&Voice, &str>,
        channel: Option<u8>,
    ) -> Result<u32, String> {
        let state = self.0.lock().map_err(|_| "MIDI routing is unavailable.")?;
        match (state.mode, &state.target) {
            (Mode::Direct, _) => {
                let &(_, instrument) = voice?;
                if !(1..=16).contains(&instrument) {
                    return Err(format!(
                        "Instrument {instrument} has no direct MIDI channel. Use Focused Target."
                    ));
                }
                if let Some(channel) = channel
                    && instrument != u32::from(channel)
                {
                    return Err(format!("Channel {channel} has no input instrument."));
                }
                Ok(instrument)
            }
            (Mode::Focused, Some(FocusedTarget::Orchestra(target))) => {
                let (assignment, instrument) = voice?;
                if target == assignment {
                    Ok(*instrument)
                } else {
                    Err("The focused Orchestra assignment is unavailable in Project Audio.".into())
                }
            }
            (Mode::Focused, Some(FocusedTarget::Track(_))) => {
                Err("Track instruments are unavailable in Project Audio.".into())
            }
            (Mode::Focused, None) => Err("No focused instrument.".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_status_distinguishes_no_focus_from_an_out_of_range_direct_instrument() {
        let xml = include_str!("../../../../../rust/fixtures/scheduled-piano-roll.blue")
            .replace("arrangementId=\"1\"", "arrangementId=\"19\"");
        let mut document = ProjectDocument::default();
        assert!(document.load_xml(&xml, "midi.blue", "midi-routing").ok);
        let routing = Routing::default();
        assert_eq!(
            routing.physical_status(&document),
            "Routing: Focused Target. No focused instrument."
        );

        routing.set_mode(Mode::Direct);
        assert_eq!(
            routing.physical_status(&document),
            "Routing: Direct Channel. Instrument 19 has no direct MIDI channel. Use Focused Target."
        );
        let voice = routing.qualified_voice(&document).unwrap();
        assert!(routing.resolve(&voice, 1).is_err());

        routing.focus(FocusedTarget::Orchestra(voice.0.clone()));
        routing.set_mode(Mode::Focused);
        assert_eq!(routing.resolve(&voice, 7), Ok(19));
        assert_eq!(
            routing.physical_status(&document),
            "Routing: Focused Target. Accepts all channels for the focused Orchestra assignment."
        );
    }
}
