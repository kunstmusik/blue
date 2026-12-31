//! Editable text and scalar fields of portable, detached library resources.
use super::{Effect, Payload, Resource, ResourceKind, ResourceOrigin, ResourceSource, Writer};
use crate::project::{
    BlueX7Control, BlueX7Edit, BlueX7View, BsbEdit, BsbInterface, EditError, OpcodeDefinition,
    ProjectOpcodeStyle,
    instrument::{BSB, GenericInstrument},
    opcode::OpcodeList,
    xml::{MAX_NODES, valid_text},
};
use std::{
    collections::BTreeSet,
    ops::Range,
    sync::{Arc, Weak},
};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ResourceFieldKey {
    Name,
    Code,
    Comments,
    GlobalOrc,
    GlobalSco,
    AlwaysOnCode,
    BlueX7Algorithm,
    BlueX7Feedback,
    BlueX7Transpose,
    UdoStyle,
    UdoInputs,
    UdoOutputs,
    EffectInputs,
    EffectOutputs,
    EffectStyle,
    SoundStart,
    SoundDuration,
    SoundColor,
    SoundBehavior,
    SoundRepeat,
    AudioFilePath,
    ExternalCommand,
    ExternalSyntax,
    ProcessOnLoad,
}

impl ResourceFieldKey {
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Code => "Code",
            Self::Comments => "Comments",
            Self::GlobalOrc => "Global Orc",
            Self::GlobalSco => "Global Sco",
            Self::AlwaysOnCode => "Always-On Code",
            Self::BlueX7Algorithm => "Algorithm",
            Self::BlueX7Feedback => "Feedback",
            Self::BlueX7Transpose => "Key Transpose",
            Self::UdoStyle => "Style",
            Self::UdoInputs => "Inputs",
            Self::UdoOutputs => "Out Types",
            Self::EffectInputs => "In",
            Self::EffectOutputs => "Out",
            Self::EffectStyle => "Style",
            Self::SoundStart => "Start Time (beats)",
            Self::SoundDuration => "Subjective Duration (beats)",
            Self::SoundColor => "Color",
            Self::SoundBehavior => "Time Behavior",
            Self::SoundRepeat => "Repeat Point (beats)",
            Self::AudioFilePath => "Audio File",
            Self::ExternalCommand => "Command Line",
            Self::ExternalSyntax => "Syntax",
            Self::ProcessOnLoad => "Process on Load",
        }
    }

    pub fn is_multiline(self) -> bool {
        matches!(
            self,
            Self::Code | Self::Comments | Self::GlobalOrc | Self::GlobalSco | Self::AlwaysOnCode
        )
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResourceField {
    pub key: ResourceFieldKey,
    pub value: String,
}

#[derive(Clone, Debug)]
enum BsbOwner {
    Instrument(Weak<GenericInstrument>),
    Effect(Weak<Effect>),
}

impl BsbOwner {
    fn matches(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Instrument(a), Self::Instrument(b)) => a.ptr_eq(b),
            (Self::Effect(a), Self::Effect(b)) => a.ptr_eq(b),
            _ => false,
        }
    }

    fn apply_opcodes(
        &self,
        list: &mut OpcodeList,
        opcodes: &[ResourceOpcodeEdit],
    ) -> Result<(), String> {
        let mut seen = BTreeSet::new();
        for edit in opcodes {
            let target = &edit.target;
            if !self.matches(&target.owner) {
                return Err("The selected UDO belongs to another library draft.".into());
            }
            if !seen.insert(target.index) {
                return Err(format!(
                    "UDO {} was supplied more than once.",
                    target.index + 1
                ));
            }
            list.edit_body(target.index, &target.definition, &edit.code, &edit.comments)
                .map_err(|error| format!("UDO {}: {error}", target.index + 1))?;
        }
        Ok(())
    }

    fn apply_knobs(
        &self,
        knobs: &[ResourceKnobEdit],
        mut apply: impl FnMut(&str, f64) -> Result<(), EditError>,
    ) -> Result<(), String> {
        let mut widgets = BTreeSet::new();
        for edit in knobs {
            if !self.matches(&edit.owner) {
                return Err("The selected knob belongs to another library draft.".into());
            }
            if !widgets.insert(edit.widget()) {
                return Err("A knob was supplied more than once.".into());
            }
            // A loaded knob and its fixed parameter can legitimately differ.
            // Returning to the displayed value must preserve both and the preset.
            if edit.original == edit.value() {
                continue;
            }
            apply(edit.widget(), edit.value()).map_err(|error| error.to_string())?;
        }
        Ok(())
    }
}

/// One private declaration in a particular immutable library instrument or effect.
/// Cloning a Resource keeps this address valid. Reloading it does not.
#[derive(Clone, Debug)]
pub struct ResourceOpcode {
    owner: BsbOwner,
    index: usize,
    definition: OpcodeDefinition,
}

impl ResourceOpcode {
    /// Zero-based position, including overloads and duplicate declarations.
    pub fn index(&self) -> usize {
        self.index
    }

    pub fn definition(&self) -> &OpcodeDefinition {
        &self.definition
    }
}

#[derive(Clone, Debug)]
pub struct ResourceOpcodeEdit {
    pub target: ResourceOpcode,
    pub code: String,
    pub comments: String,
}

/// One validated value for a knob on a particular immutable library instrument or effect.
/// The widget ID alone cannot distinguish independent drafts of the same XML.
#[derive(Clone, Debug)]
pub struct ResourceKnobEdit {
    owner: BsbOwner,
    widget: String,
    original: f64,
    value: f64,
}

impl ResourceKnobEdit {
    pub fn widget(&self) -> &str {
        &self.widget
    }

    pub fn value(&self) -> f64 {
        self.value
    }
}

struct EditableField {
    field: ResourceField,
    target: FieldTarget,
}

enum FieldTarget {
    Root(&'static str),
    Voice { control: BlueX7Control, center: i64 },
}

impl EditableField {
    fn new(key: ResourceFieldKey, tag: &'static str, value: impl Into<String>) -> Self {
        Self {
            field: ResourceField {
                key,
                value: value.into(),
            },
            target: FieldTarget::Root(tag),
        }
    }
}

impl Resource {
    /// Stored BlueX7 values and automation ownership for a detached voice.
    pub fn blue_x7(&self) -> Option<BlueX7View> {
        let Payload::Instrument(instrument) = &self.0 else {
            return None;
        };
        Some(instrument.blue_x7.as_ref()?.view())
    }

    /// Project-independent authored fields, in display order.
    pub fn editor_fields(&self) -> Vec<ResourceField> {
        if let Payload::Udo(opcode) = &self.0 {
            return udo_fields(OpcodeDefinition::from(opcode.clone()));
        }
        if let Payload::Sound(sound, _) = &self.0 {
            return super::sound_editing::fields(sound);
        }
        self.editable_fields()
            .into_iter()
            .map(|field| field.field)
            .collect()
    }

    /// Prepare a validated standalone replacement without changing this resource.
    /// Only fields offered by this exact resource can be edited.
    pub fn edited_xml(&self, edits: &[(ResourceFieldKey, String)]) -> Result<String, String> {
        if let Payload::Udo(opcode) = &self.0 {
            return Ok(prepare_udo(OpcodeDefinition::from(opcode.clone()), edits)?.to_xml());
        }
        if let Payload::Sound(sound, context) = &self.0 {
            return super::sound_editing::edited_xml(
                sound,
                edits,
                context.as_ref().map(|ctx| ctx.clock.as_ref()),
            );
        }
        self.edited_root_xml(edits, &[], &[])
    }

    /// Ordered private UDOs of a BSB instrument or effect, including empty lists.
    pub fn bsb_opcodes(&self) -> Option<Vec<ResourceOpcode>> {
        let (owner, list) = match &self.0 {
            Payload::Effect(effect) => (BsbOwner::Effect(Arc::downgrade(effect)), &effect.opcodes),
            _ => {
                let instrument = self.bsb_instrument()?;
                (
                    BsbOwner::Instrument(Arc::downgrade(instrument)),
                    &instrument.opcodes,
                )
            }
        };
        Some(
            list.definitions()
                .enumerate()
                .map(|(index, definition)| ResourceOpcode {
                    owner: owner.clone(),
                    index,
                    definition,
                })
                .collect(),
        )
    }

    fn bsb_instrument(&self) -> Option<&Arc<GenericInstrument>> {
        match &self.0 {
            Payload::Instrument(instrument) if instrument.kind == BSB => Some(instrument),
            _ => None,
        }
    }

    fn detached_controls(&self) -> Result<Option<(BsbOwner, BsbInterface)>, String> {
        let (owner, interface) = match &self.0 {
            Payload::Effect(effect) => (
                BsbOwner::Effect(Arc::downgrade(effect)),
                effect.control_interface(Vec::new()),
            ),
            _ => {
                let Some(instrument) = self.bsb_instrument() else {
                    return Ok(None);
                };
                (
                    BsbOwner::Instrument(Arc::downgrade(instrument)),
                    instrument.control_interface(Vec::new()),
                )
            }
        };
        Ok(Some((owner, interface.map_err(|error| error.to_string())?)))
    }

    /// Detached controls, without any project routing destinations.
    pub fn bsb_interface(&self) -> Result<Option<BsbInterface>, String> {
        Ok(self.detached_controls()?.map(|(_, interface)| interface))
    }

    /// Capture a validated value at gesture completion. Keep the latest value
    /// per widget and submit all fields against this same immutable resource.
    pub fn bsb_knob_edit(&self, widget: &str, value: f64) -> Result<ResourceKnobEdit, String> {
        let (owner, interface) = self
            .detached_controls()?
            .ok_or("Knob editing requires a BlueSynthBuilder instrument or effect.")?;
        let original = interface
            .validate_knob(widget, value)
            .map_err(|error| error.to_string())?;
        Ok(ResourceKnobEdit {
            owner,
            widget: widget.into(),
            original,
            value,
        })
    }

    /// Prepare root fields and private bodies together against one saved item.
    pub fn edited_xml_with_opcodes(
        &self,
        edits: &[(ResourceFieldKey, String)],
        opcodes: &[ResourceOpcodeEdit],
    ) -> Result<String, String> {
        self.edited_xml_with_bsb(edits, opcodes, &[])
    }

    /// Prepare a single checked library replacement, including pending UDOs and knobs.
    pub fn edited_xml_with_bsb(
        &self,
        edits: &[(ResourceFieldKey, String)],
        opcodes: &[ResourceOpcodeEdit],
        knobs: &[ResourceKnobEdit],
    ) -> Result<String, String> {
        if opcodes.is_empty() && knobs.is_empty() {
            return self.edited_xml(edits);
        }
        self.edited_root_xml(edits, opcodes, knobs)
    }

    fn edited_bsb_xml(
        &self,
        opcodes: &[ResourceOpcodeEdit],
        knobs: &[ResourceKnobEdit],
        changes: &mut Vec<(&str, String)>,
    ) -> Result<String, String> {
        if let Payload::Effect(effect) = &self.0 {
            let owner = BsbOwner::Effect(Arc::downgrade(effect));
            let mut candidate = effect.as_ref().clone();
            owner.apply_opcodes(&mut candidate.opcodes, opcodes)?;
            owner.apply_knobs(knobs, |widget, value| {
                candidate.interface.edit(
                    &mut candidate.parameters,
                    &mut None,
                    &[],
                    &BsbEdit::SetValue {
                        widget: widget.into(),
                        value,
                    },
                )?;
                Ok(())
            })?;
            // Empty effect code is omitted. Let the writer add or remove
            // this optional leaf in canonical order before checking reload.
            if let Some(i) = changes.iter().position(|(tag, _)| *tag == "code") {
                candidate.code = changes.remove(i).1;
            }
            return Ok(Self(Payload::Effect(Arc::new(candidate))).editor_xml());
        }
        let instrument = self
            .bsb_instrument()
            .ok_or("This item has no editable BSB interface or private UDOs.")?;
        let owner = BsbOwner::Instrument(Arc::downgrade(instrument));
        let mut candidate = instrument.as_ref().clone();
        owner.apply_opcodes(&mut candidate.opcodes, opcodes)?;
        owner.apply_knobs(knobs, |widget, value| {
            candidate.apply_library_knob(widget, value)
        })?;
        let draft = Self(Payload::Instrument(Arc::new(candidate)));
        Ok(draft.editor_xml())
    }

    fn edited_voice_xml(&self, edits: Vec<BlueX7Edit>) -> Result<String, String> {
        // The voice and parameter list both encode each fixed value.
        // Apply the project validator to a private copy and write both together.
        let Payload::Instrument(instrument) = &self.0 else {
            return Err(EditError::MissingBlueX7Instrument.to_string());
        };
        let mut candidate = instrument.as_ref().clone();
        let voice = candidate
            .blue_x7
            .as_mut()
            .ok_or_else(|| EditError::MissingBlueX7Instrument.to_string())?;
        for edit in edits {
            if let Some(mut change) = voice
                .prepare_edit(&edit)
                .map_err(|error| error.to_string())?
            {
                change.swap(voice);
            }
        }
        Ok(Self(Payload::Instrument(Arc::new(candidate))).editor_xml())
    }

    fn edited_root_xml(
        &self,
        edits: &[(ResourceFieldKey, String)],
        opcodes: &[ResourceOpcodeEdit],
        knobs: &[ResourceKnobEdit],
    ) -> Result<String, String> {
        let fields = self.editable_fields();
        let mut seen = BTreeSet::new();
        let mut changes = Vec::new();
        let mut voice_edits = Vec::new();
        for (key, value) in edits {
            if !seen.insert(*key) {
                return Err(format!("{} was supplied more than once.", key.label()));
            }
            let field = fields
                .iter()
                .find(|field| field.field.key == *key)
                .ok_or_else(|| format!("{} is unavailable for this library item.", key.label()))?;
            if *value == field.field.value {
                continue;
            }
            let value = self.prepare_field_value(*key, value)?;
            match &field.target {
                FieldTarget::Root(tag) if value != field.field.value => changes.push((*tag, value)),
                FieldTarget::Root(_) => (),
                FieldTarget::Voice { control, center } => {
                    let value = value
                        .trim()
                        .parse::<i64>()
                        .ok()
                        .and_then(|v| v.checked_add(*center))
                        .filter(|v| (control.min..=control.max).contains(v))
                        .ok_or_else(|| {
                            format!(
                                "{} must be an integer from {} to {}.",
                                key.label(),
                                control.min - center,
                                control.max - center
                            )
                        })?;
                    if value != control.value {
                        voice_edits.push(BlueX7Edit::SetControl {
                            key: control.key.clone(),
                            value,
                        });
                    }
                }
            }
        }

        let bsb = !opcodes.is_empty() || !knobs.is_empty();
        let structured = bsb || !voice_edits.is_empty();
        if changes.is_empty() && !structured {
            return Ok(self.editor_xml());
        }
        let mut xml = if bsb {
            self.edited_bsb_xml(opcodes, knobs, &mut changes)?
        } else if !voice_edits.is_empty() {
            self.edited_voice_xml(voice_edits)?
        } else {
            self.editor_xml()
        };

        // Only replace root leaves. Nested opcodes, presets, or widgets can
        // have identically named fields.
        if !changes.is_empty() {
            for (range, replacement) in replacements(&xml, changes)? {
                xml.replace_range(range, &replacement);
            }
        }
        let kind = match self.0 {
            Payload::Instrument(_) => ResourceKind::Instrument,
            Payload::Effect(_) => ResourceKind::Effect,
            Payload::Sound(..) => ResourceKind::SoundObject,
            Payload::Udo(_) => ResourceKind::Udo,
            Payload::Preset(_) => ResourceKind::Preset,
        };
        let source = ResourceSource {
            kind,
            origin: ResourceOrigin::Library,
            label: "library draft".into(),
            id_prefix: "library-draft".into(),
        };
        let candidate = Self::read(&xml, &source, &mut Vec::new())
            .map_err(|issue| format!("{} {}", issue.path, issue.message))?;
        let saved = candidate.editor_xml();
        if structured && xml != saved {
            return Err("The edited library item would change on reload.".into());
        }
        Ok(saved)
    }

    /// Validate the current standalone UDO draft and prepare all fields for the
    /// converted declaration. The source resource and draft remain detached.
    pub fn converted_udo_fields(
        &self,
        edits: &[(ResourceFieldKey, String)],
        style: ProjectOpcodeStyle,
    ) -> Result<Vec<ResourceField>, String> {
        let Payload::Udo(opcode) = &self.0 else {
            return Err("Style conversion is available only for a library UDO.".into());
        };
        let draft = prepare_udo(OpcodeDefinition::from(opcode.clone()), edits)?;
        let converted = draft
            .converted_style(style)
            .map_err(|error| error.to_string())?;
        Ok(udo_fields(converted))
    }

    fn prepare_field_value(&self, key: ResourceFieldKey, value: &str) -> Result<String, String> {
        if !valid_text(value) {
            return Err(format!(
                "{} contains a character forbidden in XML 1.0.",
                key.label()
            ));
        }
        match key {
            ResourceFieldKey::EffectInputs | ResourceFieldKey::EffectOutputs => value
                .trim()
                .parse::<u16>()
                .ok()
                .filter(|count| *count <= 256)
                .map(|count| count.to_string())
                .ok_or_else(|| EditError::InvalidEffectPortCount.to_string()),
            ResourceFieldKey::EffectStyle => match value {
                "CLASSIC" | "MODERN" => Ok(value.into()),
                _ => Err("Expected CLASSIC or MODERN effect style.".into()),
            },
            _ => Ok(value.into()),
        }
    }

    fn editor_xml(&self) -> String {
        // Use the detached effect transfer's lossless font serialization
        // for resources containing BSB interfaces.
        let mut writer = Writer::for_effect_transfer();
        match &self.0 {
            Payload::Instrument(instrument) => instrument.write(&mut writer),
            Payload::Effect(effect) => effect.write(&mut writer),
            _ => return self.save_xml(),
        }
        writer.finish()
    }

    fn editable_fields(&self) -> Vec<EditableField> {
        use EditableField as Field;
        use ResourceFieldKey::*;

        match &self.0 {
            Payload::Instrument(instrument) if instrument.supports_code_editing() => {
                let mut fields = vec![
                    Field::new(Name, "name", &instrument.name),
                    Field::new(Code, "instrumentText", &instrument.text),
                    Field::new(Comments, "comment", &instrument.comment),
                    Field::new(GlobalOrc, "globalOrc", &instrument.global_orc),
                    Field::new(GlobalSco, "globalSco", &instrument.global_sco),
                ];
                if instrument.kind == BSB {
                    fields.push(Field::new(
                        AlwaysOnCode,
                        "alwaysOnInstrumentText",
                        &instrument.always_on,
                    ));
                }
                fields
            }
            Payload::Instrument(instrument) if instrument.blue_x7.is_some() => {
                let voice = instrument.blue_x7.as_ref().expect("checked above");
                let mut fields = vec![
                    Field::new(Name, "name", &voice.name),
                    Field::new(Comments, "comment", &voice.comment),
                ];
                for control in voice.view().controls {
                    let (key, center) = match control.key.as_str() {
                        "common.algorithm" => (BlueX7Algorithm, 0),
                        "common.feedback" => (BlueX7Feedback, 0),
                        "common.transpose" => (BlueX7Transpose, 24),
                        _ => continue,
                    };
                    fields.push(Field {
                        field: ResourceField {
                            key,
                            value: (control.value - center).to_string(),
                        },
                        target: FieldTarget::Voice { control, center },
                    });
                }
                fields
            }
            Payload::Effect(effect) => vec![
                Field::new(Name, "name", &effect.name),
                Field::new(EffectInputs, "numIns", effect.inputs.to_string()),
                Field::new(EffectOutputs, "numOuts", effect.outputs.to_string()),
                Field::new(
                    EffectStyle,
                    "style",
                    if effect.modern { "MODERN" } else { "CLASSIC" },
                ),
                Field::new(Code, "code", &effect.code),
                Field::new(Comments, "comments", effect.comments()),
            ],
            _ => Vec::new(),
        }
    }
}

fn udo_fields(definition: OpcodeDefinition) -> Vec<ResourceField> {
    use ResourceFieldKey::*;

    let style = match definition.style {
        ProjectOpcodeStyle::Classic => "CLASSIC",
        ProjectOpcodeStyle::Modern => "MODERN",
    };
    [
        (Name, definition.name),
        (UdoStyle, style.into()),
        (UdoInputs, definition.inputs),
        (UdoOutputs, definition.out_types),
        (Code, definition.code),
        (Comments, definition.comments),
    ]
    .into_iter()
    .map(|(key, value)| ResourceField { key, value })
    .collect()
}

fn prepare_udo(
    original: OpcodeDefinition,
    edits: &[(ResourceFieldKey, String)],
) -> Result<OpcodeDefinition, String> {
    use ResourceFieldKey::*;

    let mut candidate = original.clone();
    let mut seen = BTreeSet::new();
    for (key, text) in edits {
        if !seen.insert(*key) {
            return Err(format!("{} was supplied more than once.", key.label()));
        }
        if !valid_text(text) {
            return Err(format!(
                "{} contains a character forbidden in XML 1.0.",
                key.label()
            ));
        }
        match key {
            Name if text != &original.name => candidate.name = text.trim().into(),
            Name => (),
            UdoStyle => candidate.style = ProjectOpcodeStyle::try_from(text.clone())?,
            UdoInputs => candidate.inputs.clone_from(text),
            UdoOutputs => candidate.out_types.clone_from(text),
            Code => candidate.code.clone_from(text),
            Comments => candidate.comments.clone_from(text),
            _ => {
                return Err(format!(
                    "{} is unavailable for this library item.",
                    key.label()
                ));
            }
        }
    }
    // Switching style changes the meaning of both the signature and body.
    // A partial patch must never reinterpret the saved fields as another syntax.
    if candidate.style != original.style
        && ![UdoInputs, UdoOutputs, Code]
            .iter()
            .all(|key| seen.contains(key))
    {
        return Err("Changing UDO style requires the full signature and body.".into());
    }
    if candidate != original {
        candidate.validate().map_err(|error| error.to_string())?;
    }
    Ok(candidate)
}

fn replacements(
    xml: &str,
    changes: Vec<(&str, String)>,
) -> Result<Vec<(Range<usize>, String)>, String> {
    let document = roxmltree::Document::parse_with_options(
        xml,
        roxmltree::ParsingOptions {
            nodes_limit: MAX_NODES,
            ..Default::default()
        },
    )
    .map_err(|error| error.to_string())?;
    let root = document.root_element();
    let mut replacements = Vec::with_capacity(changes.len());
    for (tag, value) in changes {
        let mut leaf = Writer::default();
        leaf.leaf(tag, value);
        let mut replacement = leaf.finish();
        let range = if let Some(child) = root.children().find(|node| node.has_tag_name(tag)) {
            replacement.pop(); // The original line break is outside this element.
            child.range()
        } else {
            let close = xml[..root.range().end]
                .rfind("</")
                .ok_or_else(|| "Library resource has no closing element.".to_owned())?;
            replacement.insert_str(0, "  ");
            close..close
        };
        replacements.push((range, replacement));
    }
    replacements.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    Ok(replacements)
}
