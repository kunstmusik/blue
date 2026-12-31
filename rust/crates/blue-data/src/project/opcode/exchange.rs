//! An independently owned UDO for clipboard and file exchange. Document
//! identity and owner coordinates are deliberately absent from this payload.
use super::{
    Opcode, OpcodeOwner, ProjectOpcodeSnapshot, ProjectOpcodeStyle, conversion, csound_import,
    outputs, signatures,
};
use crate::project::{
    EditError, ProjectDocument,
    operation::named,
    xml::{Element, Writer, valid_text},
};
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Retained, Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpcodeDefinition {
    pub name: String,
    pub style: ProjectOpcodeStyle,
    pub out_types: String,
    pub inputs: String,
    pub code: String,
    pub comments: String,
}

impl<'de> Deserialize<'de> for OpcodeDefinition {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Fields {
            name: String,
            style: ProjectOpcodeStyle,
            out_types: String,
            inputs: String,
            code: String,
            comments: String,
        }

        let Fields {
            name,
            style,
            out_types,
            inputs,
            code,
            comments,
        } = named(d)?;
        let definition = Self {
            name,
            style,
            out_types,
            inputs,
            code,
            comments,
        };
        definition.validate().map_err(serde::de::Error::custom)?;
        Ok(definition)
    }
}

impl From<&ProjectOpcodeSnapshot> for OpcodeDefinition {
    fn from(snapshot: &ProjectOpcodeSnapshot) -> Self {
        Self {
            name: snapshot.name.clone(),
            style: if snapshot.style == "MODERN" {
                ProjectOpcodeStyle::Modern
            } else {
                ProjectOpcodeStyle::Classic
            },
            out_types: snapshot.out_types.clone(),
            inputs: snapshot.inputs.clone(),
            code: snapshot.code.clone(),
            comments: snapshot.comments.clone(),
        }
    }
}

impl From<Opcode> for OpcodeDefinition {
    fn from(opcode: Opcode) -> Self {
        Self {
            name: opcode.name,
            style: if opcode.modern {
                ProjectOpcodeStyle::Modern
            } else {
                ProjectOpcodeStyle::Classic
            },
            out_types: if opcode.modern && opcode.outputs == "void" {
                String::new()
            } else {
                opcode.outputs
            },
            inputs: opcode.inputs,
            code: opcode.code,
            comments: opcode.comments,
        }
    }
}

impl OpcodeDefinition {
    /// Read a standalone Blue UDO using the existing project definition loader.
    pub fn from_xml(xml: &str) -> Result<Self, EditError> {
        let invalid = EditError::InvalidOpcodeXml;
        let node = Element::parse(xml).map_err(|_| invalid)?;
        if node.name != "udo" {
            return Err(invalid);
        }
        let opcode = Opcode::read(&node, &mut vec![]).map_err(|_| invalid)?;
        let definition = Self::from(opcode);
        definition.validate()?;
        Ok(definition)
    }

    /// Parse complete Csound declarations without evaluating any source.
    pub fn parse_csound(source: &str) -> Result<Vec<Self>, EditError> {
        let definitions = csound_import::parse(source)?;
        for definition in &definitions {
            definition
                .validate()
                .map_err(|_| EditError::InvalidCsoundOpcodeSource)?;
        }
        Ok(definitions)
    }

    pub fn to_xml(&self) -> String {
        let mut writer = Writer::default();
        self.authored_opcode().write(&mut writer);
        writer.finish()
    }

    pub fn source(&self) -> String {
        ProjectOpcodeSnapshot::format_source(
            &self.name,
            self.style,
            &self.out_types,
            &self.inputs,
            &self.code,
        )
    }

    /// Convert a detached declaration using the same checks as project UDOs.
    pub(in crate::project) fn converted_style(
        &self,
        style: ProjectOpcodeStyle,
    ) -> Result<Self, EditError> {
        self.validate()?;
        if self.style == style {
            return Ok(self.clone());
        }
        conversion::convert(&self.authored_opcode()).map(Self::from)
    }

    /// Check that the declaration and body can be exchanged without loss of XML text or signature fields.
    pub fn validate(&self) -> Result<(), EditError> {
        if [
            &self.name,
            &self.out_types,
            &self.inputs,
            &self.code,
            &self.comments,
        ]
        .into_iter()
        .any(|value| !valid_text(value))
        {
            return Err(EditError::InvalidProjectText);
        }
        if !signatures::opcode_name(&self.name) {
            return Err(EditError::InvalidProjectOpcodeName);
        }
        let modern = self.style == ProjectOpcodeStyle::Modern;
        if signatures::input_types(modern, &self.inputs).is_none()
            || signatures::output_types(modern, &self.out_types).is_none()
        {
            return Err(EditError::InvalidProjectOpcodeSignature);
        }
        Ok(())
    }

    pub(super) fn authored_opcode(&self) -> Opcode {
        let modern = self.style == ProjectOpcodeStyle::Modern;
        Opcode {
            modern,
            name: self.name.clone(),
            inputs: self.inputs.clone(),
            outputs: outputs(modern, &self.out_types),
            code: self.code.clone(),
            comments: self.comments.clone(),
        }
    }
}

impl ProjectDocument {
    /// Prepare a clipboard copy for this owner. An ordinary import uses Insert
    /// directly and preserves every authored name or rejects the batch.
    pub fn opcode_paste_definition(
        &self,
        owner: Option<&str>,
        definition: &OpcodeDefinition,
    ) -> Result<OpcodeDefinition, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let target = match owner {
            None => OpcodeOwner::Project(project),
            Some(id) if id.starts_with("instrument:") || id.starts_with("layer:") => {
                self.instrument_opcode_owner(id)?.1
            }
            Some(id) if id.starts_with("placement:") => self.machine_opcode_owner(id)?.1,
            Some(id) => self.effect_opcode_owner(id)?.1,
        };
        target.prepare_copy(definition)
    }
}
