//! Machine controls use the same BSB value edits as the Orchestra. History
//! retains the old builder only when an interface edit touches both its widget
//! values and parameter bindings.
use super::{Builder, GenericInstrument, Preset};
use crate::project::{BsbEdit, BsbInterface, EditError};
use std::{mem, sync::Arc};

#[derive(Clone, Debug)]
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
