//! Running passes without an engine, for tests of what edits do to them.
use super::{Player, input, live};
use blue_data::project::ProjectDocument;
use std::{path::Path, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Performance {
    /// The private engine with a fixed mixer.
    Ordinary,
    /// The same with its route owner admitted.
    Routed,
    /// A Score that takes note moves and Orchestra bodies.
    Scheduled,
    /// Powered Project Audio.
    Clips,
}

impl Player {
    /// Stand in for a sounding pass compiled from `document`, whose media is
    /// under `directory`. Keep the result while the pass plays.
    pub(crate) fn install_test_performance(
        &mut self,
        kind: Performance,
        document: &ProjectDocument,
        directory: &Path,
    ) -> Option<input::Performer> {
        let host = blue_host::Options {
            audio_root: Some(directory.canonicalize().unwrap()),
            ..Default::default()
        };
        let options = Default::default();
        let (plan, _) = blue_host::compile_playback_observed(document, &host, options);
        let plan = Arc::new(plan.unwrap());
        let state = plan.live_state(document).unwrap();
        let installed = match kind {
            Performance::Ordinary | Performance::Routed => {
                self.set_test_pass(0.5);
                self.compiled = Some(super::compiled::Compiled::stand_in(
                    &plan.document,
                    plan.source_state(),
                ));
                let mut live = live::Live::new(plan.clone(), state);
                if kind == Performance::Routed {
                    if let Err(error) = document.prepare_live_mixer_startup(&plan) {
                        panic!("startup: {error}");
                    }
                    let startup = live::MixerStartup::prepare(document, &plan).unwrap();
                    assert!(
                        matches!(&startup, live::MixerStartup::Routing(..)),
                        "test expected a negotiated routing companion"
                    );
                    live.queue().activate_mixer(&startup);
                    if let live::MixerStartup::Routing(layout, _, state) = startup {
                        live.routed = Some((layout, state));
                    }
                }
                self.live = Some(live);
                None
            }
            Performance::Scheduled => {
                self.install_test_schedule_of(plan, document, true);
                None
            }
            Performance::Clips => {
                let (_, published) =
                    self.install_test_clips_launcher(document, false, false, 48_000., 64, vec![]);
                let port = published.lock().unwrap().input.clone();
                let performer = input::Performer::new(port);
                self.live = Some(live::Live::new_live_input(plan, state, Default::default()));
                Some(performer)
            }
        };
        self.keep_transport(document);
        installed
    }

    /// Whether the pass is still the one that was sounding.
    pub(crate) fn test_sounds(&self, kind: Performance) -> bool {
        self.active()
            && match kind {
                Performance::Clips => self.clips_active(),
                _ => self.elapsed().is_some(),
            }
    }

    pub(crate) fn has_test_writer(&self) -> bool {
        self.live.is_some()
    }

    pub(crate) fn test_written(&self) -> (Vec<(String, f64)>, usize, usize) {
        self.take_written()
    }

    pub(crate) fn test_channel(&self, owner: &str, parameter: &str) -> Option<String> {
        let plan = &self.live.as_ref()?.plan;
        (plan.controls.iter())
            .find(|c| c.owner == owner && c.parameter_id == parameter)
            .map(|c| c.channel.clone())
    }
}
