import type { BsbDesignEdit, BsbInterface } from './bsb.js';

export type * from './bsb.js';

export interface ProjectBindings {
  Project: new () => {
    loadXml(xml: string, label: string, idPrefix: string): string;
    inspect(): string;
    scoreTimeline(): string;
    keyedScoreTimeline(): string;
    instrumentTargets(): string;
    instrumentOpcodeState(target: string): string;
    bsbInterface(target: string): string;
    exportBsbPreset(target: string, path: string): string;
    copyBsbWidgets(target: string, widgets: string): string;
    copyInstrument(target: string): string;
    copyLibraryInstrument(target: string): string;
    applyArrangement(input: string): string;
    projectProperties(): string;
    applyProjectProperties(patch: string): boolean;
    scratchPad(): string;
    applyScratchPad(patch: string): boolean;
    midiInput(): string;
    applyMidiInput(patch: string): boolean;
    mapMidiInput(key: number, velocity: number): string;
    midiInputTarget(): number;
    blueLive(): string;
    applyBlueLive(patch: string): boolean;
    prepareBlueLiveTrigger(request: string): string;
    clipsSnapshot(): string;
    clipsClipText(slot: string, id: string): string;
    copyClipXml(slot: string, id: string): string;
    applyClips(patch: string): boolean;
    previewClipsPlacement(request: string): string;
    applyClipsPlacement(patch: string): boolean;
    scoreTiming(): string;
    applyScoreTiming(patch: string): boolean;
    projectCode(field: ProjectCodeField): string;
    applyProjectCode(patch: string): boolean;
    projectOpcodeState(): string;
    applyProjectOpcode(input: string): boolean;
    applyProjectOpcodeDefinition(input: string): boolean;
    formatProjectOpcodeSource(
      name: string,
      style: ProjectOpcodeSource['style'],
      outTypes: string,
      inputs: string,
      code: string,
    ): string;
    scoreTargets(): string;
    transport(): string;
    applyTransport(input: string): string;
    effectSnapshot(target: string): string;
    effectOpcodeState(target: string): string;
    copyEffectWidgets(target: string, widgets: string): string;
    copyEffect(target: string): string;
    copySend(target: string): string;
    mixerSendMoveChoices(target: string): string;
    mixerSnapshot(): string;
    automationSnapshot(): string;
    previewAutomationPoints(input: string): string;
    applyAutomation(input: string): boolean;
    previewAutomationRange(input: string): string;
    applyAutomationRange(input: string): boolean;
    applyMixer(input: string): boolean;
    markerState(): string;
    applyMarker(input: string): boolean;
    applyPlacement(input: string): boolean;
    editableScoreLayers(): string;
    applyStructure(input: string): boolean;
    scoreLayerTargets(): string;
    applyLayer(input: string): boolean;
    copyScoreSelection(targets: string): string;
    projectSoundObjects(): string;
    projectSoundObjectXml(id: string): string;
    detachedProjectSoundObjectXml(id: string): string;
    placedSoundObjectXml(target: string): string;
    applySelection(input: string): string;
    noteProcessorChain(target: string): string;
    noteProcessorCount(target: string): number;
    noteProcessorPresets(): string;
    applyNoteProcessors(patch: string): boolean;
    scoreObjectProperties(target: string): string;
    scoreObjectPropertiesTargets(): string;
    applyScoreObjectProperties(input: string): boolean;
    machineSound(target: string): string;
    soundObjectContent(target: string): string;
    applySoundObject(input: string): boolean;
    repairableAudioPaths(): string;
    applyAudioRepair(input: string): boolean;
    applyAudioClip(input: string): boolean;
    patternGrid(target: string): string;
    patternSourceGrid(row: string, target: string): string;
    applyPatternSourceGrid(patch: string): boolean;
    patternGridTargets(): string;
    applyPatternGrid(input: string): boolean;
    pianoRoll(target: string): string;
    patternSourcePianoRoll(row: string, target: string): string;
    applyPatternSourcePianoRoll(input: string): boolean;
    blueLivePatternGrid(slot: string, target: string): string;
    blueLivePianoRoll(slot: string, target: string): string;
    applyBlueLivePatternGrid(input: string): boolean;
    applyBlueLivePianoRoll(input: string): boolean;
    clipsPianoRoll(slot: string, target: string): string;
    applyClipsPianoRoll(input: string): boolean;
    pianoRollTargets(): string;
    applyPianoRoll(input: string): boolean;
    revision(): number;
    patch(target: string | null, input: string): string;
    applyPatch(input: string): string;
    saveXml(): string;
    edit(input: string): string;
    toCSD(): string;
    /** Standalone realtime CSD and optional meter bindings as JSON. */
    toRealtimeCSD?(options?: string): string;
    toDiskCSD(): string;
    prepareClipScore(): string;
    prepareScheduledScore(): string;
    prepareTrackScoreStep(resolved?: string): string;
    compileStep(
      disk: boolean,
      replies: string,
      pythonProcessor?: boolean,
      audioLayout?: string,
      options?: string,
    ): string;
    free(): void;
  };
}

/** One detached UDO definition for exchange between owners or documents. */
export interface OpcodeDefinition {
  id?: never;
  name: string;
  style: 'CLASSIC' | 'MODERN';
  outTypes: string;
  /** Input types for classic definitions and argument declarations for modern ones. */
  inputs: string;
  code: string;
  comments: string;
}

export interface ProjectOpcodeSnapshot extends Omit<OpcodeDefinition, 'id'> {
  id: string;
}

/** Standalone WASM functions used by the UDO exchange helpers. */
export interface OpcodeTransferBindings {
  parseOpcodeXml(xml: string): string;
  parseCsoundOpcodes(source: string): string;
  writeOpcodeXml(definitionJson: string): string;
  formatOpcodeDefinitionSource(definitionJson: string): string;
}

/** Parse one standalone Blue UDO XML document. */
export function parseOpcodeXml(bindings: OpcodeTransferBindings, xml: string): OpcodeDefinition;

/** Parse all Csound UDO declarations or throw if any declaration is invalid. */
export function parseCsoundOpcodes(
  bindings: OpcodeTransferBindings,
  source: string,
): OpcodeDefinition[];

/** Write a detached UDO to standalone Blue XML. */
export function writeOpcodeXml(
  bindings: OpcodeTransferBindings,
  definition: OpcodeDefinition,
): string;

/** Format a detached UDO as Csound source. */
export function formatOpcodeDefinitionSource(
  bindings: OpcodeTransferBindings,
  definition: OpcodeDefinition,
): string;

/** The declaration and code fields needed to format a detached UDO draft. */
export type ProjectOpcodeSource = Pick<
  ProjectOpcodeSnapshot,
  'name' | 'style' | 'outTypes' | 'inputs' | 'code'
> & { id?: never; comments?: never };

export interface ProjectOpcodeState {
  document: string;
  revision: number;
  opcodes: ProjectOpcodeSnapshot[];
}

export type ClojureDependency = { coordinates: string; version: string };
export type MidiKeyMapping = 'MIDI' | 'PCH' | 'OCT' | 'CONSTANT' | 'TUNING_BLUE_PCH' | 'TUNING_CPS';
export type MidiVelocityMapping = 'MIDI' | 'CONSTANT' | 'AMP_0DBFS' | 'AMP';
export type MidiInputScale = {
  name: string;
  baseFrequency: number;
  octave: number;
  ratios: number[];
};
export type MidiInputSnapshot = {
  keyMapping: MidiKeyMapping;
  velocityMapping: MidiVelocityMapping;
  pitchConstant: string;
  ampConstant: string;
  scale: MidiInputScale;
};
export type MidiInputEdit = Partial<MidiInputSnapshot>;
export type MidiInputPatch = {
  document: string;
  revision: number;
  edit: MidiInputEdit;
};

export type BlueLiveSlot = { column: number; row: number };
export type BlueLiveCell = {
  slot: BlueLiveSlot;
  id: string;
  enabled: boolean;
  name: string;
  kind: string;
  scoreText: string | null;
  scriptText: string | null;
};
export type BlueLiveSet = { name: string; ids: string[] };
export type BlueLiveSnapshot = {
  document: string;
  revision: number;
  columns: number;
  rows: number;
  cells: BlueLiveCell[];
  sets: BlueLiveSet[];
  tempo: number;
  repeat: number;
  repeatEnabled: boolean;
  liveCodeText: string;
};
export type BlueLiveSoundType =
  | 'external'
  | 'genericScore'
  | 'jMask'
  | 'machine'
  | 'patternObject'
  | 'pianoRoll'
  | 'pythonObject'
  | 'javaScriptObject'
  | 'trackerObject';
export type BlueLiveEdit =
  | { kind: 'create'; slot: BlueLiveSlot }
  | {
      kind: 'createSoundObject';
      slot: BlueLiveSlot;
      objectType: BlueLiveSoundType;
      expectedId: string | null;
    }
  | { kind: 'replaceFromXml'; slot: BlueLiveSlot; xml: string; expectedId: string | null }
  | { kind: 'rename'; id: string; name: string }
  | { kind: 'cut'; id: string }
  | { kind: 'paste'; xml: string; slot: BlueLiveSlot }
  | { kind: 'setEnabled'; id: string; enabled: boolean }
  | { kind: 'setScoreText'; id: string; text: string }
  | { kind: 'setScriptText'; id: string; text: string }
  | { kind: 'clear'; id: string }
  | { kind: 'move' | 'copy'; id: string; slot: BlueLiveSlot }
  | { kind: 'insertRow' | 'removeRow' | 'insertColumn' | 'removeColumn'; index: number }
  | { kind: 'setTempo'; tempo: number }
  | { kind: 'setRepeat'; repeat: number }
  | { kind: 'setRepeatEnabled'; enabled: boolean }
  | { kind: 'setLiveCode'; text: string }
  | { kind: 'saveSet'; name: string }
  | { kind: 'applySet' | 'removeSet'; index: number }
  | { kind: 'moveSet'; from: number; to: number };
export type BlueLivePatch = { document: string; revision: number; edit: BlueLiveEdit };
export type BlueLiveTrigger = { kind: 'selected'; id: string } | { kind: 'enabled' };
export type BlueLiveNote = {
  instrument: number | string;
  onsetSeconds: number;
  durationSeconds: number;
  pfields: (number | string)[];
};
export type BlueLiveBatch = { document: string; revision: number; notes: BlueLiveNote[] };

export type ScratchPadSnapshot = {
  text: string;
  wordWrapEnabled: boolean;
};
export type ScratchPadEdit = Partial<ScratchPadSnapshot>;
export type ScratchPadPatch = {
  document: string;
  revision: number;
  edit: ScratchPadEdit;
};

export type ProjectProperties = {
  title: string;
  author: string;
  notes: string;
  sampleRate: string;
  ksmps: string;
  channels: string;
  useZeroDb: boolean;
  zeroDb: string;
  diskSampleRate: string;
  diskKsmps: string;
  diskChannels: string;
  diskUseZeroDb: boolean;
  diskZeroDb: string;
  audioOut: boolean;
  audioIn: boolean;
  midiIn: boolean;
  midiOut: boolean;
  amps: boolean;
  range: boolean;
  warnings: boolean;
  benchmark: boolean;
  advanced: string;
  completeOverride: boolean;
  filename: string;
  askOnRender: boolean;
  diskAmps: boolean;
  diskRange: boolean;
  diskWarnings: boolean;
  diskBenchmark: boolean;
  diskAdvanced: string;
  diskCompleteOverride: boolean;
  diskEntire: boolean;
  mediaFolder: string;
  copyToMedia: boolean;
  clojureDependencies: ClojureDependency[] | null;
};
export type ProjectPropertiesEdit = Partial<Omit<ProjectProperties, 'clojureDependencies'>> & {
  clojureDependencies?: readonly ClojureDependency[];
};
export type ProjectPropertiesPatch = {
  document: string;
  revision: number;
  edit: ProjectPropertiesEdit;
};
export type ScoreTempoPoint = {
  beat: number;
  bpm: number;
  curve: 'CONSTANT' | 'LINEAR';
};
export type ScoreMeterChange = {
  bar: number;
  numerator: number;
  denominator: number;
};
export type ClipLaunchMode = 'triggerFromStart' | 'legatoFromClip' | 'legatoFromProject';
export type ClipLaunchQuantization = '1 bar' | '1/2' | '1/4' | '1/8' | '1/16' | 'None';
export type ClipMode = 'oneShot' | 'loop';
export type ClipsAddress = { groupId: string; trackId: string };
export type ClipsSlot = ClipsAddress & { sceneId: string };
export type ClipsExpected = { kind: 'keep' } | { kind: 'stop' } | { kind: 'clip'; clipId: string };
export type ClipsContent =
  | { kind: 'stop' }
  | {
      kind: 'clip';
      id: string;
      name: string;
      color: string;
      mode: ClipMode;
      objectType: string;
      durationBeats: number;
    };
export type ClipsSnapshot = {
  document: string;
  revision: number;
  launchMode: ClipLaunchMode;
  launchQuantization: ClipLaunchQuantization;
  tracks: (ClipsAddress & { groupName: string; trackName: string })[];
  scenes: {
    id: string;
    name: string;
    color: string;
    cells: (ClipsAddress & { content: ClipsContent })[];
  }[];
};
type ClipsMetadata = { name: string; color?: string } | { color: string; name?: string };
export type ClipsPlacementRequest = {
  sceneId: string;
  clipId?: string;
  startBeat: number;
  durationBeats?: number;
};
export type ClipsPlacementPatch = {
  document: string;
  revision: number;
  request: ClipsPlacementRequest;
};
export type ClipsPlacementPreview = {
  patch: ClipsPlacementPatch;
  startBeat: number;
  durationBeats: number;
  blockers: string[];
  placements: (ClipsAddress & {
    trackName: string;
    clipId: string;
    clipName: string;
    startBeat: number;
    durationBeats: number;
    partial: boolean;
  })[];
};
export type ClipLibrarySource =
  | { type: 'xml'; xml: string }
  | { type: 'projectDefinition'; definitionId: string; linked: boolean };
export type ClipsEdit =
  | { type: 'pasteClip'; slot: ClipsSlot; expected: ClipsExpected; mode: ClipMode; xml: string }
  | {
      type: 'pasteLibraryClip';
      slot: ClipsSlot;
      expected: ClipsExpected;
      source: ClipLibrarySource;
    }
  | { type: 'copyScoreClip'; slot: ClipsSlot; expected: ClipsExpected; source: string }
  | {
      type: 'copyClip';
      source: ClipsSlot;
      clipId: string;
      destination: ClipsSlot;
      expected: ClipsExpected;
    }
  | { type: 'createScene' }
  | ({ type: 'updateScene'; sceneId: string } & ClipsMetadata)
  | { type: 'duplicateScene' | 'removeScene'; sceneId: string }
  | { type: 'moveScene'; sceneId: string; beforeSceneId?: string }
  | { type: 'setLaunchMode'; value: ClipLaunchMode }
  | { type: 'setLaunchQuantization'; value: ClipLaunchQuantization }
  | { type: 'setStop' | 'clearCell'; slot: ClipsSlot; expected: ClipsExpected }
  | {
      type: 'createClip';
      slot: ClipsSlot;
      expected: ClipsExpected;
      objectType: 'genericScore' | 'pianoRoll' | 'patternObject';
    }
  | ({ type: 'updateClip'; slot: ClipsSlot; clipId: string } & (
      | (ClipsMetadata & { mode?: ClipMode })
      | { mode: ClipMode; name?: string; color?: string }
    ))
  | {
      type: 'duplicateClip';
      slot: ClipsSlot;
      clipId: string;
      destinationSceneId: string;
      expected: ClipsExpected;
    }
  | {
      type: 'moveClip';
      source: ClipsSlot;
      clipId: string;
      destination: ClipsSlot;
      expected: ClipsExpected;
    }
  | { type: 'setClipText'; slot: ClipsSlot; clipId: string; text: string };
export type ClipsPatch = { document: string; revision: number; op: ClipsEdit };

export type ScoreTiming = {
  tempoEnabled: boolean;
  /** Whether the tempo envelope is expanded. */
  tempoVisible: boolean;
  tempoRowVisible: boolean;
  meterVisible: boolean;
  tempoPoints: ScoreTempoPoint[];
  meters: ScoreMeterChange[];
};
export type ScoreTimingEdit =
  | {
      type: 'setRuler';
      primary: ScoreObjectTimeBase | 'SMPTE';
      secondary: ScoreObjectTimeBase | 'SMPTE';
      secondaryEnabled: boolean;
      frameRate: number;
      dropFrame: boolean;
    }
  | { type: 'setSmpteFormat'; frameRate: number; dropFrame: boolean }
  | { type: 'setTempoEnabled'; enabled: boolean }
  | { type: 'setTempoVisible'; visible: boolean }
  | { type: 'setTempoRowVisible'; visible: boolean }
  | { type: 'setMeterVisible'; visible: boolean }
  | { type: 'replaceTempo'; points: readonly ScoreTempoPoint[] }
  | { type: 'replaceMeters'; entries: readonly ScoreMeterChange[] };
export type ScoreTimingPatch = {
  document: string;
  revision: number;
  edit: ScoreTimingEdit;
};

export type ProjectCodeField = 'tables' | 'globalOrchestra' | 'globalScore';
export type ProjectCodePatch = {
  document: string;
  revision: number;
  field: ProjectCodeField;
  text: string;
};

export type ProjectOpcodePatch = { document: string; revision: number; id: string } & (
  | { code: string; comments?: string }
  | { code?: string; comments: string }
);

interface ProjectOpcodeDefinitionFields {
  name?: string;
  /** Classic input types or the modern argument declaration, according to the existing style. */
  inputs?: string;
  outTypes?: string;
  code?: string;
  comments?: string;
}

export type ProjectOpcodeDefinitionEdit =
  /** Insert after an existing target, or append. Style defaults to MODERN. */
  | { kind: 'add'; style?: ProjectOpcodeSnapshot['style']; after?: string }
  /** Insert detached definitions in order, after an existing key or at the end. */
  | { kind: 'insert'; after?: string; definitions: readonly OpcodeDefinition[] }
  /** Commit one or more definition fields atomically. */
  | ({ kind: 'edit'; id: string } & {
      [Field in keyof ProjectOpcodeDefinitionFields]-?: Required<
        Pick<ProjectOpcodeDefinitionFields, Field>
      > &
        ProjectOpcodeDefinitionFields;
    }[keyof ProjectOpcodeDefinitionFields])
  /** Convert an existing definition while retaining its ID and callable signature. */
  | { kind: 'convert'; id: string; style: ProjectOpcodeSnapshot['style'] }
  | { kind: 'duplicate'; id: string }
  /** Move an existing target to its final zero-based slot. */
  | { kind: 'move'; id: string; to: number }
  /** Shift the selected definitions one row in authored order. */
  | { kind: 'moveMany'; ids: readonly string[]; direction: 'up' | 'down' }
  | { kind: 'removeMany'; ids: readonly string[] }
  | { kind: 'remove'; id: string };

export interface ProjectOpcodeDefinitionPatch {
  document: string;
  revision: number;
  edit: ProjectOpcodeDefinitionEdit;
}

export interface TransportPatch {
  document: string;
  revision: number;
  range: { start: number; end: number; looping: boolean };
}

export type MarkerSnapValue =
  | 'BAR'
  | 'HALF'
  | 'BEAT'
  | 'EIGHTH'
  | 'SIXTEENTH'
  | 'THIRTY_SECOND'
  | 'SIXTY_FOURTH'
  | 'QUARTER_TRIPLET'
  | 'EIGHTH_TRIPLET'
  | 'SIXTEENTH_TRIPLET'
  | 'ONE_SECOND'
  | 'HUNDRED_MS'
  | 'TEN_MS'
  | 'ONE_MS'
  | 'FRAME'
  | 'SAMPLE'
  | 'AUTO';

export interface MarkerState {
  document: string;
  revision: number;
  markers: {
    sourceIndex: number;
    name: string;
    /** Null when a retained historical position cannot be resolved. */
    beat: number | null;
  }[];
  snapEnabled: boolean;
  snapValue: MarkerSnapValue;
  markersVisible: boolean;
}

export type MarkerEdit =
  | { type: 'add'; beat: number; name?: string }
  | { type: 'move'; sourceIndex: number; beat: number }
  | { type: 'setTime'; sourceIndex: number; beat: number; timeBase: ScoreObjectTimeBase | 'SMPTE' }
  | { type: 'rename'; sourceIndex: number; name: string }
  | { type: 'remove'; sourceIndex: number }
  | { type: 'setSnapEnabled'; enabled: boolean }
  | { type: 'setSnapValue'; value: MarkerSnapValue }
  | { type: 'setMarkersVisible'; visible: boolean };

export interface MarkerPatch {
  document: string;
  revision: number;
  op: MarkerEdit;
}

export interface AutomationParameter {
  owner: string;
  ownerLabel: string;
  mixerChannel: string | null;
  mixerEntryIndex: number | null;
  semanticGroup: string | null;
  path: string[];
  name: string;
  label: string;
  min: number;
  max: number;
  id: string;
  enabled: boolean;
  points: [number, number][];
  color: number | null;
  resolution: string;
  curve: string;
  fixed: number;
  manual: number | null;
  eligible: boolean;
  menu: boolean;
  track: string | null;
  kind: string;
  policy: string;
}
export interface AutomationSnapshot {
  document: string;
  revision: number;
  layers: { id: string; track: boolean; ids: string[]; selected: number }[];
  parameters: AutomationParameter[];
}
export type AutomationEdit =
  | { type: 'assign'; owner: string; id: string; enable: boolean }
  | { type: 'move'; owner: string; id: string; from: string }
  | { type: 'remove' | 'select'; owner: string; id: string }
  | { type: 'color'; owner: string; id: string; color: number }
  | { type: 'clear' | 'cleanup' }
  | AutomationPointEdit;

export type AutomationPointEdit = { owner: string; id: string } & (
  | {
      type: 'insertPoint' | 'movePoint';
      /** Captured insertion slot or existing point index in the authored order. */
      index: number;
      /** Candidate position in Score beats, clamped to neighbors. */
      time: number;
      value: number;
    }
  | { type: 'deletePoint'; index: number }
  | { type: 'moveRange' | 'shiftRangeValues'; start: number; end: number; delta: number }
  | { type: 'scaleRange'; start: number; end: number; anchor: number; factor: number }
);

export interface AutomationPatch {
  document: string;
  revision: number;
  layer: string;
  op: AutomationEdit;
}

export type AutomationPointPatch = Omit<AutomationPatch, 'op'> & { op: AutomationPointEdit };

export interface AutomationRangeLine {
  owner: string;
  id: string;
}

export interface AutomationRangeRow {
  layer: string;
  lines: readonly AutomationRangeLine[];
}

export type AutomationRangeTransform =
  | { type: 'move'; delta: number }
  | { type: 'scale'; edge: 'left' | 'right'; factor: number };

export interface AutomationRangePatch {
  document: string;
  revision: number;
  /** Bounds in beats on the captured Score surface. */
  start: number;
  end: number;
  rows: readonly AutomationRangeRow[];
  /** Captured placement and clip keys from the selected rows. */
  placements: readonly string[];
  transform: AutomationRangeTransform;
}

export interface AutomationRangePreview {
  start: number;
  end: number;
  lines: (AutomationRangeLine & { layer: string; points: [number, number][] })[];
  placements: { target: string; startBeat: number; durationBeats: number }[];
}

export interface MixerEntry {
  id: string;
  name: string;
  kind: 'effect' | 'send';
  enabled: boolean;
  /** Present for sends. */
  send?: MixerSend;
}

export interface MixerSend {
  /** Opaque strip key when the authored destination resolves uniquely. */
  destination: string | null;
  issue: MixerRoutingIssue | null;
  amount: number;
  amountAutomated: boolean;
  parameterId: string;
}

export type MixerTap = 'pre' | 'post';

export type MixerMeterProfile =
  | 'peak-rms-linear-plus-6'
  | 'peak-rms-mixing-plus-6'
  | 'k20-rms-peak'
  | 'k14-rms-peak'
  | 'k12-rms-peak';
export type MixerPanMode = 'balance' | 'stereoPan' | 'dualPan';
export type MixerPanControl = 'position' | 'width' | 'left' | 'right';
export type MixerPanLaw = 0 | -3 | -4.5 | -6;

export type MixerRoutingIssue =
  | 'missingDestination'
  | 'invalidDestination'
  | 'invalidSendAmount'
  | 'ambiguousDestination'
  | 'sourceDestination'
  | 'feedback'
  | 'aliasOnly'
  | 'masterCannotRoute';

export interface MixerOutputChoice {
  /** Opaque identity of the destination strip. */
  id: string;
  name: string;
  /** Reason the proposal is unavailable, or null for a valid choice. */
  issue: MixerRoutingIssue | null;
}

export interface MixerSendMoveChoice {
  /** Opaque identity of the proposed owner strip. */
  id: string;
  name: string;
  issue: MixerRoutingIssue | null;
}

export interface MixerChannel {
  /** Opaque identity valid in the originating loaded document. */
  id: string;
  kind: 'source' | 'submix' | 'master';
  group: string;
  trackGroupStart: number | null;
  /** Uniquely resolved linked group association for rename, when available. */
  groupAssociation: string | null;
  name: string;
  association: string;
  /** The authored destination name as stored in the project. */
  output: string;
  /** Resolved destination key, when an unambiguous destination exists. */
  outputTarget: string | null;
  outputIssue: MixerRoutingIssue | null;
  /** Destination choices in display order. Master has no output choices. */
  outputChoices: MixerOutputChoice[];
  muted: boolean;
  solo: boolean;
  soloAvailable: boolean;
  soloEffective: boolean;
  outputIncluded: boolean;
  outputExcludedBySolo: boolean;
  hasIncludedSend: boolean;
  hasAudibleRoute: boolean;
  reachesAudibleOutput: boolean;
  level: number;
  levelAutomated: boolean;
  panMode: MixerPanMode;
  pan: number;
  panWidth: number;
  dualPanLeft: number;
  dualPanRight: number;
  /** Automation ownership in position, width, left, right order. */
  panAutomated: [boolean, boolean, boolean, boolean];
  pre: MixerEntry[];
  post: MixerEntry[];
}

export interface MixerSnapshot {
  enabled: boolean;
  metersEnabled: boolean;
  meterProfile: MixerMeterProfile;
  /** Authored realtime output lanes, or null when the channel count cannot be used. */
  outputChannels: number | null;
  extraRenderTime: number;
  panningEnabled: boolean;
  panLawDb: MixerPanLaw;
  panOffCenterBoost: boolean;
  channels: MixerChannel[];
}

export interface EffectDefinition {
  name: string;
  inputs: number;
  outputs: number;
  modern: boolean;
  code: string;
  comments: string;
}

export interface EffectSnapshot extends EffectDefinition {
  interface: BsbInterface;
  udoCode: string;
}

export interface EffectTransfer {
  readonly version: 1;
  readonly document: string;
  readonly effectXml: string;
  readonly channelTargets: readonly { readonly name: string; readonly target: string }[];
}

export interface SendTransfer {
  readonly version: 1;
  readonly document: string;
  readonly destination: string;
  readonly sendXml: string;
}

export type MixerEntryTransfer =
  | { readonly type: 'effect'; readonly effect: EffectTransfer }
  | { readonly type: 'send'; readonly send: SendTransfer };

export type EffectEdit =
  | ({ type: 'definition' } & EffectDefinition)
  | { type: 'widget'; edit: Exclude<BsbEdit, { type: 'presets' | 'recall' }> }
  | { type: 'opcode'; edit: ProjectOpcodeDefinitionEdit };

export type MixerEdit =
  | { type: 'editEffect'; target: string; edits: readonly EffectEdit[] }
  | { type: 'addEffect'; channel: string; tap: MixerTap; edits: readonly EffectEdit[] }
  | { type: 'duplicateEffect'; target: string }
  | {
      type: 'pasteEffect';
      channel: string;
      tap: MixerTap;
      after?: string | null;
      effect: EffectTransfer;
    }
  | {
      type: 'pasteEffectBefore';
      channel: string;
      tap: MixerTap;
      before: string;
      effect: EffectTransfer;
    }
  | {
      type: 'pasteChainEntries';
      channel: string;
      tap: MixerTap;
      after?: string | null;
      entries: readonly MixerEntryTransfer[];
    }
  | { type: 'setEnabled'; enabled: boolean }
  | { type: 'setMetersEnabled'; enabled: boolean }
  | { type: 'setMeterProfile'; profile: MixerMeterProfile }
  | { type: 'setExtraRenderTime'; beats: number }
  | { type: 'renameGroup'; association: string; name: string }
  | { type: 'setChannelGates'; target: string; muted?: boolean; solo?: boolean }
  | { type: 'setChannelLevel'; target: string; level: number }
  | { type: 'addSend'; channel: string; tap: MixerTap; destination: string }
  | { type: 'moveSend'; target: string; channel: string; tap: MixerTap }
  | { type: 'setSendDestination'; target: string; destination: string }
  | { type: 'setSendAmount'; target: string; amount: number }
  | { type: 'duplicateSend'; target: string }
  | { type: 'pasteSend'; channel: string; tap: MixerTap; after?: string | null; send: SendTransfer }
  | { type: 'addSubchannel' }
  | { type: 'renameSubchannel'; target: string; name: string }
  | { type: 'removeSubchannel'; target: string }
  /** Set a strip's output using both strips' opaque keys. */
  | { type: 'setOutput'; target: string; destination: string }
  | { type: 'setPanningEnabled'; enabled: boolean }
  | { type: 'setPanLaw'; db: MixerPanLaw }
  | { type: 'setPanBoost'; enabled: boolean }
  | { type: 'setPanMode'; target: string; mode: MixerPanMode }
  | { type: 'setPanValue'; target: string; control: MixerPanControl; value: number }
  | {
      type: 'setEntryEnabled';
      target: string;
      enabled: boolean;
    } /** Destination slot in the specified tap before removing the source entry. */
  | { type: 'moveEntry'; target: string; tap: MixerTap; index: number }
  | { type: 'moveEntryTo'; target: string; channel: string; tap: MixerTap; index: number }
  | { type: 'removeEntry'; target: string };

export interface MixerPatch {
  document: string;
  revision: number;
  op: MixerEdit;
}

export type PlacementEdit =
  | { type: 'move'; start: number }
  | { type: 'resizeLeft'; start: number }
  | { type: 'resizeRight'; end: number };

export interface PlacementPatch {
  document: string;
  revision: number;
  target: string;
  op: PlacementEdit;
}

export interface EditableScoreLayer {
  id: string;
  name: string;
  /** Timeline indices in group, layer, then zero or more object/layer pairs. */
  path: number[];
}

export type ScoreGroupType = 'polyObject' | 'track' | 'patterns';

export type StructureEdit =
  | { type: 'create'; layer: string; start: number }
  | { type: 'createPianoRoll'; layer: string; start: number }
  | { type: 'createPatternObject'; layer: string; start: number }
  | { type: 'createPolyObject'; layer: string; start: number }
  | { type: 'createComment'; layer: string; start: number }
  | { type: 'createAudioFile'; layer: string; start: number }
  | { type: 'createExternal'; layer: string; start: number }
  | { type: 'createLineObject'; layer: string; start: number }
  | { type: 'createZakLineObject'; layer: string; start: number }
  | { type: 'createJMask'; layer: string; start: number }
  | { type: 'createTrackerObject'; layer: string; start: number }
  | { type: 'createMachine'; layer: string; start: number }
  | { type: 'createPythonObject'; layer: string; start: number }
  | { type: 'createJavaScriptObject'; layer: string; start: number }
  | { type: 'duplicate'; target: string }
  | { type: 'delete'; target: string }
  | { type: 'addGroup'; groupType: ScoreGroupType; index: number }
  | { type: 'moveGroup'; group: string; index: number }
  | { type: 'renameGroup'; group: string; name: string }
  | { type: 'removeGroup'; group: string }
  /** The owner is either a root group key or a nested PolyObject placement key. */
  | { type: 'addLayer'; group: string; index: number }
  | { type: 'moveLayer'; layer: string; index: number }
  | { type: 'removeLayer'; layer: string }
  | { type: 'removeLayers'; layers: string[]; removeEmptyGroups: boolean };

export interface StructurePatch {
  document: string;
  revision: number;
  op: StructureEdit;
}

export interface ScoreLayerTarget {
  id: string;
  name: string;
  /** Timeline indices in group, layer, then zero or more object/layer pairs. */
  path: number[];
  /** Effective height in logical pixels. */
  height: number;
  /** Null for fixed-height pattern rows. */
  defaultHeight: number | null;
  /** Opaque signed 32-bit ARGB. */
  backgroundColor: number;
  muted: boolean;
  solo: boolean;
  muteSoloAuthority: 'event' | 'audio' | 'unlinkedAudio';
}

export type LayerEdit =
  | { type: 'rename'; name: string }
  | { type: 'setMuted'; muted: boolean }
  | { type: 'setSolo'; solo: boolean }
  | { type: 'setHeight'; height: number }
  | { type: 'resetHeight' }
  | { type: 'setHeights'; updates: { target: string; height: number }[] }
  | { type: 'resetHeights'; layers: string[] }
  | { type: 'setDefaultHeight'; index: number }
  | { type: 'setPatternCells'; updates: { layer: string; index: number; active: boolean }[] }
  | { type: 'setPatternBeatsLength'; length: number }
  | { type: 'applyColorToAllClips' }
  | { type: 'setColor'; color: number };

export interface LayerPatch {
  document: string;
  revision: number;
  /** Pattern edits use the Pattern group key. Height batches use a member layer key.
   * SetDefaultHeight uses a group or PolyObject placement key. */
  target: string;
  op: LayerEdit;
}

export type ClipboardTimeBase = 'BEATS' | 'SECONDS' | 'FRAME' | 'TIME' | 'BBT' | 'BBST' | 'BBF';

export interface ScoreClipboard {
  linkedDocument?: string;
  entries: {
    layerOffset: number;
    startOffset: number;
    durationBeats: number;
    startTimeBase: ClipboardTimeBase;
    durationTimeBase: ClipboardTimeBase;
    xml: string;
  }[];
}

export interface SelectionMove {
  target: string;
  layer: string;
}

export type SelectionTransform =
  | { kind: 'alignLeft' | 'alignCenter' | 'alignRight' | 'followTheLeader' | 'reverse' }
  | { kind: 'shift'; beats: number };
export type SelectionEdit =
  | { type: 'setSubjectiveDurationToObjective'; targets: string[] }
  | { type: 'convertToMachine'; target: string }
  | { type: 'pasteBsbAsMachine'; layer: string; start: number; clipboard: InstrumentClipboard }
  | { type: 'replaceTrackAudio'; targets: string[]; xml: string }
  | { type: 'replaceWithBuffer'; targets: string[]; clipboard: ScoreClipboard }
  | { type: 'pasteAsPolyObject'; layer: string; start: number; clipboard: ScoreClipboard }
  | { type: 'transform'; targets: string[]; transform: SelectionTransform }
  | { type: 'convertToPolyObject'; targets: string[]; layer: string }
  | { type: 'move'; moves: SelectionMove[]; delta: number }
  | { type: 'remove'; targets: string[] }
  | { type: 'paste'; clipboard: ScoreClipboard; layer: string; start: number }
  | { type: 'addShared'; xml: string }
  | { type: 'replaceShared'; id: string; xml: string }
  | { type: 'removeShared'; id: string }
  | { type: 'insertShared'; id: string; layer: string; start: number; linked: boolean }
  | { type: 'insertSoundObject'; xml: string; layer: string; start: number };

export interface SelectionPatch {
  document: string;
  revision: number;
  op: SelectionEdit;
}

export type SelectionChange =
  | { type: 'moved' | 'removed' | 'added'; targets: string[] }
  | { type: 'sharedDefinition'; id: string };

export interface ProjectSoundObject {
  id: string;
  name: string;
  kind: string;
  linkedInstanceCount: number;
  durationBeats: number | null;
}

export type ScoreObjectTimeBase = 'BEATS' | 'BBT' | 'BBST' | 'BBF' | 'TIME' | 'SECONDS' | 'FRAME';

export type ScoreObjectTimeBehavior = 'SCALE' | 'REPEAT_CLASSIC' | 'NONE' | 'REPEAT';

export interface ScoreObjectTime {
  /** Local position or span in beats, even when authored in another unit. */
  beats: number;
  timeBase: ScoreObjectTimeBase;
}

export type NoteProcessorTarget =
  | { kind: 'score' }
  | { kind: 'group' | 'layer' | 'placement'; target: string };

export type NoteProcessorTuning =
  | { kind: 'embedded'; scale: MidiInputScale }
  | { kind: 'external'; filename: string; baseFrequency?: number | null };

export type NoteProcessor =
  | {
      kind: 'randomAdd' | 'randomMultiply';
      field: number;
      min: number;
      max: number;
      seed: string;
      seedUsed: boolean;
    }
  | { kind: 'lineAdd' | 'lineMultiply'; field: number; line: string }
  | { kind: 'timeWarp'; line: string }
  | {
      kind: 'add' | 'multiply' | 'inversion' | 'pitchAdd' | 'pitchInversion';
      field: number;
      value: number;
    }
  | { kind: 'equals'; field: number; value: string }
  | { kind: 'switch'; first: number; second: number }
  | { kind: 'tuning'; field: number; tuning: NoteProcessorTuning }
  | { kind: 'retrograde' }
  | { kind: 'rotate'; index: number }
  | { kind: 'subList'; start: number; end: number }
  | { kind: 'python'; code: string };

export interface NoteProcessorPreset {
  name: string;
  processors: NoteProcessor[];
}

export type NoteProcessorEdit =
  | { type: 'savePreset'; name: string; processors: NoteProcessor[] }
  | {
      type: 'replace';
      processors: NoteProcessor[];
      savePreset?: string | null;
    };

export interface NoteProcessorPatch {
  document: string;
  revision: number;
  target: NoteProcessorTarget;
  op: NoteProcessorEdit;
}

export interface ScoreObjectProperties {
  /** Opaque placement identifier. */
  id: string;
  name: string;
  kind:
    | 'genericScore'
    | 'polyObject'
    | 'patternObject'
    | 'pianoRoll'
    | 'comment'
    | 'audioFile'
    | 'external'
    | 'lineObject'
    | 'zakLineObject'
    | 'jMask'
    | 'trackerObject'
    | 'machine'
    | 'pythonObject'
    | 'javaScriptObject'
    | 'clojureObject';
  /** Opaque signed 32-bit ARGB. */
  backgroundColor: number;
  start: ScoreObjectTime;
  duration: ScoreObjectTime;
  /** Imported timing can retain this sentinel. It cannot be selected by edits. */
  timeBehavior: ScoreObjectTimeBehavior | 'NOT_SUPPORTED';
  repeatPoint: ScoreObjectTime | null;
}

export type ScoreObjectPropertyEdit =
  | { type: 'rename'; name: string }
  | { type: 'setColor'; color: number }
  | { type: 'setTimeBehavior'; behavior: ScoreObjectTimeBehavior }
  | { type: 'enableRepeatPoint' }
  | { type: 'disableRepeatPoint' }
  | {
      type: 'setStart' | 'setDuration' | 'setRepeatPoint';
      beats: number;
      /** SMPTE is saved as TIME. */
      timeBase: ScoreObjectTimeBase | 'SMPTE';
    };

export interface ScoreObjectPropertiesPatch {
  document: string;
  revision: number;
  target: string;
  op: ScoreObjectPropertyEdit;
}

export interface AudioRepairPatch {
  document: string;
  revision: number;
  replacements: {
    originalPath: string;
    replacementPath: string;
    channels: 1 | 2;
    durationSeconds: number;
  }[];
}

export interface AudioClipPatch {
  document: string;
  revision: number;
  target: string;
  op:
    | {
        type: 'create';
        name: string;
        path: string;
        channels: 1 | 2;
        durationSeconds: number;
        startBeat: number;
      }
    | { type: 'relink'; path: string; channels: 1 | 2; durationSeconds: number }
    | { type: 'move' | 'trimLeft'; startBeat: number }
    | { type: 'moveToTrack'; layer: string; startBeat: number }
    | { type: 'setSourceRange'; startSeconds: number; endSeconds?: number | null }
    | { type: 'setDuration'; seconds: number }
    | { type: 'setBpm'; bpm: number }
    | { type: 'trimRight'; endBeat: number }
    | { type: 'fadeIn' | 'fadeOut'; seconds: number }
    | { type: 'fitToBeats'; beats: number }
    | { type: 'setSpeedMode'; mode: 'original' | 'sync' | 'repitch' }
    /** Place a copied `audioClip` element on a Track layer. */
    | { type: 'paste'; xml: string; startBeat: number };
}

export interface ScoreLinePoint {
  x: number;
  y: number;
}

export interface ScoreLine {
  min: number;
  max: number;
  /** Authored decimal step text, including significant trailing zeros. */
  resolution: string;
  color: number;
  rightBound: boolean;
  endPointsLinked: boolean;
  points: ScoreLinePoint[];
}

export interface NamedScoreLine {
  name: string;
  line: ScoreLine;
}

export interface ZakScoreLine {
  channel: number;
  line: ScoreLine;
}

export type JMaskGenerationMode = 'legacy' | 'current';

export interface JMaskTablePoint {
  time: number;
  value: number;
}

export interface JMaskTable {
  min: number;
  max: number;
  /** Steps, shaped, or cosine interpolation, respectively. */
  interpolationType: 0 | 1 | 2;
  interpolation: number;
  /** Ordered by time. Same-time points retain their authored order. */
  points: JMaskTablePoint[];
}

export interface JMaskMask {
  high: number;
  low: number;
  mapValue: number;
  highTableEnabled: boolean;
  lowTableEnabled: boolean;
  highTable: JMaskTable;
  lowTable: JMaskTable;
  enabled: boolean;
}

export interface JMaskQuantizer {
  gridSize: number;
  strength: number;
  offset: number;
  gridSizeTableEnabled: boolean;
  strengthTableEnabled: boolean;
  offsetTableEnabled: boolean;
  gridSizeTable: JMaskTable;
  strengthTable: JMaskTable;
  offsetTable: JMaskTable;
  enabled: boolean;
}

export interface JMaskAccumulator {
  highTable: JMaskTable;
  lowTable: JMaskTable;
  highTableEnabled: boolean;
  lowTableEnabled: boolean;
  /** Accumulate, limit, mirror, or wrap, respectively. */
  mode: 0 | 1 | 2 | 3;
  low: number;
  high: number;
  initialValue: number;
  enabled: boolean;
}

export type JMaskDistribution =
  | { kind: 'uniform' }
  | { kind: 'linear'; direction: 0 | 1 }
  | { kind: 'triangle' }
  | {
      kind: 'exponential';
      direction: 0 | 1 | 2;
      lambda: number;
      lambdaTableEnabled: boolean;
      lambdaTable: JMaskTable;
    }
  | {
      kind: 'gaussian';
      sigma: number;
      mu: number;
      sigmaTableEnabled: boolean;
      muTableEnabled: boolean;
      sigmaTable: JMaskTable;
      muTable: JMaskTable;
    }
  | {
      kind: 'cauchy';
      alpha: number;
      mu: number;
      alphaTableEnabled: boolean;
      muTableEnabled: boolean;
      alphaTable: JMaskTable;
      muTable: JMaskTable;
    }
  | {
      kind: 'beta';
      a: number;
      b: number;
      aTableEnabled: boolean;
      bTableEnabled: boolean;
      aTable: JMaskTable;
      bTable: JMaskTable;
    }
  | {
      kind: 'weibull';
      s: number;
      t: number;
      sTableEnabled: boolean;
      tTableEnabled: boolean;
      sTable: JMaskTable;
      tTable: JMaskTable;
    };

export interface JMaskProbability {
  selectedIndex: 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7;
  /** All eight settings in the order declared by JMaskDistribution. */
  generators: JMaskDistribution[];
}

export type JMaskGenerator =
  | { kind: 'constant'; value: number }
  | { kind: 'random'; min: number; max: number }
  | {
      kind: 'oscillator';
      oscillatorType: 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7;
      phaseInit: number;
      frequency: number;
      freqTableEnabled: boolean;
      freqTable: JMaskTable;
      exponent: number;
    }
  | { kind: 'segment'; table: JMaskTable }
  | {
      kind: 'itemList';
      listType: 0 | 1 | 2 | 3;
      index: number;
      direction: 0 | 1;
      listItems: number[];
    }
  | { kind: 'probability'; settings: JMaskProbability };

export interface JMaskParameter {
  name: string;
  visible: boolean;
  generator: JMaskGenerator;
  /** Available for oscillators and probability generators. */
  mask?: JMaskMask;
  /** Available for random, oscillator, segment, and probability generators. */
  quantizer?: JMaskQuantizer;
  accumulator?: JMaskAccumulator;
}

export interface JMaskContent {
  seedUsed: boolean;
  /** Signed 64-bit decimal text. */
  seed: string;
  generationMode: JMaskGenerationMode;
  parameters: JMaskParameter[];
}

export type TrackerColumnKind = 'pitch' | 'bluePitch' | 'midi' | 'text' | 'numeric';

export interface TrackerColumn {
  name: string;
  kind: TrackerColumnKind;
  rangeMin: number;
  rangeMax: number;
  restrictedToInteger: boolean;
  usingRange: boolean;
  outputFrequency: boolean;
  scale: MidiInputScale;
}

export interface TrackerRow {
  tied: boolean;
  off: boolean;
  cells: string[];
}

export interface TrackerTrack {
  name: string;
  instrumentId: string;
  noteTemplate: string;
  columns: TrackerColumn[];
  notes: TrackerRow[];
}

export interface TrackerContent {
  stepsPerBeat: number;
  steps: number;
  tracks: TrackerTrack[];
}

export type ScoreScriptLanguage = 'python' | 'javaScript' | 'clojure';

/** Authored content; paths and external code are resolved only by an explicit host. */
export type SoundObjectContent =
  | { kind: 'comment'; text: string }
  | { kind: 'audioFile'; filePath: string; csoundPostCode: string }
  | { kind: 'external'; commandLine: string; scoreText: string; syntaxType: string }
  | { kind: 'lineObject'; lines: NamedScoreLine[] }
  | { kind: 'zakLineObject'; zakSpace: number; lines: ZakScoreLine[] }
  | { kind: 'jMask'; settings: JMaskContent }
  | { kind: 'trackerObject'; grid: TrackerContent }
  | { kind: 'script'; language: ScoreScriptLanguage; text: string; onLoadProcessable: boolean };

export type MachineOutput = 'AUDIO' | 'SCORE' | 'BOTH';
export type MachineScoreMode = 'CSOUND_SCORE' | 'SCRIPT';
export type MachineLanguage = 'PYTHON' | 'JAVASCRIPT' | 'CLOJURE' | 'EXTERNAL';

export type MachineTextField =
  | 'code'
  | 'noteText'
  | 'commandLine'
  | 'instrumentText'
  | 'alwaysOn'
  | 'globalOrc'
  | 'globalSco'
  | 'comment';

export interface MachineTextChange {
  field: MachineTextField;
  value: string;
}

export interface MachineParameter {
  id: string;
  name: string;
  enabled: boolean;
  value: number;
  min: number;
  max: number;
  curve: 'LINEAR' | 'STEP' | 'EXPONENTIAL';
  resolution: string;
  points: ScoreLinePoint[];
  valueEditable: boolean;
}

export interface MachineSound {
  output: MachineOutput;
  scoreMode: MachineScoreMode;
  language: MachineLanguage;
  editEnabled: boolean;
  interfaceEditEnabled: boolean;
  code: string;
  noteText: string;
  commandLine: string;
  instrumentText: string;
  alwaysOn: string;
  globalOrc: string;
  globalSco: string;
  comment: string;
  interface: BsbInterface;
  parameters: MachineParameter[];
  opcodes: ProjectOpcodeSnapshot[];
}

export type MachineEdit =
  | { type: 'setInterfaceEditEnabled'; enabled: boolean }
  | { type: 'bsb'; edit: BsbEdit; phase?: number | null }
  | {
      type: 'setConfiguration';
      output: MachineOutput;
      scoreMode: MachineScoreMode;
      language: MachineLanguage;
      editEnabled: boolean;
    }
  | ({ type: 'setText' } & MachineTextChange)
  | { type: 'setTexts'; changes: MachineTextChange[] }
  | { type: 'setParameterValue'; parameter: string; value: number }
  | {
      type: 'setAutomation';
      parameter: string;
      enabled: boolean;
      curve: MachineParameter['curve'];
      resolution: string;
      points: ScoreLinePoint[];
    }
  | { type: 'opcode'; edit: ProjectOpcodeDefinitionEdit };

export type SoundObjectEdit =
  | { type: 'machine'; edit: MachineEdit }
  | { type: 'setContent'; content: SoundObjectContent }
  | { type: 'replaceAudioFileSource'; filePath: string; name: string };

export interface SoundObjectPatch {
  document: string;
  revision: number;
  target: string;
  op: SoundObjectEdit;
}

export interface PatternGridTarget {
  /** Opaque placement identifier. */
  id: string;
  name: string;
}

export interface PatternGridProjection {
  id: string;
  beats: number;
  subdivisions: number;
  rows: PatternRowProjection[];
}

export interface PatternRowProjection {
  name: string;
  score: string;
  muted: boolean;
  solo: boolean;
  /** ASCII zeroes and ones in authored step order. */
  steps: string;
}

export interface PatternCell {
  /** Zero-based index in the pattern's rows. */
  row: number;
  /** Zero-based index in the row's steps. */
  step: number;
}

export type PatternGridEdit =
  | { type: 'setSteps'; cells: readonly PatternCell[]; enabled: boolean }
  | { type: 'setRowMute'; row: number; muted: boolean }
  | { type: 'setRowName'; row: number; name: string }
  | { type: 'setRowScore'; row: number; score: string }
  | { type: 'addRow' }
  | { type: 'removeRow'; row: number }
  | { type: 'moveRow'; row: number; to: number }
  | { type: 'setBeats'; beats: number }
  | { type: 'setSubdivisions'; subdivisions: number };

interface GridPatchBase {
  document: string;
  revision: number;
  target: string;
  op: PatternGridEdit;
}

export interface PatternGridPatch extends GridPatchBase {
  slot?: never;
  row?: never;
}

/** The row key and direct source key come from the same keyed Pattern layer. */
export interface PatternSourceGridPatch extends GridPatchBase {
  slot?: never;
  row: string;
}

export interface BlueLivePatternGridPatch extends GridPatchBase {
  row?: never;
  slot: BlueLiveSlot;
}

export interface PianoRollTarget {
  id: string;
  name: string;
}

export interface PianoNoteProjection {
  start: number;
  duration: number;
  octave: number;
  scaleDegree: number;
}

export interface PianoRollProperties {
  instrumentId: string;
  template: string;
  baseFrequency: number;
  /** 0 for Frequency, 1 for PCH, and 2 for MIDI. */
  pchGenerationMethod: 0 | 1 | 2;
  /** Transposition in scale degrees, stored as a signed 32-bit integer. */
  transposition: number;
}

export type PianoFieldType = 'CONTINUOUS' | 'DISCRETE';

export interface PianoFieldDefinition {
  fieldName: string;
  fieldType: PianoFieldType;
  minValue: number;
  maxValue: number;
  defaultValue: number;
}

export interface PianoNoteDetails {
  /** Use the roll's template when this is null. */
  noteTemplate: string | null;
  /** Values in the roll's field-definition order. */
  fieldValues: number[];
}

export type PianoRollTimeDisplay =
  | 'BEATS'
  | 'BBT'
  | 'BBST'
  | 'BBF'
  | 'TIME'
  | 'SMPTE'
  | 'SECONDS'
  | 'FRAME';

/** Authored ruler settings. The local values are retained when the roll uses the project ruler. */
export interface PianoRollRulerSettings {
  useGlobalRuler: boolean;
  primaryTimeDisplay: PianoRollTimeDisplay;
  secondaryRulerEnabled: boolean;
  secondaryTimeDisplay: PianoRollTimeDisplay;
}

export interface PianoRollProjection extends PianoRollProperties, PianoRollRulerSettings {
  id: string;
  notes: PianoNoteProjection[];
  /** Details at the same authored indices as notes. */
  noteDetails: PianoNoteDetails[];
  /** Definitions in authored order. */
  fieldDefinitions: PianoFieldDefinition[];
  degrees: number;
  midi: boolean;
  durationBeats: number;
  pixelSecond: number;
  noteHeight: number;
  snapEnabled: boolean;
  snapValue: MarkerSnapValue;
  snapBeats: number | null;
  /** Formats after project inheritance. A null second row is disabled. */
  effectivePrimaryTimeDisplay: PianoRollTimeDisplay;
  effectiveSecondaryTimeDisplay: PianoRollTimeDisplay | null;
  scaleName: string;
}

export interface PianoNoteMove {
  /** Zero-based index in the roll's authored note order at the patch revision. */
  index: number;
  /** Start in local Csound beats. */
  start: number;
  octave: number;
  scaleDegree: number;
}

export interface PianoNoteResize {
  /** Zero-based index in the roll's authored note order at the patch revision. */
  index: number;
  /** Start in local Csound beats. */
  start: number;
  /** Duration in local Csound beats. */
  duration: number;
}

export interface PianoNotePaste extends PianoNoteProjection {
  /** Values in the destination roll's field-definition order. Omitted trailing values use defaults. */
  fieldValues: readonly number[];
  /** A per-note template override. Use null to inherit the roll's template. */
  noteTemplate: string | null;
}

export interface PianoFieldValue {
  /** Zero-based note index at the patch revision. */
  index: number;
  value: number;
}

export type PianoRollEdit =
  | ({ type: 'setProperties' } & PianoRollProperties)
  | { type: 'setSnap'; enabled: boolean; value: MarkerSnapValue }
  | ({ type: 'setRuler' } & PianoRollRulerSettings)
  | { type: 'zoom'; direction: 'horizontalIn' | 'horizontalOut' | 'verticalIn' | 'verticalOut' }
  | { type: 'importScale'; text: string }
  | { type: 'resetScale' }
  | { type: 'addField'; definition: PianoFieldDefinition }
  | { type: 'updateField'; index: number; definition: PianoFieldDefinition }
  | { type: 'removeField'; index: number }
  | { type: 'moveField'; index: number; to: number }
  | { type: 'setNoteTemplate'; index: number; template: string }
  | { type: 'setFieldValues'; field: number; values: readonly PianoFieldValue[] }
  | ({ type: 'moveNote' } & PianoNoteMove)
  | ({ type: 'resizeNote' } & PianoNoteResize)
  | { type: 'moveNotes'; notes: readonly PianoNoteMove[] }
  | { type: 'resizeNotes'; notes: readonly PianoNoteResize[] }
  | { type: 'removeNotes'; indices: readonly number[] }
  | { type: 'pasteNotes'; notes: readonly PianoNotePaste[] }
  | {
      type: 'addNote';
      /** Nonnegative start in local Csound beats. */
      start: number;
      /** Positive duration in local Csound beats. */
      duration: number;
      octave: number;
      scaleDegree: number;
    }
  | {
      type: 'removeNote';
      /** Zero-based index in the roll's authored note order at the patch revision. */
      index: number;
    };

interface RollPatchBase {
  document: string;
  revision: number;
  target: string;
  op: PianoRollEdit;
}

export interface PianoRollPatch extends RollPatchBase {
  row?: never;
  slot?: never;
}

/** Both keys must address the same direct Pattern layer source. */
export interface PatternSourcePianoRollPatch extends RollPatchBase {
  row: string;
  slot?: never;
}

/** The target is the clip ID occupying this exact scene, group and Track. */
export interface ClipsPianoRollPatch extends RollPatchBase {
  slot: ClipsSlot;
  row?: never;
}

/** The target is the Live object ID occupying this exact column and row. */
export interface BlueLivePianoRollPatch extends RollPatchBase {
  slot: BlueLiveSlot;
  row?: never;
}

export interface LoadReport {
  ok: boolean;
  diagnostics: {
    source: { kind: string; label: string };
    code: string;
    severity: 'warning' | 'error';
    path: string;
    member?: string;
    value?: string;
    message: string;
    recovery: string;
    line?: number;
    column?: number;
  }[];
}

export interface ProjectView {
  title: string;
  scoreText: string;
  instrumentText: string | null;
  arrangementId: string | null;
  parameterIds: [string, string, string, string, string];
}

export interface InstrumentTarget {
  id: string;
  arrangementId: string;
  name: string;
  kind: string;
  enabled: boolean;
  /** Editable Generic, BlueSynthBuilder, Python or JavaScript source, BlueX7 post code, otherwise null. */
  text: string | null;
  comment: string | null;
  globalOrc: string | null;
  globalSco: string | null;
  /** Present for a BlueSynthBuilder, including an empty string. */
  alwaysOn?: string;
  /** Rendered instrument opcodes for inspection. */
  udoCode: string | null;
}

/** Detached, standalone GenericInstrument XML including its authored opcodes. */
export interface InstrumentClipboard {
  instrumentXml: string;
}

export type BsbEdit =
  | BsbDesignEdit
  | { type: 'setValue'; widget: string; value: number }
  | { type: 'setChecked'; widget: string; checked: boolean }
  | { type: 'selectItem'; widget: string; item: string }
  | { type: 'setText'; widget: string; value: string }
  | { type: 'setChannel'; widget: string; channel: string }
  | { type: 'setSlider'; widget: string; index: number; value: number }
  | { type: 'setX' | 'setY'; widget: string; value: number }
  | { type: 'setXy'; widget: string; x: number; y: number }
  | { type: 'setLine'; widget: string; index: number; points: [number, number][] }
  | { type: 'recall'; preset: string }
  | { type: 'dropdownItem'; widget: string; edit: BsbDropdownItemEdit }
  | { type: 'lineDefinition'; widget: string; edit: BsbLineEdit };

/** Dropdown choices are addressed by their stable identity. */
export type BsbDropdownItemEdit =
  | { type: 'add'; item: string }
  | { type: 'setName'; item: string; name: string }
  | { type: 'setValue'; item: string; value: string }
  | { type: 'move'; item: string; to: number }
  | { type: 'remove'; item: string };

/** Lines are addressed by index. `expected` is the current name of that line. */
export type BsbLineEdit =
  | { type: 'add' }
  | ({ index: number; expected: string } & (
      | { type: 'setName'; name: string }
      | { type: 'setRange'; minimum: number; maximum: number }
      | { type: 'setColor'; color: number }
      | { type: 'setLinked'; linked: boolean }
      | { type: 'move'; to: number }
      | { type: 'remove' }
    ));

export type BlueX7Edit =
  | { type: 'setControl'; key: string; value: number }
  | {
      type: 'setEnvelopePoint';
      /** Zero-based operator index. Omit or pass null for the pitch envelope. */
      operator?: number | null;
      /** Zero-based index of the envelope point. */
      stage: number;
      rate: number;
      level: number;
    }
  | { type: 'resetControl'; key: string }
  | { type: 'resetVoice' }
  | {
      type: 'importSysex';
      bytes: readonly number[];
      /** Zero-based bank slot. Omit or pass null for a single-voice dump. */
      slot?: number | null;
    };

export type ArrangementEdit =
  | { type: 'add' }
  | { type: 'addBsb' }
  | { type: 'addBlueX7' }
  | { type: 'addPython' }
  | { type: 'addJavaScript' }
  | { type: 'convertGenericToBsb'; target: string }
  | { type: 'replaceWithGeneric'; target: string }
  | { type: 'importInstrument'; insertAfter: string; xml: string }
  | { type: 'setEnabled'; target: string; enabled: boolean }
  | { type: 'renumber'; target: string; id: string }
  | { type: 'rename'; target: string; name: string }
  | { type: 'remove'; target: string }
  | { type: 'paste'; insertAfter?: string | null; clipboard: InstrumentClipboard }
  | { type: 'bsb'; target: string; edit: BsbEdit }
  | { type: 'blueX7'; target: string; edit: BlueX7Edit }
  | { type: 'opcode'; target: string; edit: ProjectOpcodeDefinitionEdit };

export interface ArrangementPatch {
  document: string;
  revision: number;
  op: ArrangementEdit;
}

export interface ArrangementChange {
  /** The affected assignment's stable target. Removal invalidates this target. */
  target: string;
  action:
    | 'add'
    | 'paste'
    | 'enable'
    | 'disable'
    | 'renumber'
    | 'rename'
    | 'remove'
    | 'convert'
    | 'replace'
    | 'import'
    | 'bsb'
    | 'blueX7'
    | 'opcode';
}

export interface ScoreTarget {
  id: string;
  name: string;
  text: string;
}

export interface TimelineGroup {
  name: string;
  kind: 'poly' | 'tracks' | 'patterns';
  layers: TimelineLayer[];
}

export interface TimelineLayer {
  name: string;
  muted: boolean;
  solo: boolean;
  audioClipCount: number;
  objects: TimelineObject[];
}

export interface TimelineObject {
  name: string;
  kind: string;
  startBeat: number;
  durationBeats: number;
  color: number;
  target: string | null;
  layers: TimelineLayer[];
}

export interface KeyedTimelineGroup extends Omit<TimelineGroup, 'layers'> {
  key: string;
  /** Only present for Pattern Layer Groups. */
  patternBeatsLength?: number;
  layers: KeyedTimelineLayer[];
}

export interface KeyedTimelineLayer extends Omit<TimelineLayer, 'objects'> {
  key: string;
  acceptsNewPhrase: boolean;
  muteSoloAuthority: 'event' | 'audio' | 'unlinkedAudio';
  height: number;
  defaultHeight: number | null;
  backgroundColor: number;
  /** Ordered indices and exclusive end beat. Both omitted on empty and non-Pattern rows. */
  activeSteps?: number[];
  patternEndBeat?: number;
  objects: KeyedTimelineObject[];
  clips: KeyedTimelineClip[];
}

export interface KeyedTimelineObject extends Omit<TimelineObject, 'layers'> {
  key: string;
  layers: KeyedTimelineLayer[];
}

export interface KeyedTimelineClip {
  key: string;
  name: string;
  /** Index among both clips and placements in the authored Track. */
  slot: number;
  /** Both bounds are null when the authored timing cannot be resolved. */
  startBeat: number | null;
  durationBeats: number | null;
  color: number;
}

export interface ProjectPatch {
  document: string;
  revision: number;
  target: string | null;
  edit: ProjectEdit;
}

export interface ProjectEdit {
  title?: string | null;
  scoreText?: string | null;
  instrument?: {
    target: string;
    text: string;
    comment?: string | null;
    globalOrc?: string | null;
    globalSco?: string | null;
    alwaysOn?: string | null;
  } | null;
}

export interface HostNote {
  pfields: string[];
  subjectiveDuration: number;
  tied: boolean;
}

export type HostRequest =
  | { kind: 'pythonProcessor'; code: string; notes: HostNote[] }
  | { kind: 'audio'; path: string }
  | {
      kind: 'script';
      language: string;
      phase: string;
      code: string;
      duration: number;
      command: string | null;
    };
export type HostReply =
  | { kind: 'notes'; notes: HostNote[] }
  | { kind: 'audio'; path: string; channels: number; sampleRate: number; frames: number }
  | { kind: 'text'; text: string };

export interface HostSession {
  resolve(request: HostRequest, signal: AbortSignal): HostReply | Promise<HostReply>;
  dispose(): void | Promise<void>;
}

export interface CompileOptions {
  /** Only enable when the supplied session accepts Python note processing. */
  pythonProcessor?: boolean;
  disk?: boolean;
  signal?: AbortSignal;
  openSession?: (signal: AbortSignal) => HostSession | Promise<HostSession>;
  /** Host-verified channel counts keyed by authored path. Requires openSession. */
  audioLayout?: Readonly<Record<string, number>>;
}

export interface CsdOptions {
  /** Include gated mixer RMS and peak taps in realtime CSD. Defaults to false. */
  emitMetering?: boolean;
}

export type MeterChannelBinding = {
  /** Prefix for a strip's zero-indexed meter lanes in this CSD. */
  csdKey: string;
  displayName: string;
} & ({ kind: 'source' | 'sub'; channelIndex: number } | { kind: 'master'; channelIndex?: never });

export interface MeterBindingMap {
  entries: MeterChannelBinding[];
  /** Number of output lanes per strip. */
  nchnls: number;
}

export interface StandaloneCsdResult {
  csdText: string;
  /** Present when realtime metering was requested and the mixer is enabled. */
  meterBindingMap?: MeterBindingMap;
}

export interface ScheduledScoreEvent {
  /** Lossless session-local wire identity. */
  key: string;
  sourceOrder: number;
  placement: string;
  note: string;
  startBeat: number;
  endBeat: number;
  pfields: number[];
}

export interface ScheduledScoreStartup extends StandaloneCsdResult {
  readonly parameters: ReadonlyArray<{
    uniqueId: string;
    name: string;
    compilationVarName: string;
    value: number;
    automationEnabled: boolean;
    curve: string;
    resolution: number;
    points: [number, number][];
  }>;
  readonly mixerGateBindings?: {
    signature: string;
    commitChannel: string;
    appliedChannel: string;
    gates: ReadonlyArray<{
      ordinal: number;
      bankSymbols: readonly [string, string];
      initial: number;
      locator: {
        route: 'output' | 'send';
        channelOrdinal: number;
        channelKind: 'source' | 'sub' | 'master';
        channelIdentity: string;
        entryIdentity: string;
        association: string;
        chainKind?: 'pre' | 'post';
        chainIndex?: number;
        targetName?: string;
      };
    }>;
  };
  readonly pannerBindings?: {
    signature: string;
    scoreLawChannel: string;
    scoreBoostChannel: string;
    channels: ReadonlyArray<{
      channelIdentity: string;
      channelOrdinal: number;
      channelKind: 'source' | 'sub' | 'master';
      modeChannel: string;
    }>;
  };
}

export interface ScheduledScore {
  document: string;
  revision: number;
  startup: ScheduledScoreStartup;
  startupDependencySignature: string;
  instrumentNumbers: number[];
  startBeat: number;
  endBeat: number;
  bounded: boolean;
  tailSeconds: number;
  tempo: { beat: number; bpm: number; linear: boolean }[];
  events: ScheduledScoreEvent[];
}

export interface PreparedClipEvent {
  key: string;
  sourceOrder: number;
  startBeat: number;
  endBeat: number;
  pfields: number[];
}
export interface PreparedClipScore {
  document: string;
  revision: number;
  startup: ScheduledScoreStartup;
  startBeat: number;
  endBeat: number;
  bounded: boolean;
  tailSeconds: number;
  tempo: ScheduledScore['tempo'];
  grid: [number, number][];
  tracks: number[];
  events: PreparedClipEvent[];
  scoreTrackKeys: number[];
  clips: {
    clipId: string;
    instanceId: string;
    trackKey: number;
    lengthBeats: number;
    looping: boolean;
    events: PreparedClipEvent[];
  }[];
}

export interface PreparedTrackEvent {
  mediaId: number;
  /** Inspection only. Playback requires derived media, never the original path directly. */
  stretch: {
    mode: 'sync' | 'repitch';
    sourceStartFrame: number;
    /** Exclusive. */
    sourceEndFrame: number;
    outputSampleRate: number;
    outputKsmps: number;
    outputFrames: number;
    channels: number;
  } | null;
  key: string;
  trackKey: number;
  sourceOrder: number;
  startBeat: number;
  endBeat: number;
  pfields: number[];
  path: string;
  channels: number;
  sampleRate: number;
  frames: number;
  renderedStart: number;
  renderedEnd: number;
  entryFrame: number;
}

export interface PreparedTrackScore extends Pick<
  ScheduledScore,
  | 'document'
  | 'revision'
  | 'startup'
  | 'startupDependencySignature'
  | 'startBeat'
  | 'endBeat'
  | 'bounded'
  | 'tailSeconds'
  | 'tempo'
> {
  /** Compatibility alias for one original-speed event. */
  event?: PreparedTrackEvent;
  events: PreparedTrackEvent[];
}

export class BlueProject {
  constructor(bindings: ProjectBindings);
  load(xml: string, label: string, idPrefix: string): LoadReport;
  inspect(): ProjectView;
  scoreTimeline(): TimelineGroup[];
  /** Read document-local keys and clip geometry, with effective layer mute and solo values. */
  keyedScoreTimeline(): KeyedTimelineGroup[];
  instrumentTargets(): InstrumentTarget[];
  /** Read the ordered UDOs of a GenericInstrument or BlueSynthBuilder assignment. */
  instrumentOpcodeState(target: string): ProjectOpcodeState;
  /** Inspect BlueSynthBuilder controls, bindings and presets by stable assignment target. */
  bsbInterface(target: string): BsbInterface;
  exportBsbPreset(target: string, path: readonly number[]): string;
  copyBsbWidgets(target: string, widgets: readonly string[]): string;
  /** Copy a GenericInstrument by stable target into an independent snapshot. */
  copyInstrument(target: string): InstrumentClipboard;
  copyLibraryInstrument(target: string): InstrumentClipboard;
  /** Commit a revision-bound assignment edit and return its effect, or null when unchanged. */
  applyArrangement(patch: ArrangementPatch): ArrangementChange | null;
  projectCode(field: ProjectCodeField): string;
  applyProjectCode(patch: ProjectCodePatch): boolean;
  projectProperties(): ProjectProperties;
  applyProjectProperties(patch: ProjectPropertiesPatch): boolean;
  scratchPad(): ScratchPadSnapshot;
  applyScratchPad(patch: ScratchPadPatch): boolean;
  /** Inspect authored score timing without rendering or changing the document. */
  midiInput(): MidiInputSnapshot;
  applyMidiInput(patch: MidiInputPatch): boolean;
  mapMidiInput(key: number, velocity: number): [pitch: number, amplitude: number];
  midiInputTarget(): number;
  blueLive(): BlueLiveSnapshot;
  applyBlueLive(patch: BlueLivePatch): boolean;
  prepareBlueLiveTrigger(request: BlueLiveTrigger): BlueLiveBatch;
  clipsSnapshot(): ClipsSnapshot;
  clipsClipText(slot: ClipsSlot, id: string): string;
  copyClipXml(slot: ClipsSlot, id: string): string;
  applyClips(patch: ClipsPatch): boolean;
  previewClipsPlacement(request: ClipsPlacementRequest): ClipsPlacementPreview;
  applyClipsPlacement(patch: ClipsPlacementPatch): boolean;
  scoreTiming(): ScoreTiming;
  /** Submit one revision-bound tempo or meter change. */
  applyScoreTiming(patch: ScoreTimingPatch): boolean;
  /** Read project opcodes in authored order with distinct document-local IDs. */
  projectOpcodeState(): ProjectOpcodeState;
  /** Replace one definition's code, comments or both. Return whether it changed. */
  applyProjectOpcode(patch: ProjectOpcodePatch): boolean;
  /** Author a project opcode definition at the captured revision. Return whether it committed. */
  applyProjectOpcodeDefinition(patch: ProjectOpcodeDefinitionPatch): boolean;
  /** Format a detached draft as Csound source without changing the project or pending compilation. */
  formatProjectOpcodeSource(draft: ProjectOpcodeSource): string;
  scoreTargets(): ScoreTarget[];
  revision(): number;
  patch(target: string | null, change: ProjectEdit): ProjectPatch;
  transport(): { patch: TransportPatch; markers: [string, number][]; scoreEnd: number };
  applyTransport(patch: TransportPatch): TransportPatch;
  effectSnapshot(target: string): EffectSnapshot;
  /** Read the ordered UDOs of one effect instance by its stable mixer entry target. */
  effectOpcodeState(target: string): ProjectOpcodeState;
  copyEffectWidgets(target: string, widgets: readonly string[]): string;
  /** Copy one project effect for repeated pastes within the same open document. */
  copyEffect(target: string): EffectTransfer;
  /** Detach a send and its return key for paste in this project. */
  copySend(target: string): SendTransfer;
  mixerSendMoveChoices(target: string): MixerSendMoveChoice[];
  mixerSnapshot(): MixerSnapshot;
  automationSnapshot(): AutomationSnapshot;
  /** Prepare the edited line as detached [beat, value] pairs at the patch revision. */
  previewAutomationPoints(patch: AutomationPointPatch): [number, number][];
  applyAutomation(patch: AutomationPatch): boolean;
  previewAutomationRange(patch: AutomationRangePatch): AutomationRangePreview;
  applyAutomationRange(patch: AutomationRangePatch): boolean;
  applyMixer(patch: MixerPatch): boolean;
  markerState(): MarkerState;
  applyMarker(patch: MarkerPatch): boolean;
  applyPlacement(patch: PlacementPatch): boolean;
  editableScoreLayers(): EditableScoreLayer[];
  applyStructure(patch: StructurePatch): boolean;
  scoreLayerTargets(): ScoreLayerTarget[];
  applyLayer(patch: LayerPatch): boolean;
  copyScoreSelection(targets: readonly string[]): ScoreClipboard;
  projectSoundObjects(): ProjectSoundObject[];
  projectSoundObjectXml(id: string): string;
  detachedProjectSoundObjectXml(id: string): string;
  placedSoundObjectXml(target: string): string;
  applySelection(patch: SelectionPatch): SelectionChange | null;
  noteProcessorChain(target: NoteProcessorTarget): NoteProcessor[];
  noteProcessorCount(target: NoteProcessorTarget): number;
  noteProcessorPresets(): NoteProcessorPreset[];
  applyNoteProcessors(patch: NoteProcessorPatch): boolean;
  scoreObjectProperties(target: string): ScoreObjectProperties;
  scoreObjectPropertiesTargets(): ScoreObjectProperties[];
  applyScoreObjectProperties(patch: ScoreObjectPropertiesPatch): boolean;
  machineSound(target: string): MachineSound;
  soundObjectContent(target: string): SoundObjectContent;
  applySoundObject(patch: SoundObjectPatch): boolean;
  /** Lists distinct references without reading the filesystem. */
  repairableAudioPaths(): string[];
  /** The caller verifies replacement paths and audio metadata. */
  applyAudioRepair(patch: AudioRepairPatch): boolean;
  applyAudioClip(patch: AudioClipPatch): boolean;
  patternGrid(target: string): PatternGridProjection;
  patternSourceGrid(row: string, target: string): PatternGridProjection;
  applyPatternSourceGrid(patch: PatternSourceGridPatch): boolean;
  patternGridTargets(): PatternGridTarget[];
  applyPatternGrid(patch: PatternGridPatch): boolean;
  pianoRoll(target: string): PianoRollProjection;
  patternSourcePianoRoll(row: string, target: string): PianoRollProjection;
  applyPatternSourcePianoRoll(patch: PatternSourcePianoRollPatch): boolean;
  blueLivePatternGrid(slot: BlueLiveSlot, target: string): PatternGridProjection;
  blueLivePianoRoll(slot: BlueLiveSlot, target: string): PianoRollProjection;
  applyBlueLivePatternGrid(patch: BlueLivePatternGridPatch): boolean;
  applyBlueLivePianoRoll(patch: BlueLivePianoRollPatch): boolean;
  clipsPianoRoll(slot: ClipsSlot, target: string): PianoRollProjection;
  applyClipsPianoRoll(patch: ClipsPianoRollPatch): boolean;
  pianoRollTargets(): PianoRollTarget[];
  applyPianoRoll(patch: PianoRollPatch): boolean;
  applyPatch(patch: ProjectPatch): ProjectPatch;
  saveXml(): string;
  edit(change: ProjectEdit): ProjectEdit;
  /** Prepare a qualified schedule from committed state without running anything. */
  prepareClipScore(): PreparedClipScore;
  prepareScheduledScore(): ScheduledScore;
  prepareTrackScore(
    resolveAudio: (
      request: Extract<HostRequest, { kind: 'audio' }>,
    ) => Extract<HostReply, { kind: 'audio' }>,
  ): PreparedTrackScore;
  compile(options?: CompileOptions): Promise<string>;
  /** Generate the standalone score and optional meter bindings in one session. */
  compileWithBindings(options?: CompileOptions & CsdOptions): Promise<StandaloneCsdResult>;
  close(): void;
}
