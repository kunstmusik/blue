//! In-memory .blue models. File access, application state and playback belong to the host.
mod audio_clip;
pub use audio_clip::{AudioClipEdit, AudioClipMediaView, AudioClipPatch, AudioClipSpeedMode};
mod automation;
mod auxiliary;
pub use automation::{
    AutomationCurve, AutomationEdit, AutomationLayer, AutomationParameter, AutomationPatch,
    AutomationSnapshot,
};
pub use auxiliary::{
    BlueLiveBatch, BlueLiveCell, BlueLiveEdit, BlueLiveField, BlueLiveNote, BlueLiveOnLoad,
    BlueLivePatch, BlueLivePatternGridPatch, BlueLivePianoRollPatch, BlueLiveRun, BlueLiveRuntimes,
    BlueLiveSet, BlueLiveSlot, BlueLiveSnapshot, BlueLiveSoundType, BlueLiveTrigger,
    BlueLiveTriggerRequest,
};
mod blue_x7;
pub use blue_x7::{
    BlueX7Control, BlueX7Edit, BlueX7SysexError, BlueX7SysexPreview, BlueX7View,
    inspect_blue_x7_sysex,
};
mod bsb;
pub use bsb::{
    BsbAxis, BsbBankSlider, BsbBinding, BsbBindingLock, BsbDropdownItem, BsbDropdownItemEdit,
    BsbEdit, BsbFont, BsbGrid, BsbGridStyle, BsbInterface, BsbKind, BsbLine, BsbLineEdit,
    BsbLineSeparator, BsbOrientation, BsbPosition, BsbPreset, BsbPresetEdit, BsbPresetNode,
    BsbProperty, BsbReplacementKey, BsbResolution, BsbWidget, BsbWidgetType,
};
mod clips;
pub use clips::{
    ClipCheckDiagnostic, ClipCheckKind, ClipLaunchMode, ClipLaunchQuantization, ClipLibrarySource,
    ClipMode, ClipSoundType, ClipsCell, ClipsCellContent, ClipsEdit, ClipsExpected, ClipsPatch,
    ClipsPianoRollPatch, ClipsPlacementPatch, ClipsPlacementPreview, ClipsPlacementRequest,
    ClipsPlacementRow, ClipsScene, ClipsSlot, ClipsSnapshot, ClipsTrack,
};
mod code;
pub use code::{ProjectCodeField, ProjectCodePatch};
mod coordinate;
mod csd;
mod csound_import;
pub use csd::{
    AutomatedLauncherBinding, DynamicMixerKind, DynamicMixerTarget, LiveMixerCandidate,
    LiveMixerDelay, LiveMixerGain, LiveMixerGainAutomation, LiveMixerInput, LiveMixerLane,
    LiveMixerPrivateGainOwner, LiveMixerProcessor, LiveMixerRouteSend, LiveMixerRouteStrip,
    LiveMixerRoutingBinding, LiveMixerRoutingCandidate, LiveMixerRoutingGraph,
    LiveMixerRoutingOwners, LiveMixerRoutingStartup, LiveMixerStartup, LiveMixerStateful,
    MAX_LIVE_MIXER_PROCESSORS, PreparedAutomatedLauncher,
};
pub use csound_import::{CsoundImport, CsoundScoreImport, import_csd, import_orc_sco};
mod engine_plan;
pub use engine_plan::{
    EngineAutomation, EngineAutomationValue, EngineControl, EngineControlPolicy, EngineCurve,
    EngineLiveState, EngineLiveUpdate, EngineManualValue, EnginePlan, LiveControlError,
    MachineApplyReport, MachineAudioSource, MachineChannelOwner, MachineReplacement, StockScore,
};
mod format;
mod host;
pub use host::{CompileHost, HostNote, HostReply, HostRequest};
mod instrument;
pub use instrument::editing::{
    ArrangementActionKind, ArrangementChange, ArrangementEdit, ArrangementPatch,
    InstrumentClipboard,
};
mod markers;
pub use markers::{MARKER_SNAP_VALUES, MarkerEdit, MarkerPatch, MarkerSnapshot, MarkerState};
mod metadata;
pub use metadata::ClojureDependency;
mod midi;
pub use midi::{
    MidiInputEdit, MidiInputPatch, MidiInputScale, MidiInputSnapshot, MidiKeyMapping,
    MidiVelocityMapping,
};
mod migration;
mod mixer;
pub use mixer::{
    EffectEdit, EffectSnapshot, EffectTransfer, MixerChannel, MixerChannelKind, MixerEdit,
    MixerEntry, MixerEntryKind, MixerEntryTransfer, MixerOutputChoice, MixerPanControl,
    MixerPanMode, MixerPatch, MixerRoutingIssue, MixerSend, MixerSendMoveChoice, MixerSnapshot,
    MixerTap, PendingMixerDependency, SendTransfer, SupersededMixerRelease,
};
mod opcode;
pub use opcode::{
    OpcodeDefinition, ProjectOpcodeDefinitionPatch, ProjectOpcodeEdit, ProjectOpcodeMoveDirection,
    ProjectOpcodePatch, ProjectOpcodeSnapshot, ProjectOpcodeState, ProjectOpcodeStyle,
};
mod properties;
pub use properties::{
    ProjectProperties, ProjectPropertiesEdit, ProjectPropertiesPatch, ProjectPropertyField,
};
mod resource;
pub use resource::{
    Resource, ResourceField, ResourceFieldKey, ResourceKind, ResourceKnobEdit, ResourceLoad,
    ResourceOpcode, ResourceOpcodeEdit, ResourceOrigin, ResourcePianoRoll, ResourcePreview,
    ResourceSnapshot, ResourceSource, read_resource_xml,
};
mod score;
pub use score::ProjectSoundObject;
pub use score::audio_repair::{AudioRepairPatch, AudioRepairReplacement};
pub use score::automation_range::{
    AutomationRangeLine, AutomationRangeLinePreview, AutomationRangePatch,
    AutomationRangePlacementPreview, AutomationRangePreview, AutomationRangeRow,
    AutomationRangeTransform, AutomationScaleEdge,
};
pub use score::jmask::editing::{
    JMaskAccumulator, JMaskContent, JMaskDistribution, JMaskGenerationMode, JMaskGenerator,
    JMaskMask, JMaskParameter, JMaskProbability, JMaskQuantizer, JMaskTable, JMaskTablePoint,
};
pub use score::layers::{
    LayerEdit, LayerHeightUpdate, LayerMuteSoloAuthority, LayerPatch, ScoreLayerTarget,
    TrackInstrumentKind,
};
pub use score::line_editing::{NamedScoreLine, ScoreLine, ScoreLinePoint, ZakScoreLine};
pub use score::machine::editing::{
    MachineEdit, MachineLanguage, MachineOutput, MachineParameter, MachineScoreMode, MachineSound,
    MachineTextChange, MachineTextField,
};
pub use score::media::TrackClipDetails;
pub use score::object_properties::{
    ObjectProperties, ObjectPropertiesKind, ObjectPropertiesPatch, ObjectPropertyEdit, ObjectTime,
};
pub use score::pattern_grid::{
    PatternCell, PatternGridEdit, PatternGridPatch, PatternGridProjection, PatternGridTarget,
    PatternRowChange, PatternRowProjection, PatternSourceGridPatch,
};
pub use score::patterns::{MAX_PATTERN_CELL_INDEX, MAX_PATTERN_CELL_WRITES, PatternCellUpdate};
pub use score::piano::{
    PatternSourcePianoRollPatch, PianoAuditionField, PianoAuditionNote, PianoAuditionPitch,
    PianoFieldDefinition, PianoFieldType, PianoFieldValue, PianoNoteClipboard, PianoNoteDetails,
    PianoNoteMove, PianoNotePaste, PianoNoteProjection, PianoNoteResize, PianoRollEdit,
    PianoRollOwner, PianoRollPatch, PianoRollProjection, PianoRollTarget, PianoRollZoom,
};
pub use score::placement::{PlacementEdit, PlacementPatch, TimeBehavior};
pub use score::processors::editing::{
    NoteProcessor, NoteProcessorEdit, NoteProcessorKind, NoteProcessorPatch, NoteProcessorPreset,
    NoteProcessorTarget, NoteProcessorTuning,
};
pub use score::script_editing::ScoreScriptLanguage;
pub use score::selection::{
    ScoreClipboard, ScoreClipboardEntry, SelectionChange, SelectionEdit, SelectionMove,
    SelectionPatch, SelectionTransform,
};
pub use score::sound_object_editing::{SoundObjectContent, SoundObjectEdit, SoundObjectPatch};
pub use score::structure::{
    EditableScoreLayer, ScoreGroupType, StructureChange, StructureEdit, StructurePatch,
};
pub use score::timeline::{
    KeyedTimelineClip, KeyedTimelineGroup, KeyedTimelineLayer, KeyedTimelineObject,
    PolyObjectChild, ScoreEntryTarget, ScoreLayerEntry, ScoreLayerInspectionError, TimelineGroup,
    TimelineLayer, TimelineObject,
};
pub use score::tracker::editing::{
    TrackerColumn, TrackerColumnKind, TrackerContent, TrackerRow, TrackerTrack,
};
pub use timing::{
    DefaultLayerGroup, NewProjectDefaults, ObjectTimeBase, ScoreTimingEdit, ScoreTimingPatch,
    ScoreTimingView,
};
mod tables;
pub use tables::TableNumbers;
mod editing;
mod operation;
pub use editing::error::EditError;
use editing::identity::IdentityIndex;
pub use editing::identity::{
    AssignmentKey, ClipKey, GroupKey, LayerKey, PianoNoteKey, PlacementKey,
};
pub use editing::{
    InstrumentEdit, InstrumentTarget, OrchestraInputTarget, ProjectPatch, ScoreTarget,
};
pub use operation::{
    ChangeKind, HistoryState, LiveEdit, ProjectChange, ProjectOperation, UndoRecord,
};
mod scratch_pad;
mod scripts;
pub use scratch_pad::{ScratchPadEdit, ScratchPadPatch, ScratchPadSnapshot};
pub use scripts::{ScriptKind, ScriptNeeds};
mod timing;
mod transport;
pub use transport::{RenderRange, Transport, TransportPatch};
mod xml;

use auxiliary::LiveData;
pub use csd::{
    BlueX7Binding, ChannelPannerBinding, ClipHost, ClipUpdateBatch, ClipUpdateRefusal,
    CompileError, CompiledClipGraph, CompiledInstrument, CompiledTrackInstrument, CsdOptions,
    EFFECT_FAILED, GateLocator, LiveOrchestraOwner, LiveOrchestraOwnerChange, LiveOrchestraPlan,
    MeterBindingMap, MeterChannelBinding, MeterChannelKind, MidiInstrumentTarget, MixerGate,
    MixerGateBindings, PannerBindings, PlaybackParameter, PreparedClip, PreparedClipEvent,
    PreparedClipScore, PreparedClipUpdate, PreparedTrackEvent, PreparedTrackScore,
    PreparedTrackStretch, RenderCsdResult, RuntimeScoreCsd, ScheduledNoteMove, ScheduledScore,
    ScheduledScoreEvent, ScheduledTempoPoint, SharedLiveOrchestraPlan, SharedOrchestraBank,
    SharedOrchestraMove, SharedOrchestraOwnerChange, StringChannelBinding,
};
use format::blue_number;
pub use format::java_double;
use instrument::Arrangement;
use metadata::{Markers, PluginData};
use midi::MidiInputProcessor;
use mixer::Mixer;
use opcode::OpcodeList;
use properties::Properties;
use score::Score;
use serde::Serialize;
pub use xml::Issue;
use xml::{Element, Result, Writer, number, valid_text};

const PROJECT_XML_VERSION: &str = "2.10.1";
const MAX_SCHEDULED_PFIELDS: usize = 64;

#[derive(Debug, Serialize)]
pub struct XmlSource {
    pub kind: &'static str,
    pub label: String,
}

/// Each issue refers to the original XML, including after a migration.
#[derive(Debug, Serialize)]
pub struct Diagnostic {
    pub source: XmlSource,
    #[serde(flatten)]
    pub issue: Issue,
}

/// Only a successful read replaces the current value. Warnings can accompany
/// success, or precede a subsequent error.
#[derive(Debug, Serialize)]
pub struct LoadReport {
    pub ok: bool,
    pub diagnostics: Vec<Diagnostic>,
}

/// Identity of a single publication. Undo revisits a history state, but
/// never republishes with an earlier token, even after revision folding.
#[derive(Retained, Clone, Debug, Default, PartialEq, Eq)]
pub struct Publication(HistoryState);

/// Caller-owned slot for a single project. Cloning copies all project data
/// independently, preserving the original document's identities.
#[derive(Retained, Clone, Debug, Default)]
pub struct ProjectDocument {
    current: Option<BlueData>,
    document: String,
    identities: IdentityIndex,
    history_state: HistoryState,
    publication: Publication,
    next_redo: Option<HistoryState>,
    revision: u32,
    // Only a single Send-off operation on this revision may request a
    // closure against retained inserts. Never infer intent from the graph.
    last_send_off: Option<editing::identity::NodeId>,
    last_placement: Option<(Publication, mixer::PlacementIntent)>,
    // A replay never asserts a new placement. Only the immediately preceding
    // publication can prove which observed removal this inverse revisits.
    last_removal_replay: Option<(Publication, editing::identity::NodeId)>,
    // A detached intermediate image has the real move revision but no edit authority.
    routing_projection: bool,
    // Recovery may still inspect or save the previous project after a rejected
    // replacement. Playback must target a successfully loaded document.
    load_failed: bool,
}

impl ProjectDocument {
    pub fn publication(&self) -> Publication {
        self.publication.clone()
    }

    fn set_revision(&mut self, revision: u32) {
        self.publication = Publication::default();
        self.revision = revision;
        self.last_send_off = None;
        self.last_placement = None;
        self.last_removal_replay = None;
    }

    /// Parse a replacement in isolation. The caller must provide a fresh ID
    /// namespace per load (e.g. a UUID). Only missing parameter IDs use it.
    pub fn load_xml(&mut self, xml: &str, label: &str, id_prefix: &str) -> LoadReport {
        let mut issues = vec![];
        let candidate = BlueData::read(xml, id_prefix, &mut issues).and_then(|mut project| {
            let identities = IdentityIndex::build(&mut project).map_err(identity_issue)?;
            let document = editing::document_id(id_prefix).map_err(identity_issue)?;
            Ok((project, identities, document))
        });
        let ok = candidate.is_ok();
        self.load_failed = !ok;
        match candidate {
            Ok((project, identities, document)) => {
                self.document = document;
                self.identities = identities;
                self.history_state = HistoryState::default();
                self.next_redo = None;
                self.set_revision(0);
                self.routing_projection = false;
                self.current = Some(project);
            }
            Err(issue) => issues.push(*issue),
        }
        let diagnostics = issues
            .into_iter()
            .map(|issue| Diagnostic {
                issue,
                source: XmlSource {
                    kind: "project",
                    label: label.to_owned(),
                },
            })
            .collect();
        LoadReport { ok, diagnostics }
    }

    pub fn project(&self) -> Option<&BlueData> {
        self.current.as_ref()
    }
}

fn identity_issue(error: EditError) -> Box<Issue> {
    Box::new(Issue {
        code: "identity".into(),
        severity: "error",
        path: "/blueData".into(),
        member: None,
        value: None,
        message: error.to_string(),
        recovery: "Reopen the project in a fresh application session.".into(),
        line: None,
        column: None,
    })
}

/// An absent field leaves that value unchanged.
#[derive(Retained, Debug, Clone, Serialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectEdit {
    pub title: Option<String>,
    pub score_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instrument: Option<InstrumentEdit>,
}

/// Read-only projection of the first assigned voice and editable score phrase.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectView<'a> {
    pub title: &'a str,
    pub score_text: &'a str,
    /// Both fields are absent for an empty arrangement.
    pub instrument_text: Option<&'a str>,
    pub arrangement_id: Option<&'a str>,
    /// Volume, Pan, Width, Dual Left, Dual Right.
    pub parameter_ids: [&'a str; 5],
}

/// The sole owner of modeled project content. The raw XML tree is discarded before a document becomes available.
#[derive(Retained, Clone, Debug)]
pub struct BlueData {
    properties: Properties,
    assignment: Arrangement,
    mixer: Mixer,
    tables: String,
    opcodes: OpcodeList,
    markers: Markers,
    plugins: PluginData,
    global_orc: String,
    global_sco: String,
    live: LiveData,
    score: Score,
    clips: Option<clips::Clips>,
    scratch_text: String,
    word_wrap: bool,
    render_start: f64,
    render_end: f64,
    loop_rendering: bool,
    midi: MidiInputProcessor,
}

impl BlueData {
    /// Mixer activation also determines where audio-mode track flags come from.
    pub fn mixer_enabled(&self) -> bool {
        self.mixer.enabled
    }

    fn read(xml: &str, id_prefix: &str, warnings: &mut Vec<Issue>) -> Result<Self> {
        let mut root = Element::parse(xml)?;
        migration::prepare(&mut root, warnings)?;
        let opcodes = OpcodeList::project(&root, warnings)?;
        let properties = Properties::read(root.required("projectProperties")?, warnings)?;
        let global = root
            .take("globalOrcSco")
            .unwrap_or_else(|| Element::container("globalOrcSco", root.path.clone()));
        global.shape(&[], &["globalOrc", "globalSco"], &[])?;
        let scratch = root
            .take("scratchPadData")
            .unwrap_or_else(|| Element::container("scratchPadData", root.path.clone()));
        scratch.shape(&[], &["scratchText", "isWordWrapEnabled"], &[])?;
        let render_start = root
            .one("renderStartTime")
            .map(Element::number)
            .transpose()?
            .unwrap_or(0.0);
        let render_end = root
            .one("renderEndTime")
            .map(Element::number)
            .transpose()?
            .unwrap_or(-1.0);
        if render_start < 0.0 {
            let start = root.required("renderStartTime")?;
            return Err(start.issue(
                "value",
                None,
                Some(start.text()?),
                "Render start must be nonnegative.",
                "Supply a nonnegative render start.",
            ));
        }
        if render_end < 0.0 && render_end != -1.0 {
            let end = root.required("renderEndTime")?;
            return Err(end.issue(
                "value",
                None,
                Some(end.text()?),
                "Render end must be nonnegative or -1.",
                "Supply a valid render end.",
            ));
        }
        if render_end != -1.0 && render_start > render_end {
            return Err(root.required("renderEndTime")?.issue(
                "conflict",
                None,
                None,
                "Render end precedes render start.",
                "Choose an ordered render range.",
            ));
        }
        let parameter_ids = migration::ParameterIds::new(&root, id_prefix);
        let score = Score::read(
            &root,
            &parameter_ids,
            properties::score_sample_rate(&properties.sample_rate),
            warnings,
        )?;
        let mixer = Mixer::read(&root, &parameter_ids, warnings)?;
        mixer.validate_track_associations(&score, root.one("mixer"))?;
        let clips = root
            .one("clips")
            .map(|n| clips::Clips::read(n, &score, warnings))
            .transpose()?;
        let assignment = root
            .one("arrangement")
            .map(|node| Arrangement::read(node, warnings, &parameter_ids))
            .transpose()?
            .unwrap_or_default();
        Ok(Self {
            properties,
            assignment,
            mixer,
            opcodes,
            markers: Markers::read(root.one("markersList"))?,
            plugins: PluginData::read(root.one("pluginData"))?,
            tables: root.string_or("tables", "")?,
            global_orc: global.string_or("globalOrc", "")?,
            global_sco: global.string_or("globalSco", "")?,
            live: LiveData::read(root.one("liveData"), &score, warnings)?,
            score,
            clips,
            scratch_text: scratch.string_or("scratchText", "")?,
            word_wrap: scratch.bool_or("isWordWrapEnabled", true)?,
            render_start,
            render_end,
            loop_rendering: root.bool_or("loopRendering", false)?,
            midi: MidiInputProcessor::read(root.one("midiInputProcessor"))?,
        })
    }

    pub fn view(&self) -> ProjectView<'_> {
        let first = self.assignment.iter().next();
        ProjectView {
            title: &self.properties.title,
            score_text: self.score.text(),
            instrument_text: first.map(|a| a.instrument.text.as_str()),
            arrangement_id: first.map(|a| a.id.as_str()),
            parameter_ids: self.mixer.ids(),
        }
    }

    /// Apply the reader's depth, node and path limits before publishing
    /// canonical XML. Repeated duplication can grow a valid project beyond
    /// those limits. Do this at the file boundary, never on a pointer move.
    pub fn checked_save_xml(&self) -> std::result::Result<String, String> {
        let xml = self.save_xml();
        Element::parse(&xml).map_err(|issue| format!(
            "Cannot reopen the edited project XML ({}). Undo the last change or reduce the score before saving.", issue.message
        ))?;
        Ok(xml)
    }

    /// Produce detached canonical XML in the TypeScript writer's section order.
    pub fn save_xml(&self) -> String {
        self.save_xml_with_mixer(&self.mixer)
    }

    fn save_xml_with_mixer(&self, mixer: &Mixer) -> String {
        let mut w = Writer::default();
        w.open("blueData", &[("version", PROJECT_XML_VERSION)]);
        self.properties.write(&mut w);
        self.assignment.write(&mut w);
        mixer.write(&mut w);
        w.leaf("tables", &self.tables);
        self.score.write_library(&mut w);
        w.open("globalOrcSco", &[]);
        w.leaf("globalOrc", &self.global_orc);
        w.leaf("globalSco", &self.global_sco);
        w.close("globalOrcSco");
        self.opcodes.write(&mut w);
        self.live.write(&mut w);
        self.score.write(&mut w);
        if let Some(clips) = &self.clips {
            clips.write(&mut w);
        }
        w.open("scratchPadData", &[]);
        w.leaf("isWordWrapEnabled", self.word_wrap);
        w.leaf("scratchText", &self.scratch_text);
        w.close("scratchPadData");
        self.score.write_processor_map(&mut w);
        w.leaf("renderStartTime", number(self.render_start));
        w.leaf("renderEndTime", number(self.render_end));
        self.markers.write(&mut w);
        w.leaf("loopRendering", self.loop_rendering);
        self.midi.write(&mut w);
        self.plugins.write(&mut w);
        w.close("blueData");
        w.finish()
    }
}

pub use score::freeze::{FreezeMode, FreezePatch};
