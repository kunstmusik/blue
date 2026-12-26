//! One disposable read per visible page. Player owns transport, pass and
//! binding checks. The editor keeps no channel names or model changes.
use super::{BlueX7Control, Editor, InstrumentTab, Orchestra, Section};
use crate::engine::{AutomatedSubscription, Player};
use gpui_kit::{AnyWindowHandle, Context, Entity};

#[derive(Default)]
pub(super) struct Observation {
    host: Option<AnyWindowHandle>,
    parameters: Vec<String>,
    subscription: Option<AutomatedSubscription>,
    values: Option<Vec<Option<f64>>>,
}

impl Editor {
    // Recompute membership only when page, operator or committed voice changes.
    pub(super) fn page_changed(&mut self) {
        self.observation.stop();
        self.observation.parameters.clear();
        let Some(voice) = &self.voice else { return };
        let prefix = format!("operator.{}.", self.operator + 1);
        for control in voice.controls.iter().filter(|c| c.automated) {
            let key = control.key.as_str();
            let enabled = key.starts_with("operator.") && key.ends_with(".enabled");
            let shown = match self.section {
                Section::Global => enabled || key.starts_with("common.") || key.starts_with("lfo."),
                Section::Operators => {
                    enabled
                        || key.starts_with(&prefix)
                        || matches!(
                            key,
                            "common.oscillatorKeySync" | "lfo.pitchModulationSensitivity"
                        )
                }
                Section::Pitch => key.starts_with("pitchEnvelope."),
                Section::Csound => false,
            };
            if shown {
                self.observation
                    .parameters
                    .push(control.parameter_id.clone());
            }
        }
    }

    pub(super) fn effective(&self, control: &BlueX7Control) -> Option<i64> {
        if !control.automated {
            return None;
        }
        let values = self.observation.values.as_ref()?;
        let index = self
            .observation
            .parameters
            .iter()
            .position(|id| id == &control.parameter_id)?;
        let value = values.get(index)?.as_ref()?.round() as i64;
        (control.min..=control.max)
            .contains(&value)
            .then_some(value)
    }
}

impl Observation {
    fn stop(&mut self) -> bool {
        self.subscription = None;
        self.values.take().is_some()
    }
}

impl Orchestra {
    pub(in crate::workbench) fn blue_x7_host_changed(
        &mut self,
        host: Option<AnyWindowHandle>,
        cx: &mut Context<Self>,
    ) {
        let read = &mut self.blue_x7.observation;
        if read.host != host {
            read.host = host;
            if read.stop() {
                cx.notify();
            }
        }
    }

    // The Player's existing progress notification drives this display.
    pub(in crate::workbench) fn update_blue_x7_values(
        &mut self,
        player: &Entity<Player>,
        cx: &mut Context<Self>,
    ) {
        let project = self.project.read(cx);
        let read = &mut self.blue_x7.observation;
        let next = if read.host.is_some()
            && !read.parameters.is_empty()
            && let Some(target) = self.blue_x7.target.as_deref()
            && project.selected_instrument() == Some(target)
            && project.tab_of(target) != InstrumentTab::Comments
            && project.editor_of(target, InstrumentTab::Body).is_some()
            && !self.opcodes.read(cx).retaining_draft(cx)
            && let Some(doc) = project.document()
        {
            player.read(cx).automated_values(
                &mut read.subscription,
                doc.document_id(),
                doc.revision(),
                target,
                &read.parameters,
            )
        } else {
            read.subscription = None;
            None
        };
        if read.values != next {
            read.values = next;
            cx.notify();
        }
    }

    #[cfg(test)]
    pub(crate) fn blue_x7_display(&self, key: &str) -> Option<i64> {
        let voice = self.blue_x7.voice.as_ref()?;
        let control = voice.controls.iter().find(|c| c.key == key)?;
        self.blue_x7.field_value(voice, control)
    }
}
