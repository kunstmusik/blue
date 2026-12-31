use super::{MixerPanControl, editing::LEVEL_INDEX};
use crate::project::ProjectDocument;

impl ProjectDocument {
    /// Stored parameter ID for one stable channel's level or pan control.
    /// The active engine must still validate its binding and automation owner.
    pub fn mixer_control_parameter_id(
        &self,
        target: &str,
        pan: Option<MixerPanControl>,
    ) -> Option<&str> {
        let (_, slot) = self.resolve_mixer_channel(target).ok()?;
        let mixer = &self.project()?.mixer;
        let index = pan.map_or(LEVEL_INDEX, MixerPanControl::parameter_index);
        Some(&mixer.channel(slot).ids[index])
    }
}
