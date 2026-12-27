//! A JS caller owns one handle per open document and frees it on close.
use blue_data::project::{
    BlueData, ChangeKind, CsdOptions, ProjectDocument, ProjectOpcodeSnapshot, ProjectOpcodeStyle,
    ProjectOperation, RenderCsdResult,
};
use serde_json::json;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
#[derive(Default)]
pub struct Project(ProjectDocument);

#[wasm_bindgen]
impl Project {
    /// Create an empty project slot.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    /// Return a JSON LoadReport. A failed candidate never replaces the current
    /// document. Supply a fresh ID prefix, such as crypto.randomUUID(), per load.
    #[wasm_bindgen(js_name=loadXml)]
    pub fn load_xml(&mut self, xml: &str, label: &str, id_prefix: &str) -> Result<String, JsError> {
        Ok(serde_json::to_string(
            &self.0.load_xml(xml, label, id_prefix),
        )?)
    }

    /// Return a detached JSON projection. Throws if no project has loaded or if the XML exceeds reader limits.
    pub fn inspect(&self) -> Result<String, JsError> {
        Ok(serde_json::to_string(&self.current()?.view())?)
    }

    #[wasm_bindgen(js_name=instrumentTargets)]
    pub fn instrument_targets(&self) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.instrument_targets())?)
    }

    /// Return a detached JSON projection of one assignment's authored UDO list.
    #[wasm_bindgen(js_name=instrumentOpcodeState)]
    pub fn instrument_opcode_state(&self, target: JsValue) -> Result<String, JsError> {
        let target = target
            .as_string()
            .ok_or_else(|| JsError::new("Instrument target must be a string"))?;
        Ok(serde_json::to_string(
            &self.0.instrument_opcode_state(&target)?,
        )?)
    }

    /// Return a detached BlueSynthBuilder interface for an assignment target.
    #[wasm_bindgen(js_name=bsbInterface)]
    pub fn bsb_interface(&self, target: &str) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.bsb_interface(target)?)?)
    }

    /// Serialize the exact node in the current projected tree.
    #[wasm_bindgen(js_name=exportBsbPreset)]
    pub fn export_bsb_preset(&self, target: &str, path: &str) -> Result<String, JsError> {
        self.current()?;
        let path: Vec<usize> = serde_json::from_str(path)?;
        Ok(self.0.export_bsb_preset(target, &path)?)
    }

    /// Return a checked, detached widget selection for later paste.
    #[wasm_bindgen(js_name=copyBsbWidgets)]
    pub fn copy_bsb_widgets(&self, target: &str, widgets: &str) -> Result<String, JsError> {
        self.current()?;
        let widgets: Vec<String> = serde_json::from_str(widgets)?;
        Ok(self.0.copy_bsb_widgets(target, &widgets)?)
    }

    /// Return a detached GenericInstrument clipboard without runtime keys.
    #[wasm_bindgen(js_name=copyInstrument)]
    pub fn copy_instrument(&self, target: &str) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.copy_instrument(target)?)?)
    }

    /// Export a detached library instrument, including BSB controls and presets.
    #[wasm_bindgen(js_name=copyLibraryInstrument)]
    pub fn copy_library_instrument(&self, target: &str) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(
            &self.0.copy_library_instrument(target)?,
        )?)
    }

    /// Apply a revision-bound assignment edit. Return its JSON result or null.
    #[wasm_bindgen(js_name=applyArrangement)]
    pub fn apply_arrangement(&mut self, patch: &str) -> Result<String, JsError> {
        let operation = ProjectOperation::Arrangement(serde_json::from_str(patch)?);
        let change = self.0.submit(operation)?.map(|change| match change.kind {
            ChangeKind::Arrangement(arrangement) => arrangement,
            _ => unreachable!("arrangement operation returned a different change kind"),
        });
        Ok(serde_json::to_string(&change)?)
    }

    #[wasm_bindgen(js_name=projectProperties)]
    pub fn project_properties(&self) -> Result<String, JsError> {
        Ok(serde_json::to_string(&self.0.project_properties()?)?)
    }

    #[wasm_bindgen(js_name=applyProjectProperties)]
    pub fn apply_project_properties(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::ProjectProperties(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    #[wasm_bindgen(js_name=scratchPad)]
    pub fn scratch_pad(&self) -> Result<String, JsError> {
        Ok(serde_json::to_string(&self.0.scratch_pad()?)?)
    }

    #[wasm_bindgen(js_name=applyScratchPad)]
    pub fn apply_scratch_pad(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::ScratchPad(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    #[wasm_bindgen(js_name=midiInput)]
    pub fn midi_input(&self) -> Result<String, JsError> {
        Ok(serde_json::to_string(&self.0.midi_input()?)?)
    }

    #[wasm_bindgen(js_name=applyMidiInput)]
    pub fn apply_midi_input(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::MidiInput(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    #[wasm_bindgen(js_name=mapMidiInput)]
    pub fn map_midi_input(&self, key: JsValue, velocity: JsValue) -> Result<String, JsError> {
        let byte = |value: JsValue| {
            value
                .as_f64()
                .filter(|n| n.fract() == 0. && (0. ..=255.).contains(n))
                .map(|n| n as u8)
                .ok_or_else(|| JsError::new("Expected a MIDI byte"))
        };
        Ok(serde_json::to_string(
            &self.0.map_midi_input(byte(key)?, byte(velocity)?)?,
        )?)
    }

    #[wasm_bindgen(js_name=midiInputTarget)]
    pub fn midi_input_target(&self) -> Result<u32, JsError> {
        Ok(self.0.midi_input_target()?)
    }

    #[wasm_bindgen(js_name=blueLive)]
    pub fn blue_live(&self) -> Result<String, JsError> {
        Ok(serde_json::to_string(&self.0.blue_live()?)?)
    }

    #[wasm_bindgen(js_name=applyBlueLive)]
    pub fn apply_blue_live(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::BlueLive(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    #[wasm_bindgen(js_name=prepareBlueLiveTrigger)]
    pub fn prepare_blue_live_trigger(&self, request: &str) -> Result<String, JsError> {
        let request: blue_data::project::BlueLiveTriggerRequest = serde_json::from_str(request)?;
        Ok(serde_json::to_string(
            &self.0.prepare_blue_live_trigger(request.into())?,
        )?)
    }

    #[wasm_bindgen(js_name=clipsSnapshot)]
    pub fn clips_snapshot(&self) -> Result<String, JsError> {
        Ok(serde_json::to_string(&self.0.clips_snapshot()?)?)
    }

    #[wasm_bindgen(js_name=clipsClipText)]
    pub fn clips_clip_text(&self, slot: &str, id: &str) -> Result<String, JsError> {
        Ok(self
            .0
            .clips_clip_text(&serde_json::from_str(slot)?, id)?
            .to_owned())
    }

    #[wasm_bindgen(js_name=copyClipXml)]
    pub fn copy_clip_xml(&self, slot: &str, id: &str) -> Result<String, JsError> {
        Ok(self.0.copy_clip_xml(&serde_json::from_str(slot)?, id)?)
    }

    #[wasm_bindgen(js_name=applyClips)]
    pub fn apply_clips(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::Clips(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    #[wasm_bindgen(js_name=previewClipsPlacement)]
    pub fn preview_clips_placement(&self, request: &str) -> Result<String, JsError> {
        let preview = self
            .0
            .preview_clips_placement(&serde_json::from_str(request)?)?;
        Ok(serde_json::to_string(&preview)?)
    }

    #[wasm_bindgen(js_name=applyClipsPlacement)]
    pub fn apply_clips_placement(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::ClipsPlacement(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// Return the detached project tempo and meter maps and their visibility flags.
    #[wasm_bindgen(js_name=scoreTiming)]
    pub fn score_timing(&self) -> Result<String, JsError> {
        Ok(serde_json::to_string(&self.0.score_timing()?)?)
    }

    /// Apply one revision-bound score timing edit. Return whether it changed the project.
    #[wasm_bindgen(js_name=applyScoreTiming)]
    pub fn apply_score_timing(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::ScoreTiming(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// Read a single project source editor without compiling its contents.
    #[wasm_bindgen(js_name=projectCode)]
    pub fn project_code(&self, field: &str) -> Result<String, JsError> {
        let field = blue_data::project::ProjectCodeField::try_from(field.to_owned())
            .map_err(JsError::new)?;
        Ok(self.0.project_code(field)?.to_owned())
    }

    #[wasm_bindgen(js_name=applyProjectCode)]
    pub fn apply_project_code(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::ProjectCode(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// Return a detached JSON projection of the authored project opcode list.
    #[wasm_bindgen(js_name=projectOpcodeState)]
    pub fn project_opcode_state(&self) -> Result<String, JsError> {
        let state = self
            .0
            .project_opcode_state()
            .ok_or_else(|| JsError::new("No project loaded"))?;
        Ok(serde_json::to_string(&state)?)
    }

    /// Submit a revision-bound opcode text edit. Return whether it changed the project.
    #[wasm_bindgen(js_name=applyProjectOpcode)]
    pub fn apply_project_opcode(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::ProjectOpcode(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// Submit a revision-bound project opcode definition command. Return whether it committed.
    #[wasm_bindgen(js_name=applyProjectOpcodeDefinition)]
    pub fn apply_project_opcode_definition(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::ProjectOpcodeDefinition(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// Format a detached draft with the same declaration formatter as generated CSD.
    #[wasm_bindgen(js_name=formatProjectOpcodeSource)]
    pub fn format_project_opcode_source(
        &self,
        name: JsValue,
        style: JsValue,
        out_types: JsValue,
        inputs: JsValue,
        code: JsValue,
    ) -> Result<String, JsError> {
        let [
            Some(name),
            Some(style),
            Some(out_types),
            Some(inputs),
            Some(code),
        ] = [name, style, out_types, inputs, code].map(|value| value.as_string())
        else {
            return Err(JsError::new("Project UDO source fields must be strings"));
        };
        let style = match style.as_str() {
            "CLASSIC" => ProjectOpcodeStyle::Classic,
            "MODERN" => ProjectOpcodeStyle::Modern,
            _ => return Err(JsError::new("Expected CLASSIC or MODERN UDO style")),
        };
        Ok(ProjectOpcodeSnapshot::format_source(
            &name, style, &out_types, &inputs, &code,
        ))
    }

    #[wasm_bindgen(js_name=scoreTargets)]
    pub fn score_targets(&self) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.score_targets())?)
    }

    #[wasm_bindgen(js_name=scoreTimeline)]
    pub fn score_timeline(&self) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.score_timeline())?)
    }

    /// Return a detached timeline with document-local keys and clip geometry.
    #[wasm_bindgen(js_name=keyedScoreTimeline)]
    pub fn keyed_score_timeline(&self) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.keyed_score_timeline())?)
    }

    pub fn transport(&self) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.transport())?)
    }

    #[wasm_bindgen(js_name=applyTransport)]
    pub fn apply_transport(&mut self, patch: &str) -> Result<String, JsError> {
        let inverse = self.0.apply_transport(serde_json::from_str(patch)?)?;
        Ok(serde_json::to_string(&inverse)?)
    }

    /// The IDs in this projection belong to the current open document.
    /// Read one project-owned effect without exposing its mutable storage.
    #[wasm_bindgen(js_name=effectSnapshot)]
    pub fn effect_snapshot(&self, target: &str) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.effect_snapshot(target)?)?)
    }

    /// Return a detached JSON projection of one effect instance's authored UDO list.
    #[wasm_bindgen(js_name=effectOpcodeState)]
    pub fn effect_opcode_state(&self, target: JsValue) -> Result<String, JsError> {
        let target = target
            .as_string()
            .ok_or_else(|| JsError::new("Effect target must be a string"))?;
        Ok(serde_json::to_string(
            &self.0.effect_opcode_state(&target)?,
        )?)
    }

    #[wasm_bindgen(js_name=copyEffectWidgets)]
    pub fn copy_effect_widgets(&self, target: &str, widgets: &str) -> Result<String, JsError> {
        self.current()?;
        let widgets: Vec<String> = serde_json::from_str(widgets)?;
        Ok(self.0.copy_effect_widgets(target, &widgets)?)
    }

    /// Return a detached effect snapshot for paste in the same document.
    #[wasm_bindgen(js_name=copyEffect)]
    pub fn copy_effect(&self, target: &str) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.copy_effect(target)?)?)
    }

    /// Return a detached send snapshot for paste in the same document.
    #[wasm_bindgen(js_name=copySend)]
    pub fn copy_send(&self, target: &str) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.copy_send(target)?)?)
    }

    #[wasm_bindgen(js_name=mixerSendMoveChoices)]
    pub fn mixer_send_move_choices(&self, target: &str) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(
            &self.0.mixer_send_move_choices(target)?,
        )?)
    }

    #[wasm_bindgen(js_name=automationSnapshot)]
    pub fn automation_snapshot(&self) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.automation_snapshot())?)
    }

    /// Return the prepared point list without publishing a revision.
    #[wasm_bindgen(js_name=previewAutomationPoints)]
    pub fn preview_automation_points(&self, patch: &str) -> Result<String, JsError> {
        self.current()?;
        let patch = serde_json::from_str(patch)?;
        Ok(serde_json::to_string(
            &self.0.preview_automation_points(&patch)?,
        )?)
    }

    #[wasm_bindgen(js_name=applyAutomation)]
    pub fn apply_automation(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::Automation(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// Return detached curve and placement geometry for the checked range.
    #[wasm_bindgen(js_name=previewAutomationRange)]
    pub fn preview_automation_range(&self, patch: &str) -> Result<String, JsError> {
        self.current()?;
        let patch = serde_json::from_str(patch)?;
        Ok(serde_json::to_string(
            &self.0.preview_automation_range(&patch)?,
        )?)
    }

    /// Apply one range transform. Return whether geometry or curves changed.
    #[wasm_bindgen(js_name=applyAutomationRange)]
    pub fn apply_automation_range(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::AutomationRange(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// Return authored mixer settings and strips as detached JSON.
    #[wasm_bindgen(js_name=mixerSnapshot)]
    pub fn mixer_snapshot(&self) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.mixer_snapshot())?)
    }

    /// Submit a revision-bound mixer edit. Return whether it changed the project.
    #[wasm_bindgen(js_name=applyMixer)]
    pub fn apply_mixer(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::Mixer(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// Return a detached JSON marker and snap snapshot for the current revision.
    #[wasm_bindgen(js_name=markerState)]
    pub fn marker_state(&self) -> Result<String, JsError> {
        let state = self
            .0
            .marker_state()
            .ok_or_else(|| JsError::new("No project loaded"))?;
        Ok(serde_json::to_string(&state)?)
    }

    /// Submit a revision-bound marker patch. Return whether it changed the project.
    #[wasm_bindgen(js_name=applyMarker)]
    pub fn apply_marker(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::Marker(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// Move or resize a GenericScore using local beats and its opaque target ID.
    #[wasm_bindgen(js_name=applyPlacement)]
    pub fn apply_placement(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::Placement(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// Return the JSON layer descriptors for layers that can create GenericScores.
    #[wasm_bindgen(js_name=editableScoreLayers)]
    pub fn editable_score_layers(&self) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.editable_score_layers())?)
    }

    /// Author score groups, layers and placements with a revision-bound patch.
    #[wasm_bindgen(js_name=applyStructure)]
    pub fn apply_structure(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::Structure(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// Return stable target IDs and detached layer properties in timeline order.
    #[wasm_bindgen(js_name=scoreLayerTargets)]
    pub fn score_layer_targets(&self) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.score_layer_targets())?)
    }

    /// Change layer properties or a group height default at the patch revision. Return whether it changed.
    #[wasm_bindgen(js_name=applyLayer)]
    pub fn apply_layer(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::Layer(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// Copy GenericScore targets into a detached JSON clipboard.
    #[wasm_bindgen(js_name=copyScoreSelection)]
    pub fn copy_score_selection(&self, targets: &str) -> Result<String, JsError> {
        let targets: Vec<String> = serde_json::from_str(targets)?;
        Ok(serde_json::to_string(
            &self.0.copy_score_selection(&targets)?,
        )?)
    }

    /// Return detached definitions and their authored link counts.
    #[wasm_bindgen(js_name=projectSoundObjects)]
    pub fn project_sound_objects(&self) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.project_sound_objects())?)
    }

    /// Return XML for editing a definition in this project, including links.
    #[wasm_bindgen(js_name=projectSoundObjectXml)]
    pub fn project_sound_object_xml(&self, id: &str) -> Result<String, JsError> {
        self.current()?;
        self.0
            .project_sound_object_xml(id)
            .ok_or_else(|| JsError::new("Project SoundObject definition no longer exists"))
    }

    /// Export a definition suitable for an independent library.
    #[wasm_bindgen(js_name=detachedProjectSoundObjectXml)]
    pub fn detached_project_sound_object_xml(&self, id: &str) -> Result<String, JsError> {
        Ok(self.0.detached_project_sound_object_xml(id)?)
    }

    /// Export an eligible placement without its runtime identity.
    #[wasm_bindgen(js_name=placedSoundObjectXml)]
    pub fn placed_sound_object_xml(&self, target: &str) -> Result<String, JsError> {
        Ok(self.0.placed_sound_object_xml(target)?)
    }

    /// Submit a batch operation and return its JSON result, or null for a no-op.
    #[wasm_bindgen(js_name=applySelection)]
    pub fn apply_selection(&mut self, patch: &str) -> Result<String, JsError> {
        let operation = ProjectOperation::Selection(serde_json::from_str(patch)?);
        let change = self.0.submit(operation)?.map(|change| match change.kind {
            ChangeKind::Selection(selection) => selection,
            _ => unreachable!("selection operation returned a different change kind"),
        });
        Ok(serde_json::to_string(&change)?)
    }

    /// Read a detached chain in authored processing order.
    #[wasm_bindgen(js_name=noteProcessorChain)]
    pub fn note_processor_chain(&self, target: &str) -> Result<String, JsError> {
        self.current()?;
        let target = serde_json::from_str(target)?;
        Ok(serde_json::to_string(
            &self.0.note_processor_chain(&target)?,
        )?)
    }

    #[wasm_bindgen(js_name=noteProcessorCount)]
    pub fn note_processor_count(&self, target: &str) -> Result<usize, JsError> {
        self.current()?;
        let target = serde_json::from_str(target)?;
        Ok(self.0.note_processor_count(&target)?)
    }

    #[wasm_bindgen(js_name=noteProcessorPresets)]
    pub fn note_processor_presets(&self) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.note_processor_presets())?)
    }

    /// Apply a revision-bound chain and optional named preset edit.
    #[wasm_bindgen(js_name=applyNoteProcessors)]
    pub fn apply_note_processors(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::NoteProcessors(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// Return a detached property snapshot for a stable placement target.
    #[wasm_bindgen(js_name=scoreObjectProperties)]
    pub fn score_object_properties(&self, target: &str) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.object_properties(target)?)?)
    }

    /// List detached properties for supported placements in timeline order.
    #[wasm_bindgen(js_name=scoreObjectPropertiesTargets)]
    pub fn score_object_properties_targets(&self) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.object_properties_targets())?)
    }

    /// Apply a revision-bound property edit. Return whether it changed the project.
    #[wasm_bindgen(js_name=applyScoreObjectProperties)]
    pub fn apply_score_object_properties(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::ObjectProperties(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// Read the placement-scoped Machine editor and its private controls.
    #[wasm_bindgen(js_name=machineSound)]
    pub fn machine_sound(&self, target: &str) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.machine_sound(target)?)?)
    }

    /// Read the authored payload of a directly placed SoundObject.
    #[wasm_bindgen(js_name=soundObjectContent)]
    pub fn sound_object_content(&self, target: &str) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(
            &self.0.sound_object_content(target)?,
        )?)
    }

    /// Apply a revision-bound content edit without invoking a host.
    #[wasm_bindgen(js_name=applySoundObject)]
    pub fn apply_sound_object(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::SoundObject(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// Authored paths only. The embedding host decides which assets it can inspect.
    #[wasm_bindgen(js_name=repairableAudioPaths)]
    pub fn repairable_audio_paths(&self) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.repairable_audio_paths())?)
    }

    /// Atomically relink authored media using metadata verified by the host.
    #[wasm_bindgen(js_name=applyAudioRepair)]
    pub fn apply_audio_repair(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::AudioRepair(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// Create a Track AudioClip from host-verified metadata or edit a placed clip.
    #[wasm_bindgen(js_name=applyAudioClip)]
    pub fn apply_audio_clip(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::AudioClip(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// Return a detached step and row snapshot for a placed PatternObject.
    #[wasm_bindgen(js_name=patternGrid)]
    pub fn pattern_grid(&self, target: &str) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.pattern_grid(target)?)?)
    }

    /// Inspect the direct PatternObject source of this Pattern row.
    #[wasm_bindgen(js_name=patternSourceGrid)]
    pub fn pattern_source_grid(&self, row: &str, target: &str) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(
            &self.0.pattern_source_grid(row, target)?,
        )?)
    }

    #[wasm_bindgen(js_name=applyPatternSourceGrid)]
    pub fn apply_pattern_source_grid(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::PatternSourceGrid(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// List placed PatternObjects in timeline order.
    #[wasm_bindgen(js_name=patternGridTargets)]
    pub fn pattern_grid_targets(&self) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.pattern_grid_targets())?)
    }

    /// Apply a revision-bound grid edit. Return whether it changed the project.
    #[wasm_bindgen(js_name=applyPatternGrid)]
    pub fn apply_pattern_grid(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::PatternGrid(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// Return a detached PianoRoll snapshot in authored note order.
    #[wasm_bindgen(js_name=pianoRoll)]
    pub fn piano_roll(&self, target: &str) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.piano_roll(target)?)?)
    }

    /// Inspect the PianoRoll directly owned by this Pattern row.
    #[wasm_bindgen(js_name=patternSourcePianoRoll)]
    pub fn pattern_source_piano_roll(&self, row: &str, target: &str) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(
            &self.0.pattern_source_piano_roll(row, target)?,
        )?)
    }

    #[wasm_bindgen(js_name=applyPatternSourcePianoRoll)]
    pub fn apply_pattern_source_piano_roll(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::PatternSourcePianoRoll(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// Inspect the direct PianoRoll at this Clips slot and expected clip ID.
    #[wasm_bindgen(js_name=clipsPianoRoll)]
    pub fn clips_piano_roll(&self, slot: &str, target: &str) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(
            &self
                .0
                .clips_piano_roll(&serde_json::from_str(slot)?, target)?,
        )?)
    }

    #[wasm_bindgen(js_name=applyClipsPianoRoll)]
    pub fn apply_clips_piano_roll(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::ClipsPianoRoll(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// Inspect a direct Blue Live PatternGrid without enabling or triggering it.
    #[wasm_bindgen(js_name=blueLivePatternGrid)]
    pub fn blue_live_pattern_grid(&self, slot: &str, target: &str) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.blue_live_pattern_grid(
            &serde_json::from_str(slot)?,
            target,
        )?)?)
    }

    #[wasm_bindgen(js_name=applyBlueLivePatternGrid)]
    pub fn apply_blue_live_pattern_grid(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::BlueLivePatternGrid(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// Inspect a direct Blue Live PianoRoll without enabling or triggering it.
    #[wasm_bindgen(js_name=blueLivePianoRoll)]
    pub fn blue_live_piano_roll(&self, slot: &str, target: &str) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.blue_live_piano_roll(
            &serde_json::from_str(slot)?,
            target,
        )?)?)
    }

    #[wasm_bindgen(js_name=applyBlueLivePianoRoll)]
    pub fn apply_blue_live_piano_roll(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::BlueLivePianoRoll(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    /// List placed PianoRolls in timeline order.
    #[wasm_bindgen(js_name=pianoRollTargets)]
    pub fn piano_roll_targets(&self) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(&self.0.piano_roll_targets())?)
    }

    /// Apply a revision-bound piano roll note edit. Return whether it changed the project.
    #[wasm_bindgen(js_name=applyPianoRoll)]
    pub fn apply_piano_roll(&mut self, patch: &str) -> Result<bool, JsError> {
        let operation = ProjectOperation::PianoRoll(serde_json::from_str(patch)?);
        Ok(self.0.submit(operation)?.is_some())
    }

    pub fn revision(&self) -> u32 {
        self.0.revision()
    }

    pub fn patch(&self, target: Option<String>, edit: &str) -> Result<String, JsError> {
        self.current()?;
        Ok(serde_json::to_string(
            &self.0.patch(target, serde_json::from_str(edit)?),
        )?)
    }

    #[wasm_bindgen(js_name=applyPatch)]
    pub fn apply_patch(&mut self, patch: &str) -> Result<String, JsError> {
        let inverse = self.0.apply_patch(serde_json::from_str(patch)?)?;
        Ok(serde_json::to_string(&inverse)?)
    }

    /// Return a detached allocation cursor. Free it after one compilation.
    #[wasm_bindgen(js_name=tableNumbers)]
    pub fn table_numbers(&self) -> Result<TableNumbers, JsError> {
        Ok(TableNumbers(self.current()?.table_numbers()))
    }

    /// Apply a JSON ProjectEdit atomically. Returns its inverse as JSON.
    pub fn edit(&mut self, edit: &str) -> Result<String, JsError> {
        let inverse = self.0.edit(serde_json::from_str(edit)?)?;
        Ok(serde_json::to_string(&inverse)?)
    }

    /// Generate a realtime CSD snapshot. Throws for an invalid or stale project.
    #[wasm_bindgen(js_name=toCSD)]
    pub fn to_csd(&self) -> Result<String, JsError> {
        self.0.to_csd().map_err(|e| JsError::new(&e.to_string()))
    }

    /// Generate the standalone realtime CSD and its optional meter bindings as JSON.
    #[wasm_bindgen(js_name=toRealtimeCSD)]
    pub fn to_realtime_csd(&self, options: Option<String>) -> Result<String, JsError> {
        let result = self
            .0
            .to_csd_with_options(csd_options(options.as_deref())?)?;
        standalone_csd_json("csdText", result)
    }

    /// Generate a disk-render CSD string without writing or executing it.
    #[wasm_bindgen(js_name=toDiskCSD)]
    pub fn to_disk_csd(&self) -> Result<String, JsError> {
        self.0
            .to_disk_csd()
            .map_err(|e| JsError::new(&e.to_string()))
    }

    /// A playback CSD and its disposable bindings, serialized together.
    #[wasm_bindgen(js_name=toRealtimePlaybackCSD)]
    pub fn to_realtime_playback_csd(&self, options: Option<String>) -> Result<String, JsError> {
        Ok(serde_json::to_string(
            &self
                .0
                .to_realtime_playback_csd_with_options(csd_options(options.as_deref())?)?,
        )?)
    }

    /// A Blue Live snapshot and its MIDI targets. No execution is requested.
    #[wasm_bindgen(js_name=toBlueLiveCSD)]
    pub fn to_blue_live_csd(&self, options: Option<String>) -> Result<String, JsError> {
        Ok(serde_json::to_string(
            &self
                .0
                .to_blue_live_csd_with_options(csd_options(options.as_deref())?)?,
        )?)
    }

    /// Prepare startup, events and routing for a scheduler owned by the host.
    #[wasm_bindgen(js_name=toRuntimeScoreCSD)]
    pub fn to_runtime_score_csd(&self, shared: bool) -> Result<String, JsError> {
        Ok(serde_json::to_string(
            &self.0.to_runtime_score_csd(shared)?,
        )?)
    }

    /// Compile immutable synth events for the shared launcher. No I/O.
    #[wasm_bindgen(js_name=prepareClipScore)]
    pub fn prepare_clip_score(&self) -> Result<String, JsError> {
        Ok(serde_json::to_string(&self.0.prepare_clip_score()?)?)
    }

    /// Prepare a detached, bounded scheduled Score. No host code executes.
    #[wasm_bindgen(js_name=prepareScheduledScore)]
    pub fn prepare_scheduled_score(&self) -> Result<String, JsError> {
        Ok(serde_json::to_string(&self.0.prepare_scheduled_score()?)?)
    }

    /// Ask for the eligible Track's audio metadata, or finish preparation
    /// with the reply belonging to that document and revision.
    #[wasm_bindgen(js_name=prepareTrackScoreStep)]
    pub fn prepare_track_score_step(&self, resolved: Option<String>) -> Result<String, JsError> {
        use blue_data::project::{HostReply, HostRequest};

        type TrackAudioReply = (String, u32, String, HostReply);
        let document = self.0.document_id();
        let revision = self.0.revision();
        // Replay the pure preparation only. Accept the original singleton
        // tuple as well as the ordered list of already resolved sources.
        let replies = match resolved.as_deref() {
            None => Vec::new(),
            Some(text) if text.len() > 8 * 1024 * 1024 => {
                return Err(JsError::new("Track audio replies are too large."));
            }
            Some(text) => serde_json::from_str::<Vec<TrackAudioReply>>(text)
                .or_else(|_| serde_json::from_str::<TrackAudioReply>(text).map(|one| vec![one]))?,
        };
        if replies.len() > 64
            || replies.iter().any(|(owner, requested_revision, _, _)| {
                owner != document || *requested_revision != revision
            })
        {
            return Err(JsError::new(
                "The Track audio request is stale or exceeds the source limit.",
            ));
        }
        let mut replies = replies.into_iter();
        let mut pending = None;
        let result = self.0.prepare_track_score(&mut |request| match replies.next() {
            Some((_, _, requested_path, reply))
                if matches!(&request, HostRequest::Audio { path } if path == &requested_path) => Ok(reply),
            Some(_) => Err("The Track audio reply addresses a different source.".into()),
            None => {
                pending = Some(request);
                Err("Awaiting Track audio metadata.".into())
            }
        });
        if let Some(request) = pending {
            return Ok(
                json!({ "document": document, "revision": revision, "request": request })
                    .to_string(),
            );
        }
        let score = result?;
        if replies.next().is_some() {
            return Err(JsError::new("Unexpected extra Track audio metadata."));
        }
        let mut value = serde_json::to_value(&score)?;
        if let [event] = score.events.as_slice()
            && event.stretch.is_none()
        {
            value["event"] = serde_json::to_value(event)?;
        }
        Ok(json!({ "score": value }).to_string())
    }

    /// Replay only the pure Rust part with responses from this operation.
    /// The JS owner performs each external request once outside this borrow.
    /// An optional JSON object supplies verified channel counts by authored path.
    /// The final step includes meter bindings when explicitly requested for realtime.
    #[wasm_bindgen(js_name = compileStep)]
    pub fn compile_step(
        &self,
        disk: bool,
        replies: &str,
        python_processor: Option<bool>,
        audio_layout: Option<String>,
        options: Option<String>,
    ) -> Result<String, JsError> {
        use blue_data::project::HostReply;
        use std::collections::HashMap;
        const MAX_REQUESTS: usize = 256;
        if replies.len() > 8 * 1024 * 1024 {
            return Err(JsError::new("Host replies exceed 8 MiB"));
        }
        let items: Vec<HostReply> = serde_json::from_str(replies)?;
        let count = items.len();
        if count > MAX_REQUESTS {
            return Err(JsError::new("Too many host replies"));
        }
        let channels: HashMap<String, u32> = if let Some(layout) = audio_layout.as_deref() {
            if layout.len() > 8 * 1024 * 1024 {
                return Err(JsError::new("Host audio layout exceeds 8 MiB"));
            }
            let channels: HashMap<String, u32> = serde_json::from_str(layout)?;
            if channels
                .iter()
                .any(|(path, &channels)| path.is_empty() || path.contains('\0') || channels == 0)
            {
                return Err(JsError::new(
                    "Host audio layout requires valid paths and positive channel counts",
                ));
            }
            channels
        } else {
            HashMap::new()
        };
        let mut responses = items.into_iter();
        let mut pending = None;
        let result = self.0.compile_with_host_audio_layout_and_options(
            disk,
            python_processor.unwrap_or(false),
            &channels,
            csd_options(options.as_deref())?,
            &mut |request| {
                responses.next().ok_or_else(|| {
                    pending = Some(request);
                    "Awaiting host response".to_owned()
                })
            },
        );
        if responses.len() != 0 {
            return Err(JsError::new("Unexpected extra host responses"));
        }
        if let Some(request) = pending {
            if count == MAX_REQUESTS {
                return Err(JsError::new("Too many host requests"));
            }
            return Ok(json!({"request": request}).to_string());
        }
        standalone_csd_json("csd", result?)
    }

    /// Return a detached canonical XML string. Throws if no project has loaded.
    #[wasm_bindgen(js_name=saveXml)]
    pub fn save_xml(&self) -> Result<String, JsError> {
        self.current()?
            .checked_save_xml()
            .map_err(|error| JsError::new(&error))
    }
}

fn csd_options(input: Option<&str>) -> Result<CsdOptions, JsError> {
    let Some(input) = input else {
        return Ok(CsdOptions::default());
    };
    if !input.trim_start().starts_with('{') {
        return Err(JsError::new("CSD options must be a JSON object"));
    }
    Ok(serde_json::from_str(input)?)
}

fn standalone_csd_json(field: &str, result: RenderCsdResult) -> Result<String, JsError> {
    let mut response = serde_json::Map::new();
    response.insert(field.to_owned(), serde_json::Value::String(result.csd_text));
    if let Some(bindings) = result.meter_binding_map {
        response.insert(
            "meterBindingMap".to_owned(),
            serde_json::to_value(bindings)?,
        );
    }
    Ok(serde_json::to_string(&response)?)
}

impl Project {
    fn current(&self) -> Result<&BlueData, JsError> {
        self.0
            .project()
            .ok_or_else(|| JsError::new("No project loaded"))
    }
}

#[wasm_bindgen]
pub struct TableNumbers(blue_data::project::TableNumbers);

#[wasm_bindgen]
impl TableNumbers {
    pub fn reserve(&mut self, number: u32) {
        self.0.reserve(number);
    }

    #[wasm_bindgen(js_name=takeNext)]
    pub fn take_next(&mut self) -> Option<u32> {
        self.0.next()
    }
}
