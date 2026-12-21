//! Machine UDO history addresses rows inside one placed private instrument.
use super::{Inverse, Machine, MachineUndo};
use crate::project::{
    BlueData, EditError, ProjectDocument, ProjectOpcodeEdit, ProjectOpcodeState,
    editing::identity::{NodeId, allocate_id},
    opcode::{MACHINE_OPCODE_PREFIX, OpcodeList, OpcodeOwner},
    score::{Content, nodes::ScoreNodeMut},
};

impl MachineUndo {
    pub(in crate::project) fn is_opcode(&self) -> bool {
        matches!(self.0, Inverse::Opcode(_))
    }
}

impl ProjectDocument {
    fn machine_address(&self, target: &str) -> Result<(NodeId, Vec<usize>), EditError> {
        self.placed_object_address(
            target,
            EditError::InvalidSoundObjectTarget,
            EditError::MissingSoundObjectTarget,
            EditError::PatternPlacement,
        )
    }

    pub(super) fn placed_machine(&self, target: &str) -> Result<(NodeId, &Machine), EditError> {
        let (key, path) = self.machine_address(target)?;
        let project = self.project().ok_or(EditError::NoProject)?;
        let object = project
            .score
            .placed_object(&path)
            .ok_or(EditError::MissingSoundObjectTarget)?;
        let Content::Machine(machine) = &object.content else {
            return Err(EditError::UnsupportedSoundObjectContent);
        };
        Ok((key, machine))
    }

    pub(in crate::project) fn machine_opcode_owner(
        &self,
        target: &str,
    ) -> Result<(NodeId, OpcodeOwner<'_>), EditError> {
        let (key, machine) = self.placed_machine(target)?;
        let project = self.project().ok_or(EditError::NoProject)?;
        Ok((
            key,
            OpcodeOwner::Machine {
                project,
                instrument: &machine.template,
            },
        ))
    }

    pub(super) fn project_machine_opcodes(
        &self,
        key: NodeId,
        machine: &Machine,
    ) -> ProjectOpcodeState {
        self.opcode_state(
            &machine.template.opcodes,
            self.identities.machine_opcodes(key),
            MACHINE_OPCODE_PREFIX,
        )
    }

    pub fn machine_opcode_state(&self, target: &str) -> Result<ProjectOpcodeState, EditError> {
        let (key, machine) = self.placed_machine(target)?;
        Ok(self.project_machine_opcodes(key, machine))
    }

    pub(in crate::project) fn prepare_machine_opcode(
        &self,
        target: &str,
        edit: &ProjectOpcodeEdit,
    ) -> Result<Option<MachineUndo>, EditError> {
        let (key, machine) = self.placed_machine(target)?;
        if !machine.template.machine_code_editable() || machine.output == "SCORE" {
            return Err(EditError::MachineOpcodeLocked);
        }
        let project = self.project().ok_or(EditError::NoProject)?;
        let owner = OpcodeOwner::Machine {
            project,
            instrument: &machine.template,
        };
        let prepared = self.identities.allocate(|next| {
            owner.prepare(
                &self.document,
                self.identities.machine_opcodes(key),
                edit,
                || allocate_id(next),
            )
        })?;
        Ok(prepared.map(|action| MachineUndo(Inverse::Opcode(action))))
    }

    pub(in crate::project) fn swap_machine_opcode(
        &mut self,
        target: &str,
        saved: &mut MachineUndo,
        validate_xml: bool,
    ) -> Result<(), EditError> {
        let Inverse::Opcode(action) = &mut saved.0 else {
            return Err(EditError::HistoryStateMismatch);
        };
        let (key, path) = self.machine_address(target)?;
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        let keys = self.identities.machine_opcodes_mut(key);
        action.swap(machine_opcodes_mut(project, &path)?, keys)?;
        if validate_xml && project.checked_save_xml().is_err() {
            action.swap(machine_opcodes_mut(project, &path)?, keys)?;
            return Err(EditError::MachineOpcodeXmlLimit);
        }
        Ok(())
    }
}

fn machine_opcodes_mut<'a>(
    project: &'a mut BlueData,
    path: &[usize],
) -> Result<&'a mut OpcodeList, EditError> {
    let Some(ScoreNodeMut::Placement(object)) = project.score.node_mut(path) else {
        return Err(EditError::MissingSoundObjectTarget);
    };
    let Content::Machine(machine) = &mut object.content else {
        return Err(EditError::UnsupportedSoundObjectContent);
    };
    Ok(&mut machine.template.opcodes)
}
