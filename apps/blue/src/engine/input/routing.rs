//! The project owns ephemeral focus. Both hardware and on-screen presses
//! resolve against the same mode and the admitted managed input profile.
use super::{LiveTargets, MidiTarget};
use blue_data::project::{AssignmentKey, LayerKey, OrchestraInputTarget, ProjectDocument};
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

#[derive(Clone)]
struct Profile {
    document: String,
    revision: u32,
    voice: Result<Voice, String>,
    live_only: Option<Result<LiveTargets, String>>,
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

    fn cached_profile(&self, document: &ProjectDocument) -> Result<Profile, String> {
        let id = document.document_id();
        let revision = document.revision();
        {
            let guard = self.0.lock().map_err(|_| "MIDI routing is unavailable.")?;
            if let Some(profile) = guard
                .profile
                .as_ref()
                .filter(|profile| profile.document == id && profile.revision == revision)
            {
                return Ok(profile.clone());
            }
        }
        let voice = document
            .midi_input_assignment()
            .map_err(|error| error.to_string());
        let live_only = voice.is_err().then(|| {
            document
                .prepare_live_input()
                .map(|score| LiveTargets::from_startup(&score.startup.midi_instrument_targets))
                .map_err(|error| error.to_string())
        });
        let profile = Profile {
            document: id.to_owned(),
            revision,
            voice,
            live_only,
        };
        self.0
            .lock()
            .map_err(|_| "MIDI routing is unavailable.")?
            .profile = Some(profile.clone());
        Ok(profile)
    }

    /// Qualify the current document once for both input panels. The engine
    /// still owns run admission and validates the lease on every attack.
    pub(crate) fn qualified_voice(&self, document: &ProjectDocument) -> Result<Voice, String> {
        self.cached_profile(document)?.voice
    }

    pub(crate) fn physical_status(
        &self,
        document: &ProjectDocument,
        port: Option<&super::Port>,
    ) -> String {
        let mode = self.mode();
        if let Some(port) = port.filter(|port| port.ready()) {
            // Report the same admission decision as an incoming note. A
            // renumbered assignment can still sound at its installed number.
            let reason = match mode {
                Mode::Direct => self.direct_status(document, port),
                Mode::Focused => match self.resolve_active(document, port, 1) {
                    Err(reason) => reason,
                    Ok(_) if matches!(self.target(), Some(FocusedTarget::Track(_))) => {
                        "Accepts all channels for the focused Track instrument.".into()
                    }
                    Ok(_) => "Accepts all channels for the focused Orchestra assignment.".into(),
                },
            };
            return format!("Routing: {}. {reason}", mode.label());
        }
        let Profile {
            voice, live_only, ..
        } = match self.cached_profile(document) {
            Ok(profile) => profile,
            Err(reason) => return format!("Routing: {}. {reason}", mode.label()),
        };
        if voice.is_err() {
            let reason = match live_only {
                Some(Ok(targets)) if !targets.is_empty() => {
                    "Power Project Audio to make available instruments playable.".into()
                }
                Some(Ok(_)) => "No enabled playable instruments are available.".into(),
                Some(Err(reason)) => reason,
                None => "Power Project Audio to make available instruments playable.".into(),
            };
            return format!("Routing: {}. {reason}", mode.label());
        }
        let reason = match self.resolve_voice(voice.as_ref().map_err(String::as_str), None) {
            Ok(channel) if mode == Mode::Direct => format!("Accepts Channel {channel}."),
            Ok(_) => "Accepts all channels for the focused Orchestra assignment.".into(),
            Err(reason) => reason,
        };
        format!("Routing: {}. {reason}", mode.label())
    }

    fn direct_status(&self, document: &ProjectDocument, port: &super::Port) -> String {
        let mut direct = Vec::new();
        let mut moved = false;
        for channel in 1..=16 {
            match self.resolve_active(document, port, channel) {
                Ok(_) => direct.push(channel.to_string()),
                Err(reason) => moved |= reason == super::MOVED,
            }
        }
        match direct.as_slice() {
            [] if moved => super::MOVED.into(),
            [] => {
                // Preserve the more specific scheduled-profile diagnostic,
                // for example when the instrument number is outside 1–16.
                if port.live_only_targets().is_none()
                    && let Err(reason) = self
                        .qualified_voice(document)
                        .and_then(|voice| self.resolve_voice(Ok(&voice), None))
                {
                    return reason;
                }
                "No direct MIDI channel (1–16) is available. Use Focused Target.".into()
            }
            [channel] => format!("Accepts Channel {channel}."),
            channels => format!("Accepts Channels {}.", channels.join(", ")),
        }
    }

    pub(crate) fn resolve(&self, voice: &Voice, channel: u8) -> Result<u32, String> {
        if !(1..=16).contains(&channel) {
            return Err("MIDI channel is out of range.".into());
        }
        self.resolve_voice(Ok(voice), Some(channel))
    }

    pub(crate) fn resolve_active(
        &self,
        document: &ProjectDocument,
        port: &super::Port,
        channel: u8,
    ) -> Result<MidiTarget, String> {
        if !(1..=16).contains(&channel) {
            return Err("Choose a MIDI channel from 1 to 16.".into());
        }
        // The engine keeps the numbers it loaded. A focused instrument is
        // found by identity, and no number that changed hands is played.
        let (direct, focused) = {
            let state = self.0.lock().map_err(|_| "MIDI routing is unavailable.")?;
            let focused = match (state.mode, &state.target) {
                (Mode::Focused, Some(FocusedTarget::Orchestra(key))) => Some(key.clone()),
                _ => None,
            };
            (state.mode == Mode::Direct, focused)
        };
        let targets = port.live_only_targets();
        if let Some(installed) = focused.as_ref().and_then(|key| port.installed(key)) {
            let available = |target: &MidiTarget| {
                targets.as_ref().is_none_or(|targets| match target {
                    MidiTarget::Number(number) => targets.orchestra_numeric.contains(number),
                    MidiTarget::Named(name) => targets.orchestra_named.contains(name),
                })
            };
            return installed
                .filter(available)
                .ok_or_else(|| super::MOVED.into());
        }
        if direct && port.moved(&MidiTarget::Number(channel.into())) {
            return Err(super::MOVED.into());
        }
        let Some(targets) = targets else {
            return self
                .resolve(&self.qualified_voice(document)?, channel)
                .map(MidiTarget::Number);
        };
        let state = self.0.lock().map_err(|_| "MIDI routing is unavailable.")?;
        match (state.mode, &state.target) {
            (Mode::Direct, _) => {
                let number = u32::from(channel);
                targets
                    .orchestra_numeric
                    .contains(&number)
                    .then_some(MidiTarget::Number(number))
                    .ok_or_else(|| format!("Channel {channel} has no input instrument."))
            }
            (Mode::Focused, Some(FocusedTarget::Orchestra(key))) => {
                match document.orchestra_input_target(key) {
                    Some(OrchestraInputTarget::Number(number))
                        if targets.orchestra_numeric.contains(&number) =>
                    {
                        Ok(MidiTarget::Number(number))
                    }
                    Some(OrchestraInputTarget::Named(name))
                        if targets.orchestra_named.contains(&name) =>
                    {
                        Ok(MidiTarget::Named(name))
                    }
                    _ => Err(
                        "The focused Orchestra assignment is unavailable in Project Audio.".into(),
                    ),
                }
            }
            (Mode::Focused, Some(FocusedTarget::Track(key))) => document
                .track_input_id(key)
                .and_then(|id| targets.tracks.get(id).copied())
                .map(MidiTarget::Number)
                .ok_or_else(|| {
                    "The focused Track instrument is unavailable in Project Audio.".into()
                }),
            (Mode::Focused, None) => Err("No focused instrument.".into()),
        }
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
pub(crate) fn test_track_input() -> (ProjectDocument, super::Port, super::Performer) {
    let mut doc = ProjectDocument::default();
    assert!(
        doc.load_xml(
            &crate::test_support::midi_tracks(),
            "same.blue",
            "track-focus"
        )
        .ok
    );
    let score = doc.prepare_live_input().unwrap();
    let targets = LiveTargets::from_startup(&score.startup.midi_instrument_targets);
    let port = super::Port::default();
    let worker = super::Performer::live_only(port.clone(), targets);
    (doc, port, worker)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_focus_routes_future_attacks_without_retargeting_a_held_key() {
        use std::sync::atomic::Ordering;
        let (doc, port, _worker) = test_track_input();
        let groups = doc.keyed_score_timeline();
        let target = |i: usize| FocusedTarget::Track(groups[0].layers[i].key.clone());
        let routing = Routing::default();
        let targets = port.live_only_targets().unwrap();
        let (first, second) = (targets.tracks["one"], targets.tracks["two"]);
        assert_ne!(first, second);
        let attack = |number| {
            let resolved = routing.resolve_active(&doc, &port, 1).unwrap();
            assert_eq!(resolved, MidiTarget::Number(number));
            port.press_midi(resolved, 60, 440., 0.2).unwrap()
        };
        assert!(routing.focus(target(0)));
        let held = attack(first);
        let live = held.0.clone();
        assert!(routing.focus(target(1)));
        assert!(!routing.focus(target(1)));
        assert!(held.active());
        drop(held);
        assert!(!live.load(Ordering::Acquire));
        let next = attack(second);
        assert!(next.active());
        assert_eq!(port.queued_notes().len(), 2);
    }

    #[test]
    fn physical_status_follows_installed_identity_and_admitted_channels_after_renumber() {
        use super::super::{MOVED, Performer, Port};
        use blue_data::project::{ArrangementEdit, ProjectOperation};

        let xml = include_str!("../../../../../rust/fixtures/scheduled-piano-roll.blue");
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(xml, "moved.blue", "moved").ok);
        let routing = Routing::default();
        let target = doc.instrument_targets()[0].id.clone();
        routing.focus(FocusedTarget::Orchestra(
            doc.assignment_key(&target).unwrap(),
        ));
        let live = Port::for_document(&doc);
        let _live = Performer::live_only(
            live.clone(),
            LiveTargets {
                orchestra_numeric: vec![1],
                ..Default::default()
            },
        );
        let scheduled = Port::for_document(&doc);
        let _scheduled = Performer::new(scheduled.clone());

        let edit = ArrangementEdit::Renumber {
            target,
            id: "7".into(),
        };
        doc.submit(ProjectOperation::Arrangement(doc.arrangement_patch(edit)))
            .unwrap();
        live.advance_revision(&doc);
        scheduled.advance_revision(&doc);

        for port in [&live, &scheduled] {
            assert_eq!(
                routing.resolve_active(&doc, port, 7),
                Ok(MidiTarget::Number(1))
            );
            assert_eq!(
                routing.physical_status(&doc, Some(port)),
                "Routing: Focused Target. Accepts all channels for the focused Orchestra assignment."
            );
        }
        routing.set_mode(Mode::Direct);
        assert_eq!(
            routing.physical_status(&doc, Some(&live)),
            "Routing: Direct Channel. Accepts Channel 1."
        );
        assert_eq!(
            routing.resolve_active(&doc, &scheduled, 7),
            Err(MOVED.into())
        );
        assert_eq!(
            routing.physical_status(&doc, Some(&scheduled)),
            format!("Routing: Direct Channel. {MOVED}")
        );
    }

    #[test]
    fn physical_status_distinguishes_no_focus_from_an_out_of_range_direct_instrument() {
        let xml = include_str!("../../../../../rust/fixtures/scheduled-piano-roll.blue")
            .replace("arrangementId=\"1\"", "arrangementId=\"19\"");
        let mut document = ProjectDocument::default();
        assert!(document.load_xml(&xml, "midi.blue", "midi-routing").ok);
        let routing = Routing::default();
        assert_eq!(
            routing.physical_status(&document, None),
            "Routing: Focused Target. No focused instrument."
        );

        routing.set_mode(Mode::Direct);
        assert_eq!(
            routing.physical_status(&document, None),
            "Routing: Direct Channel. Instrument 19 has no direct MIDI channel. Use Focused Target."
        );
        let voice = routing.qualified_voice(&document).unwrap();
        assert!(routing.resolve(&voice, 1).is_err());

        routing.focus(FocusedTarget::Orchestra(voice.0.clone()));
        routing.set_mode(Mode::Focused);
        assert_eq!(routing.resolve(&voice, 7), Ok(19));
        assert_eq!(
            routing.physical_status(&document, None),
            "Routing: Focused Target. Accepts all channels for the focused Orchestra assignment."
        );
    }

    #[test]
    fn physical_status_reflects_live_only_targets_and_real_errors() {
        let two = include_str!("../../../../../rust/fixtures/scheduled-piano-roll.blue").replace(
            "</arrangement>",
            r#"<instrumentAssignment arrangementId="2" isEnabled="true">
                <instrument type="blue.orchestra.GenericInstrument">
                    <instrumentText>aTone poscil p5, p4
outs aTone, aTone</instrumentText>
                </instrument>
            </instrumentAssignment></arrangement>"#,
        );
        let mut document = ProjectDocument::default();
        assert!(document.load_xml(&two, "two.blue", "midi-routing").ok);
        let routing = Routing::default();
        assert_eq!(
            routing.physical_status(&document, None),
            "Routing: Focused Target. Power Project Audio to make available instruments playable."
        );

        let port = super::super::Port::default();
        let _worker = super::super::Performer::live_only(
            port.clone(),
            LiveTargets {
                orchestra_numeric: vec![1, 2],
                orchestra_named: vec![],
                tracks: Default::default(),
            },
        );
        assert_eq!(
            routing.physical_status(&document, Some(&port)),
            "Routing: Focused Target. No focused instrument."
        );
        let second = document.instrument_targets()[1].id.clone();
        let key = document.assignment_key(&second).unwrap();
        routing.focus(FocusedTarget::Orchestra(key));
        assert_eq!(
            routing.physical_status(&document, Some(&port)),
            "Routing: Focused Target. Accepts all channels for the focused Orchestra assignment."
        );
        routing.set_mode(Mode::Direct);
        assert_eq!(
            routing.physical_status(&document, Some(&port)),
            "Routing: Direct Channel. Accepts Channels 1, 2."
        );

        let with_track_and_named =
            include_str!("../../../../../rust/fixtures/scheduled-piano-roll.blue")
                .replace(
                    "</arrangement>",
                    r#"<instrumentAssignment arrangementId="Lead" isEnabled="true">
                    <instrument type="blue.orchestra.GenericInstrument">
                        <name>Lead</name>
                        <instrumentText>outs p5, p5</instrumentText>
                    </instrument>
                </instrumentAssignment></arrangement>"#,
                )
                .replace(
                    "</score>",
                    r#"<trackLayerGroup name="Tracks" uniqueId="tg">
                    <tracks><track name="T1" uniqueId="t1">
                        <instrument type="blue.orchestra.GenericInstrument" enabled="true">
                            <instrumentText>outs p5, p5</instrumentText>
                        </instrument>
                    </track></tracks>
                </trackLayerGroup></score>"#,
                );
        let mut track_doc = ProjectDocument::default();
        assert!(
            track_doc
                .load_xml(&with_track_and_named, "track.blue", "midi-routing")
                .ok
        );
        let track_routing = Routing::default();
        let status = track_routing.physical_status(&track_doc, None);
        assert_eq!(
            status,
            "Routing: Focused Target. Power Project Audio to make available instruments playable."
        );
        let score = track_doc.prepare_live_input().unwrap();
        let track_port = super::super::Port::default();
        let _track_worker = super::super::Performer::live_only(
            track_port.clone(),
            LiveTargets::from_startup(&score.startup.midi_instrument_targets),
        );
        let track_key = track_doc
            .keyed_score_timeline()
            .into_iter()
            .flat_map(|group| group.layers)
            .find(|layer| layer.name == "T1")
            .unwrap()
            .key;
        track_routing.focus(FocusedTarget::Track(track_key));
        assert_eq!(
            track_routing.physical_status(&track_doc, Some(&track_port)),
            "Routing: Focused Target. Accepts all channels for the focused Track instrument."
        );
        assert_eq!(
            track_routing.resolve_active(&track_doc, &track_port, 1),
            Ok(MidiTarget::Number(2))
        );
        track_routing.set_mode(Mode::Direct);
        assert_eq!(
            track_routing.physical_status(&track_doc, Some(&track_port)),
            "Routing: Direct Channel. Accepts Channel 1."
        );
        assert!(
            track_routing
                .resolve_active(&track_doc, &track_port, 2)
                .is_err()
        );

        track_routing.set_mode(Mode::Focused);
        let lead = track_doc
            .instrument_targets()
            .into_iter()
            .find(|row| row.arrangement_id == "Lead")
            .unwrap();
        let lead_key = track_doc.assignment_key(&lead.id).unwrap();
        track_routing.focus(FocusedTarget::Orchestra(lead_key));
        assert_eq!(
            track_routing.physical_status(&track_doc, Some(&track_port)),
            "Routing: Focused Target. Accepts all channels for the focused Orchestra assignment."
        );
        assert_eq!(
            track_routing.resolve_active(&track_doc, &track_port, 4),
            Ok(MidiTarget::Named("Lead".into()))
        );

        let zero_id = include_str!("../../../../../rust/fixtures/scheduled-piano-roll.blue")
            .replace("arrangementId=\"1\"", "arrangementId=\"0\"");
        let mut zero_doc = ProjectDocument::default();
        assert!(zero_doc.load_xml(&zero_id, "zero.blue", "midi-routing").ok);
        let zero_status = Routing::default().physical_status(&zero_doc, None);
        assert!(
            !zero_status.contains("Power Project Audio"),
            "{zero_status}"
        );
    }
}
