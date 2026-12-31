//! The editor owns the gesture and final typed command. Its lease is scoped
//! to the sounding run at press, including when the value has not moved yet.
use super::MixerPanel;
use crate::engine::Preview;
use blue_data::project::MixerPanControl;
use gpui_kit::App;

pub(super) struct GesturePreview {
    lease: Preview,
    owner: String,
    parameter: String,
}

impl GesturePreview {
    pub(super) fn update(&self, value: f64) {
        self.lease
            .update(vec![(self.owner.clone(), self.parameter.clone(), value)]);
    }
}

impl MixerPanel {
    pub(super) fn begin_channel_preview(
        &self,
        owner: &str,
        pan: Option<MixerPanControl>,
        value: f64,
        cx: &App,
    ) -> Option<GesturePreview> {
        let document = self.project.read(cx).history()?.document();
        let parameter = document.mixer_control_parameter_id(owner, pan)?;
        self.begin_preview(owner, parameter, value, cx)
    }

    pub(super) fn begin_preview(
        &self,
        owner: &str,
        parameter: &str,
        value: f64,
        cx: &App,
    ) -> Option<GesturePreview> {
        let stamp = &self.state.as_ref()?.stamp;
        let lease = self.player.upgrade()?.read(cx).preview(
            &stamp.document,
            stamp.revision,
            vec![(owner.to_owned(), parameter.to_owned(), value)],
        )?;
        Some(GesturePreview {
            lease,
            owner: owner.to_owned(),
            parameter: parameter.to_owned(),
        })
    }
}
