//! Machine controls use the same BSB value edits as the Orchestra. History
//! retains the old builder only when an interface edit touches both its widget
//! values and parameter bindings.
use super::{Builder, GenericInstrument, Preset};
use crate::project::{BsbEdit, BsbInterface, EditError};
use std::{mem, sync::Arc};

#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct MachineControlHistory(Arc<Builder>);

impl GenericInstrument {
    pub(in crate::project) fn authored_machine_template() -> Self {
        let mut template = Self::blue_synth_builder();
        let builder = Arc::make_mut(template.builder.as_mut().expect("authored BSB builder"));
        builder.presets = Some(Preset::Group {
            name: "Presets".into(),
            selected: String::new(),
            modified: false,
            children: Vec::new(),
        });
        template
    }

    pub(in crate::project) fn machine_interface(
        &self,
        channels: Vec<String>,
    ) -> Result<BsbInterface, EditError> {
        let builder = self
            .builder
            .as_ref()
            .ok_or(EditError::MissingBsbInstrument)?;
        builder.interface.root.projection(
            &builder.parameters,
            builder.presets.as_ref(),
            channels,
            builder.interface.grid(),
        )
    }

    pub(in crate::project) fn machine_interface_editable(&self) -> bool {
        self.builder
            .as_ref()
            .is_some_and(|builder| builder.interface.editable)
    }

    pub(in crate::project) fn swap_machine_interface_editable(&mut self, enabled: &mut bool) {
        let builder = Arc::make_mut(self.builder.as_mut().expect("Machine owns a BSB builder"));
        mem::swap(&mut builder.interface.editable, enabled);
    }

    pub(in crate::project) fn machine_code_editable(&self) -> bool {
        self.builder
            .as_ref()
            .is_some_and(|builder| builder.editable)
    }

    pub(in crate::project) fn swap_machine_code_editable(&mut self, editable: &mut bool) {
        let builder = Arc::make_mut(self.builder.as_mut().expect("Machine owns a BSB builder"));
        mem::swap(&mut builder.editable, editable);
    }

    pub(in crate::project) fn machine_has_reserved_control(&self) -> bool {
        self.builder
            .as_ref()
            .is_some_and(|builder| builder.interface.root.has_name("MACHINE_ID"))
    }

    pub(in crate::project) fn edit_machine_control(
        &mut self,
        channels: &[String],
        edit: &BsbEdit,
    ) -> Result<Option<MachineControlHistory>, EditError> {
        let mut next = self
            .builder
            .clone()
            .ok_or(EditError::MissingBsbInstrument)?;
        let builder = Arc::make_mut(&mut next);
        if !builder.interface.root.edit_controls(
            &mut builder.parameters,
            &mut builder.presets,
            channels,
            edit,
        )? {
            return Ok(None);
        }
        let previous = self
            .builder
            .replace(next)
            .expect("validated Machine builder");
        Ok(Some(MachineControlHistory(previous)))
    }

    pub(in crate::project) fn copy_machine_widgets(
        &self,
        widgets: &[String],
    ) -> Result<String, EditError> {
        self.builder
            .as_ref()
            .ok_or(EditError::MissingBsbInstrument)?
            .interface
            .root
            .copy_widgets(widgets)
    }

    pub(in crate::project) fn export_machine_preset(
        &self,
        path: &[usize],
    ) -> Result<String, EditError> {
        let builder = self
            .builder
            .as_ref()
            .ok_or(EditError::MissingBsbInstrument)?;
        crate::project::bsb::export_preset(builder.presets.as_ref(), path)
    }

    pub(in crate::project) fn edit_machine_interface(
        &mut self,
        channels: &[String],
        edit: &BsbEdit,
        phase: Option<f64>,
        reserve_id: bool,
        [code, notes]: [&str; 2],
    ) -> Result<Option<MachineControlHistory>, EditError> {
        use crate::project::bsb::{editing::verify_design_links, validate_preset_paths};
        let original = self
            .builder
            .as_ref()
            .ok_or(EditError::MissingBsbInstrument)?;
        let mut next = original.clone();
        let builder = Arc::make_mut(&mut next);
        let changed = if let Some(phase) = phase {
            if !(0. ..=1.).contains(&phase)
                || !matches!(
                    edit,
                    BsbEdit::SetValue { .. }
                        | BsbEdit::SetChecked { .. }
                        | BsbEdit::SelectItem { .. }
                        | BsbEdit::SetSlider { .. }
                        | BsbEdit::SetX { .. }
                        | BsbEdit::SetY { .. }
                        | BsbEdit::SetXy { .. }
                )
            {
                return Err(EditError::InvalidMachineAutomation);
            }
            builder.interface.root.edit_with_phase(
                &mut builder.parameters,
                &mut builder.presets,
                channels,
                edit,
                Some(phase),
            )?
        } else {
            builder.interface.edit(
                &mut builder.parameters,
                &mut builder.presets,
                channels,
                edit,
            )?
        };
        if !changed {
            return Ok(None);
        }
        if reserve_id && builder.interface.root.has_name("MACHINE_ID") {
            return Err(EditError::ReservedMachineControl);
        }
        if matches!(edit, BsbEdit::Presets { .. }) {
            validate_preset_paths(builder.presets.as_ref())?;
        }
        verify_design_links(
            &original.interface,
            &builder.interface,
            edit,
            channels,
            [
                self.text.as_str(),
                &self.always_on,
                &self.global_orc,
                &self.global_sco,
                code,
                notes,
            ],
        )?;
        // Machine bindings belong to this placement, never to project automation.
        // A design edit must not orphan an active private envelope.
        let enabled: std::collections::HashSet<_> = builder
            .parameters
            .iter()
            .filter(|p| p.automation.enabled)
            .map(|p| &p.id)
            .collect();
        for old in &original.parameters {
            if old.automation.enabled && !enabled.contains(&old.id) {
                return Err(EditError::BsbAutomation);
            }
        }
        let previous = self
            .builder
            .replace(next)
            .expect("validated Machine builder");
        Ok(Some(MachineControlHistory(previous)))
    }

    pub(in crate::project) fn restore_machine_control(
        &mut self,
        saved: &mut MachineControlHistory,
    ) {
        mem::swap(
            self.builder.as_mut().expect("Machine owns a BSB builder"),
            &mut saved.0,
        );
    }
}
