//! A whole project effect is detached from its entry key and automation assignments.
use super::{
    Effect, Entry, MixerChannelSlot,
    effect_editing::{MAX_PORTS, effect_xml_path},
    routing_references::effect_writer_targets,
};
use crate::project::{
    BlueData, EditError, ProjectDocument,
    bsb::editing::{project_binding_ids, unique_subchannels, validate_design_depth},
    operation::named,
    xml::{Element, Writer},
};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::collections::{HashMap, HashSet};

const VERSION: u8 = 1;

/// Data and routing provenance for a copy within the originating project.
#[derive(Retained, Clone, Debug)]
pub struct EffectTransfer {
    document: String,
    effect: Box<Effect>,
    channel_targets: Vec<ChannelTarget>,
}

#[derive(Retained, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(remote = "Self", deny_unknown_fields)]
struct ChannelTarget {
    name: String,
    target: String,
}

impl Serialize for ChannelTarget {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        ChannelTarget::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for ChannelTarget {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(transparent)]
        struct Fields(#[serde(with = "ChannelTarget")] ChannelTarget);
        named(deserializer).map(|Fields(value)| value)
    }
}

impl Serialize for EffectTransfer {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Fields<'a> {
            version: u8,
            document: &'a str,
            effect_xml: String,
            channel_targets: &'a [ChannelTarget],
        }
        Fields {
            version: VERSION,
            document: &self.document,
            effect_xml: self.effect.transfer_xml(),
            channel_targets: &self.channel_targets,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for EffectTransfer {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Fields {
            version: u8,
            document: String,
            effect_xml: String,
            channel_targets: Vec<ChannelTarget>,
        }
        let Fields {
            version,
            document,
            effect_xml,
            mut channel_targets,
        } = named(deserializer)?;
        if version != VERSION {
            return Err(de::Error::custom(EditError::InvalidEffectTransfer));
        }
        let effect = Effect::read_transfer(&effect_xml).map_err(de::Error::custom)?;
        channel_targets.sort_unstable_by(|a, b| a.name.cmp(&b.name));
        if channel_targets
            .windows(2)
            .any(|pair| pair[0].name == pair[1].name)
        {
            return Err(de::Error::custom(EditError::InvalidEffectTransfer));
        }
        // The decoder can require widget names without the project. Raw and
        // expanded writer names also depend on the live mixer's compiled aliases.
        for name in effect.interface.root.subchannel_targets() {
            if channel_targets
                .binary_search_by(|item| item.name.as_str().cmp(name))
                .is_err()
            {
                return Err(de::Error::custom(EditError::InvalidBsbChannel));
            }
        }
        Ok(Self {
            document,
            effect: Box::new(effect),
            channel_targets,
        })
    }
}

impl ProjectDocument {
    /// Load an independent library effect and bind its explicit route names
    /// to this document before applying a normal mixer paste.
    pub fn library_effect_transfer(&self, xml: &str) -> Result<EffectTransfer, EditError> {
        self.prepare_xml_effect_transfer(xml, true)
    }

    /// Project drags carry detached XML and retain the original bypass state.
    pub fn detached_effect_transfer(&self, xml: &str) -> Result<EffectTransfer, EditError> {
        self.prepare_xml_effect_transfer(xml, false)
    }

    fn prepare_xml_effect_transfer(
        &self,
        xml: &str,
        enable_library_copy: bool,
    ) -> Result<EffectTransfer, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let mut effect = Effect::read_effect_xml(xml, "library-effect", &mut Vec::new())?;
        effect.enabled |= enable_library_copy;
        EffectTransfer::capture(self, project, &effect)
    }
}

impl EffectTransfer {
    /// Independent library export without the runtime entry key or routing
    /// provenance belonging to the originating project.
    pub fn xml(&self) -> String {
        self.effect.transfer_xml()
    }

    pub(super) fn capture(
        document: &ProjectDocument,
        project: &BlueData,
        effect: &Effect,
    ) -> Result<Self, EditError> {
        // The portable reader must also accept the exact detached resource
        // the clipboard will expose to other consumers.
        Effect::read_transfer(&effect.transfer_xml())?;
        let writer_names = effect_writer_targets(effect, &project.mixer)?;
        Ok(Self {
            document: document.document.clone(),
            effect: Box::new(effect.clone()),
            channel_targets: effect.channel_targets(document, project, &writer_names)?,
        })
    }

    pub(super) fn prepare_copy(
        &self,
        document: &ProjectDocument,
        project: &BlueData,
        channel: MixerChannelSlot,
    ) -> Result<Box<Effect>, EditError> {
        self.prepare_reserved_copy(
            document,
            project,
            channel,
            &mut Self::widget_ids(project),
            &mut project_binding_ids(project),
        )
    }

    pub(super) fn widget_ids(project: &BlueData) -> HashSet<String> {
        // A reload resets the revision while authored widget IDs survive.
        let mut ids = HashSet::new();
        for (_, channel) in project.mixer.channels() {
            for entry in channel.chains.iter().flatten() {
                if let Entry::Effect(owner) = entry {
                    owner.interface.root.reserve_widget_ids(&mut ids);
                }
            }
        }
        ids
    }

    pub(super) fn prepare_reserved_copy(
        &self,
        document: &ProjectDocument,
        project: &BlueData,
        channel: MixerChannelSlot,
        widget_ids: &mut HashSet<String>,
        binding_ids: &mut HashSet<String>,
    ) -> Result<Box<Effect>, EditError> {
        if self.document != document.document {
            return Err(EditError::WrongDocument);
        }
        let writer_names = effect_writer_targets(&self.effect, &project.mixer)?;
        let live = self
            .effect
            .channel_targets(document, project, &writer_names)?;
        if self.channel_targets != live {
            for name in self.effect.interface.root.subchannel_targets() {
                if self.channel_targets.iter().find(|item| item.name == name)
                    != live.iter().find(|item| item.name == name)
                {
                    return Err(EditError::InvalidBsbChannel);
                }
            }
            return Err(EditError::InvalidEffectTransfer);
        }
        let mut effect = self.effect.clone();
        let seed = format!("mixer-effect-{}", document.revision());
        effect
            .interface
            .root
            .rekey_detached_copy(&seed, widget_ids)?;
        effect.rekey_parameters(binding_ids, &seed);
        effect.validate_destination(project, channel)?;
        Ok(effect)
    }
}

impl Effect {
    fn transfer_xml(&self) -> String {
        let mut writer = Writer::for_effect_transfer();
        self.write(&mut writer);
        writer.finish()
    }

    fn read_transfer(xml: &str) -> Result<Self, EditError> {
        let effect = Self::read_checked_effect(xml)?;
        if effect.transfer_xml() != xml {
            return Err(EditError::InvalidEffectTransfer);
        }
        effect.validate_transfer()?;
        effect.validate_saved_effect()?;
        Ok(effect)
    }

    fn read_checked_effect(xml: &str) -> Result<Self, EditError> {
        let mut warnings = Vec::new();
        let effect = Self::read_effect_xml(xml, "", &mut warnings)?;
        if !warnings.is_empty() {
            return Err(EditError::InvalidEffectTransfer);
        }
        Ok(effect)
    }

    fn read_effect_xml(
        xml: &str,
        prefix: &str,
        warnings: &mut Vec<crate::project::xml::Issue>,
    ) -> Result<Self, EditError> {
        let invalid = EditError::InvalidEffectTransfer;
        let node = Element::parse(xml).map_err(|_| invalid)?;
        if node.name != "effect" {
            return Err(invalid);
        }
        Self::read(&node, warnings, prefix).map_err(|_| invalid)
    }

    fn validate_saved_effect(&self) -> Result<(), EditError> {
        // Verify the project encoding separately from the clipboard, which
        // preserves fractional font sizes even when the project rounds them.
        let xml = self.canonical_xml();
        let reopened = Self::read_checked_effect(&xml)?;
        if reopened.canonical_xml() != xml {
            return Err(EditError::InvalidEffectTransfer);
        }
        Ok(())
    }

    fn validate_transfer(&self) -> Result<(), EditError> {
        if !(0..=MAX_PORTS).contains(&self.inputs) || !(0..=MAX_PORTS).contains(&self.outputs) {
            return Err(EditError::InvalidEffectPortCount);
        }
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        if !self.opcodes.has_valid_effect_names()
            || self.parameters.iter().any(|parameter| {
                parameter.id.trim().is_empty()
                    || !ids.insert(parameter.id.as_str())
                    || (!parameter.name.is_empty() && !names.insert(parameter.name.as_str()))
            })
        {
            return Err(EditError::InvalidEffectTransfer);
        }
        self.interface
            .root
            .validate_transfer_bindings(&self.parameters)
    }

    pub(super) fn validate_destination(
        &self,
        project: &BlueData,
        channel: MixerChannelSlot,
    ) -> Result<(), EditError> {
        self.validate_transfer()?;
        self.validate_saved_effect()?;
        validate_design_depth(&self.interface, None, &effect_xml_path(project, channel))
    }

    pub(super) fn verify_channel_targets(
        &self,
        document: &ProjectDocument,
        project: &BlueData,
    ) -> Result<(), EditError> {
        self.channel_targets(document, project, &[]).map(|_| ())
    }

    fn channel_targets(
        &self,
        document: &ProjectDocument,
        project: &BlueData,
        writer_names: &[String],
    ) -> Result<Vec<ChannelTarget>, EditError> {
        let mut names = self.interface.root.subchannel_targets();
        names.extend(writer_names.iter().map(String::as_str));
        if names.is_empty() {
            return Ok(vec![]);
        }
        let live: HashMap<_, _> = unique_subchannels(project)
            .into_iter()
            .map(|(channel, name)| (name, channel))
            .collect();
        names
            .into_iter()
            .map(|name| {
                let channel = live.get(name).ok_or(EditError::InvalidBsbChannel)?;
                let key = document.identities.mixer_channel_key(*channel);
                Ok(ChannelTarget {
                    name: name.into(),
                    target: document.mixer_channel_id(key),
                })
            })
            .collect()
    }

    fn rekey_parameters(&mut self, used: &mut HashSet<String>, seed: &str) {
        if self.parameters.is_empty() {
            return;
        }
        used.extend(self.parameters.iter().map(|p| p.id.clone()));
        let mut fresh_ids = (0..).map(|i| format!("{seed}-parameter-{i}"));
        for parameter in &mut self.parameters {
            parameter.id = fresh_ids
                .find(|id| used.insert(id.clone()))
                .expect("finite set of identities");
        }
    }
}
