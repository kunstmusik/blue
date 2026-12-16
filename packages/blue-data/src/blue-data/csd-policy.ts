import type { SharedMachineTableBank } from './shared-machine-table-bank';
import type { BlueData } from '../blue-data';
import type { PerformedMixerProgram } from './csd-performed-mixer';
import { includeCompiledRoutingIngress } from './csd-live-routing';
import { qualifyFixedCode, useMusicalClock } from './live-orchestra-fixed-bsb';
import { BlueSynthBuilder } from '../instruments/blue-synth-builder';
import {
  capturedLiveOrchestraBodies,
  prepareLiveOrchestraLayout,
  reservedLiveOrchestraSources,
  requiresPinnedAddress,
  type LiveOrchestraCompileOptions,
  type LiveOrchestraPlan,
} from './live-orchestra-plan';
import { Arrangement } from '../arrangement';
import { CSOUND_MAX_OUTPUT_CHANNELS, ProjectProperties } from '../project-properties';
import { GlobalOrcSco } from '../global-orc-sco';
import { Tables } from '../tables';
import { isStartupFunctionTable } from '../score/startup-function-table';
import { Score } from '../score/score';
import {
  compiledClipTargets,
  compiledNamedPerformanceTargets,
  recordSharedAutomation,
  sharedPlaybackCompilations,
} from '../score/runtime-score-provenance';
import type { ScoreGenerationOptions } from '../score/score-generation-options';
import { Note } from '../sound-objects/note';
import { NoteList } from '../sound-objects/note-list';
import {
  deferSoundInstruments,
  finalizeSoundInstruments,
} from '../sound-objects/sound-occurrences';
import { Mixer } from '../mixer/mixer';
import { Effect } from '../mixer/effect';
import {
  formatMixerStringLiteral,
  prepareLiveMixerBindings,
  supportsLiveMixerProfile,
  type LiveMixerCompileOptions,
  type LiveMixerManifest,
} from '../mixer/live-mixer-plan';
import { OpcodeList } from '../opcodes/opcode-list';
import { Parameter } from '../automation/parameter';
import { getParameterInstrumentTextJava } from '../automation/csd-parameter-automation';
import { GenericInstrument } from '../instruments/generic-instrument';
import { CompileData } from '../compile-data';
import type {
  CompiledBlueX7Binding,
  CompiledMidiInstrumentTarget,
  CompiledMixerGateBindings,
  CompiledPannerBindings,
  MeterBindingMap,
} from '../compile-data';

import { getAllParameters, assignParameterNames } from '../automation/parameter-helper';
import { AudioLayoutCompileError, type AudioLayoutManifest } from '../score/audio/audio-layout';
import { disposeJavaScriptCompileState } from '../javascript-runtime';
import type { JavaScriptSession } from '../javascript-runtime';
import type { JavaRuntimeClientContract } from '../java-runtime';
import {
  processCommandBlocks,
  preprocessSco,
  getTempoScore,
  getTempoMapFromScoreText,
  readAudioClipScoreTempo,
  scanScoreLineComments,
} from '../utilities/csd-render';
import { TempoMap } from '../time/tempo-map';
import {
  MIXER_GATE_SYMBOL_PREFIX,
  MIXER_GATE_COMMIT_CHANNEL,
  MIXER_GATE_APPLIED_CHANNEL,
  MIXER_GATE_RAMP_SECONDS,
  type BlueMixerGateContext,
  generateMixerOrchestra,
  buildMeterBindingMap,
  buildBlueMixerGateContext,
  buildCompiledMixerGateBindings,
  buildMixerGateInitStatements,
  buildCompiledPannerBindings,
  buildPannerInitStatements,
} from './csd-mixer-codegen';
export {
  MIXER_GATE_SYMBOL_PREFIX,
  MIXER_GATE_COMMIT_CHANNEL,
  MIXER_GATE_APPLIED_CHANNEL,
  MIXER_GATE_RAMP_SECONDS,
  type BlueMixerGateContext,
};
import {
  type CsdRenderProfile,
  buildOrchestraHeader,
  getNchnls,
  readPlaybackLayout,
  getRenderWindow,
  assignChannelIds,
  buildScoreText,
  buildRuntimeInitStatements,
  collectAlwaysOnInstruments,
  appendParameterAutomationNotes,
  appendParameterScore,
  addScoreNote,
  pinLiveOrchestraMixer,
  buildProjectInfo,
  createRenderSnapshot,
  createRenderEndInstrument,
  getNoteListDuration,
  getNoteListDurationFromText,
  buildParameterInits,
  collectStringChannels,
  buildParameterMap,
  buildStringChannelInits,
  appendFtgenTableNumbers,
} from './csd-parameter-score';
export { buildScoreText };
import { getBoundedScoreGlobalScore, planScoreAudioExcerpts } from './csd-audio-clip-score';
import { computeDiskPruningSet, getEffectiveTrackLayerMuteSoloMode } from './csd-disk-pruning';

/** Generated Csound text and render-local bindings that a host can use to control the compiled snapshot. */
export type RenderCsdResult = {
  /** Immutable owner-specific tables in a shared playback startup document. */
  readonly machineTables?: readonly SharedMachineTableBank[];
  /** Complete generated Csound document. */
  csdText: string;
  /** Interactive graph and generated channels, present when negotiated by the realtime host. */
  liveMixer?: LiveMixerManifest;
  /** Optional ordered source layout for negotiated shared playback, when qualified. */
  liveOrchestra?: LiveOrchestraPlan;
  /** Reason a requested live Orchestra layout fell back to the ordinary startup program. */
  liveOrchestraUnavailable?: string;
  /** Exact generated always-on notes left in the startup Score of a shared or Live-only host.
   * Excludes authored events and helpers started by the Live Orchestra clock. */
  liveOnlyAlwaysOnNotes?: readonly string[];
  /** Stable effect channels driven by stock Score parameter instruments in this shared session. */
  sharedEffectAutomation?: readonly string[];
  /** Immutable startup material for an interactive whole-CSD or scheduler-owned performance. */
  startupDependencySignature?: string;
  /** Automation parameters collected for this compilation, when available. */
  parameters?: Parameter[];
  /** Initial string channel values and their generated Csound channel names. */
  stringChannels?: Array<{
    /** Name of the object that supplies this string. */
    objectName: string;
    /** Initial value to send to Csound. */
    value: string;
    /** Generated Csound name for the string channel. */
    channelName: string;
  }>;
  /**
   * Spec 067 disposable compiled MIDI target catalog: the exact enabled base Track
   * and Orchestra instruments compiled into this CSD snapshot, keyed by stable
   * project identity. Derived render output only; never serialized to XML.
   */
  midiInstrumentTargets: readonly CompiledMidiInstrumentTarget[];
  /**
   * Spec 092 disposable compiled BlueX7 bindings for this render: owner
   * identity -> direct-global parameter channels and per-instance domain epoch.
   * Derived render output only; never serialized to XML. Empty
   * when the project has no BlueX7 instruments.
   */
  blueX7Bindings: readonly CompiledBlueX7Binding[];
  /** Meter channels for this snapshot when metering was enabled. */
  meterBindingMap?: MeterBindingMap;
  /**
   * Spec 111 disposable compiled mixer gate bindings for realtime/BlueLive
   * renders: the deterministic mute/solo gate catalog staged through the
   * engine batch channel API. Absent for disk renders and when the mixer is
   * disabled. Derived render output only; never serialized to XML.
   */
  mixerGateBindings?: CompiledMixerGateBindings;
  /**
   * Spec 113 disposable compiled panner bindings for realtime/BlueLive
   * renders: score pan law/boost control channels and channel mode channels.
   * Absent when panning is disabled. Derived render output only; never serialized to XML.
   */
  pannerBindings?: CompiledPannerBindings;
};

type BlueDataCsdState = {
  arrangement: Arrangement;
  projectProperties: ProjectProperties;
  globalOrcSco: GlobalOrcSco;
  tableSet: Tables;
  score: Score;
  renderStartTime: number;
  renderEndTime: number;
  mixer: Mixer;
  opcodeList: OpcodeList;
};

function getBlueDataState(blueData: BlueData): BlueDataCsdState {
  return blueData as unknown as BlueDataCsdState;
}

export function configureCompileChannels(compileData: CompileData, nchnls: number): void {
  compileData.setNchnls(nchnls);
  // A stored mixer preference must not constrain a direct device route.
  if (!compileData.isMixerEnabled() && nchnls > 2) compileData.setPanningEnabled(false);
  if (
    nchnls >= 1 &&
    nchnls <= CSOUND_MAX_OUTPUT_CHANNELS &&
    (!compileData.isPanningEnabled() || nchnls <= 2)
  )
    return;
  throw new AudioLayoutCompileError(`Unsupported project output channel count (${nchnls})`, {
    code: 'UNSUPPORTED_OUTPUT_CHANNELS',
    outputChannels: nchnls,
  });
}

interface StandardCSDState {
  blueData: BlueData;
  profile: CsdRenderProfile;
  runtimeScore: boolean;
  runtimeClips: boolean;
  sharedPlayback: boolean;
  readonly liveOnly: boolean;
  reservedEndId?: string;
  readonly midiInstrumentTargets: readonly CompiledMidiInstrumentTarget[];
  sharedAutomationTargets: number[];
  sharedEffectAutomation?: readonly string[];
  liveMixer?: LiveMixerCompileOptions;
  liveOrchestra?: LiveOrchestraCompileOptions;
  orchestraNotes?: NoteList;
  readonly sharedHelperIds: Set<number>;
  effectBindings?: ReturnType<typeof prepareLiveMixerBindings>;
  performedMixer?: PerformedMixerProgram;
  clonedArrangement: Arrangement;
  clonedTables: Tables;
  clonedMixer: Mixer;
  compileData: CompileData;
  actualEmitMetering: boolean;
  channelIdAssignments: ReturnType<typeof assignChannelIds>;
  gateContext: ReturnType<typeof buildBlueMixerGateContext>;
  gateBindings: ReturnType<typeof buildCompiledMixerGateBindings> | undefined;
  orchestraHeader: string;
  nchnls: number;
  pannerBindings: ReturnType<typeof buildCompiledPannerBindings> | undefined;
  globalOrc: string;
  structuralGlobalOrc: string;
  baseGlobalSco: string;
  udos: OpcodeList;
  startTime: number;
  endTime: number;
  pruneInaudibleTracks: Set<string> | undefined;
  prunedDurationSink: { value: number };
}

interface StandardCSDOrchestraInputs {
  allParameters: ReturnType<CompileData['getOriginalParameters']>;
  allStringChannels: ReturnType<CompileData['getStringChannels']>;
  parameterMap: ReturnType<typeof buildParameterMap>;
  globalSco: string;
  liveOnlyAlwaysOnNotes?: readonly string[];
  mixerInstruments: string;
  structuralMixerInstruments: string;
  arrangementGlobalOrc: string;
  udoText: string;
  structuralUdoText: string;
  liveMixer?: LiveMixerManifest;
  effectParameterChannels: ReadonlySet<string>;
}

function createStandardCSDState(
  blueData: BlueData,
  profile: CsdRenderProfile,
  session?: JavaScriptSession,
  runtimeClient?: JavaRuntimeClientContract | null,
  emitMetering = false,
  layoutManifest?: AudioLayoutManifest | null,
  runtimeScore = false,
  runtimeClips = false,
  sharedPlayback = false,
  liveMixer?: LiveMixerCompileOptions,
  liveOrchestra?: LiveOrchestraCompileOptions,
  liveOnly = false,
): StandardCSDState {
  if (sharedPlayback) {
    const { validChannels, validBlock } = readPlaybackLayout(blueData);
    if (!validChannels)
      throw new Error(
        `Stock Csound 7 supports 1 to ${CSOUND_MAX_OUTPUT_CHANNELS} output channels.`,
      );
    if (!validBlock)
      throw new Error(
        'Shared playback requires a positive integer ksmps that fits the output buffer.',
      );
  }
  const {
    arrangement: clonedArrangement,
    tables: clonedTables,
    mixer: clonedMixer,
    compileData,
  } = createRenderSnapshot(
    blueData,
    session,
    runtimeClient,
    layoutManifest,
    liveMixer,
    sharedPlayback ? liveOrchestra : undefined,
  );
  if (runtimeClips) compiledClipTargets.set(compileData, new Set());
  const reservedSources = reservedLiveOrchestraSources.get(compileData);
  const midiInstrumentTargets = sharedPlayback
    ? compileData
        .getCompiledMidiInstrumentTargets()
        .filter((target) => !reservedSources?.has(Number(target.runtimeInstrumentId)))
    : [];
  if (sharedPlayback) {
    sharedPlaybackCompilations.add(compileData);
    const namedTargets = new Map<string, boolean>();
    for (const target of midiInstrumentTargets) {
      for (const label of String(target.runtimeInstrumentId).split(',')) {
        const name = label.trim().replace(/^\+/, '');
        if (/^[A-Za-z_]\w*$/.test(name)) namedTargets.set(name, false);
      }
    }
    compiledNamedPerformanceTargets.set(compileData, namedTargets);
  }
  if (sharedPlayback && liveOrchestra) capturedLiveOrchestraBodies.set(compileData, []);
  return {
    blueData,
    profile,
    runtimeScore,
    runtimeClips,
    sharedPlayback,
    liveOnly,
    midiInstrumentTargets,
    sharedAutomationTargets: [],
    sharedHelperIds: new Set(),
    liveMixer: clonedMixer.isEnabled() ? liveMixer : undefined,
    liveOrchestra,
    clonedArrangement,
    clonedTables,
    clonedMixer,
    compileData,
    actualEmitMetering: profile !== 'disk' && emitMetering,
    channelIdAssignments: new Map(),
    gateContext: null,
    gateBindings: undefined,
    orchestraHeader: '',
    nchnls: 0,
    pannerBindings: undefined,
    globalOrc: '',
    structuralGlobalOrc: '',
    baseGlobalSco: '',
    udos: new OpcodeList(),
    startTime: 0,
    endTime: 0,
    pruneInaudibleTracks: undefined,
    prunedDurationSink: { value: 0 },
  };
}

function appendGlobalOrcText(current: string, section: string): string {
  if (!section) {
    return current;
  }
  const separator = current.length > 0 && !current.endsWith('\n') ? '\n' : '';
  return `${current}${separator}${section}`;
}

function appendStandardGlobalOrc(
  state: StandardCSDState,
  section: string,
  structuralSection: string = section,
): void {
  state.globalOrc = appendGlobalOrcText(state.globalOrc, section);
  state.structuralGlobalOrc = appendGlobalOrcText(state.structuralGlobalOrc, structuralSection);
}

function buildStructuralPannerInitStatements(bindings: CompiledPannerBindings): string {
  const lines: string[] = [
    `${bindings.scoreLawChannel} chnexport "${bindings.scoreLawChannel}", 3`,
    `${bindings.scoreBoostChannel} chnexport "${bindings.scoreBoostChannel}", 3`,
  ];
  for (const channel of bindings.channels) {
    lines.push(`${channel.modeChannel} chnexport "${channel.modeChannel}", 3`);
  }
  return lines.join('\n');
}

function buildStructuralParameterInits(parameters: readonly Parameter[]): string {
  const lines: string[] = [];
  for (const param of parameters) {
    const varName = param.getCompilationVarName();
    if (!varName) continue;
    lines.push(`${varName} chnexport "${varName}", 3`);
  }
  return lines.join('\n');
}

function prepareStandardCSDScoreGeneration(state: StandardCSDState) {
  const { blueData, profile, clonedArrangement, clonedTables, clonedMixer, compileData } = state;
  const channelIdAssignments = assignChannelIds(blueData, clonedMixer);
  for (const [channel, id] of channelIdAssignments) {
    compileData.getChannelIdAssignments().set(channel, id);
  }
  compileData.setMixerEnabled(clonedMixer.isEnabled());
  // Build CsInstruments header (sr/ksmps/nchnls/0dbfs go here, not in CsOptions).
  const orchestraHeader = buildOrchestraHeader(blueData, profile);
  const nchnls = getNchnls(blueData, profile);
  configureCompileChannels(compileData, nchnls);

  const gateMode = profile === 'disk' ? 'fixed' : 'live';
  let gateContext = buildBlueMixerGateContext(
    clonedMixer,
    gateMode,
    state.runtimeScore || state.liveMixer !== undefined,
    state.liveMixer !== undefined,
  );
  if (
    state.liveMixer &&
    gateContext &&
    !supportsLiveMixerProfile(gateContext.orderedChannels, nchnls, gateContext.sendGateOrdinals)
  ) {
    state.liveMixer = undefined;
    gateContext = buildBlueMixerGateContext(clonedMixer, gateMode, state.runtimeScore);
  }
  const gateBindings = gateContext ? buildCompiledMixerGateBindings(gateContext) : undefined;
  const pannerBindings =
    clonedMixer.isEnabled() && compileData.isPanningEnabled() && nchnls === 2 && profile !== 'disk'
      ? buildCompiledPannerBindings(clonedMixer)
      : undefined;

  state.globalOrc = getBlueDataState(blueData).globalOrcSco.getGlobalOrc() || '';
  state.structuralGlobalOrc = state.globalOrc;
  const baseGlobalSco = getBlueDataState(blueData).globalOrcSco.getGlobalSco() || '';

  if (clonedMixer.isEnabled()) {
    const mixerInits = clonedMixer.getInitStatements(
      channelIdAssignments,
      nchnls,
      state.actualEmitMetering,
    );
    if (mixerInits) {
      // Java appends an extra newline after mixer init statements before
      // adding them to GlobalOrcSco, which preserves a two-blank-line gap
      // before parameter init statements.
      appendStandardGlobalOrc(state, `${mixerInits}\n\n`);
    }
    if (gateContext && gateBindings && gateContext.mode === 'live') {
      const gateInits = buildMixerGateInitStatements(gateBindings);
      if (gateInits) {
        appendStandardGlobalOrc(
          state,
          `${gateInits}\n\n`,
          `<MixerGateBindings>${gateBindings.signature}</MixerGateBindings>\n\n`,
        );
      }
    }
    if (pannerBindings && profile !== 'disk') {
      const pannerInits = buildPannerInitStatements(blueData, pannerBindings, clonedMixer);
      const structuralPannerInits = buildStructuralPannerInitStatements(pannerBindings);
      if (pannerInits) {
        appendStandardGlobalOrc(state, `${pannerInits}\n\n`, `${structuralPannerInits}\n\n`);
      }
    }
  }

  const udos = new OpcodeList(getBlueDataState(blueData).opcodeList);

  const effectBindings =
    state.liveMixer && gateContext
      ? prepareLiveMixerBindings(gateContext.orderedChannels, blueData.getRenderStartTime())
      : undefined;
  const effectParameters = new Set(
    [...(effectBindings?.keys() ?? [])].flatMap((effect) => effect.getParameters()),
  );
  const parameters = getAllParameters(
    clonedArrangement,
    clonedMixer,
    compileData.isPanningEnabled(),
  ).filter((parameter) => !effectParameters.has(parameter));
  assignParameterNames(parameters);
  state.performedMixer?.bindStockAutomation(blueData.getMixer(), clonedMixer);
  const stringChannels = collectStringChannels(blueData, clonedArrangement);
  compileData.registerExistingAutomationState(parameters, stringChannels);

  appendFtgenTableNumbers(state.globalOrc, clonedTables);
  clonedArrangement.generateFTables(clonedTables);
  compileData.registerBlueX7CompiledBindings();

  const { startTime, endTime } = state.runtimeScore
    ? { startTime: 0, endTime: -1 }
    : getRenderWindow(blueData, state.performedMixer ? 'realtime-playback' : profile);
  const pruneInaudibleTracks =
    gateContext?.mode === 'fixed' && !state.performedMixer
      ? computeDiskPruningSet(blueData, gateContext)
      : undefined;
  const prunedDurationSink = { value: 0 };
  if (!state.runtimeScore)
    planScoreAudioExcerpts(blueData, compileData, baseGlobalSco, startTime, endTime);
  deferSoundInstruments(compileData);

  Object.assign(state, {
    channelIdAssignments,
    gateContext,
    gateBindings,
    effectBindings,
    orchestraHeader,
    nchnls,
    pannerBindings,
    baseGlobalSco,
    udos,
    startTime,
    endTime,
    pruneInaudibleTracks,
    prunedDurationSink,
  });

  return {
    trackLayerMuteSoloMode: getEffectiveTrackLayerMuteSoloMode(blueData, clonedMixer.isEnabled()),
    pruneInaudibleTracks:
      pruneInaudibleTracks && pruneInaudibleTracks.size > 0 ? pruneInaudibleTracks : undefined,
    prunedDurationSink,
  };
}

// The compatibility host does not follow authored Score sections or their
// clocks. Startup table lines in the first section still initialize at zero.
function takeLiveStartupTables(score: string): string {
  const tables: string[] = [];
  let inBlockComment = false;
  for (const line of score.split(/\r?\n/)) {
    const scanned = scanScoreLineComments(line, inBlockComment);
    inBlockComment = scanned.inBlockComment;
    const statement = scanned.text.trim();
    if (/^[se](?![a-z_])/i.test(statement)) break;
    if (isStartupFunctionTable(statement)) tables.push(statement);
  }
  return tables.join('\n');
}

function prepareStandardCSDOrchestraInputs(
  state: StandardCSDState,
  noteList: NoteList,
  finishAtSelectedEnd = true,
): StandardCSDOrchestraInputs {
  const {
    blueData,
    profile,
    clonedArrangement,
    clonedMixer,
    compileData,
    channelIdAssignments,
    gateContext,
    nchnls,
    udos,
    baseGlobalSco,
    startTime,
    endTime,
    runtimeScore,
    pruneInaudibleTracks,
    prunedDurationSink,
    actualEmitMetering,
  } = state;

  finalizeSoundInstruments(noteList, compileData, startTime, endTime);
  clonedArrangement.generateUserDefinedOpcodes(udos);
  const scoreParameters = compileData.getOriginalParameters();
  const scoreStringChannels = compileData.getStringChannels();
  const effects = [...(state.effectBindings?.entries() ?? [])].filter(
    ([effect]) => effect.isEnabled() && effect.getCode(),
  );
  const effectParameters = effects.flatMap(([effect]) => effect.getParameters());
  const effectStrings = effects.flatMap(([, bindings]) =>
    bindings.strings.map(({ objectName, value, channel }) => ({
      objectName,
      value,
      channelName: channel,
    })),
  );
  const allParameters = effectParameters.length
    ? [...scoreParameters, ...effectParameters]
    : scoreParameters;
  const allStringChannels = effectStrings.length
    ? [...scoreStringChannels, ...effectStrings]
    : scoreStringChannels;
  compileData.setHandleParametersAndChannels(false);

  // Csound numbers named instruments after the highest numeric instrument.
  // Match the disk render's end marker without scheduling an exit on a live host
  // or exposing this private number as an input target.
  if (state.sharedPlayback && compiledNamedPerformanceTargets.get(compileData)?.size) {
    const disk = getRenderWindow(blueData, 'disk');
    if (disk.endTime > 0 && disk.endTime > disk.startTime) {
      // Claim the slot before allocating always-on helpers. Empty instruments
      // emit no source, so only the private end marker below declares this ID.
      state.reservedEndId = String(clonedArrangement.addInstrumentAtEnd(new GenericInstrument()));
    }
  }
  if (finishAtSelectedEnd && endTime > 0 && endTime > startTime) {
    const renderEndInstrument = createRenderEndInstrument(blueData);
    const renderEndInstrumentId = clonedArrangement.addInstrumentAtEnd(renderEndInstrument);

    const renderEndNote = Note.createNoteFromText(
      `i${renderEndInstrumentId} ${endTime - startTime} 0.1`,
    );
    if (renderEndNote) {
      noteList.add(renderEndNote);
    }
  }

  const parameterMap = buildParameterMap(blueData, clonedArrangement);

  const scoreTempoMap = getBlueDataState(blueData).score.getTimeContext().getTempoMap();
  const arrangementGlobalSco = clonedArrangement.generateGlobalSco(compileData);
  let tempoMap: TempoMap | null = null;
  // Clips and Blue Live share project startup material, including long-running effects in Global Score.
  let scoreGlobalPrefix = state.liveOnly
    ? takeLiveStartupTables(baseGlobalSco)
    : runtimeScore && !state.runtimeClips
      ? ''
      : baseGlobalSco;

  if (!runtimeScore && scoreTempoMap.isEnabled()) {
    tempoMap = scoreTempoMap;
    const authoredTempo = baseGlobalSco.trim();
    // Stock Csound rejects a second tempo statement in the same section.
    // Keep the authored table heard in historical playback of this simple score form.
    const useAuthoredTempo =
      profile === 'realtime-playback' &&
      !arrangementGlobalSco.trim() &&
      /^t[ \t]+[+\d.eE \t-]+$/.test(authoredTempo) &&
      readAudioClipScoreTempo(authoredTempo) !== null;
    if (!useAuthoredTempo) {
      const tempoStatement = getTempoScore(scoreTempoMap, startTime, endTime);
      scoreGlobalPrefix = [baseGlobalSco, tempoStatement]
        .filter((section) => section.length > 0)
        .join('\n');
    }
  } else if (!runtimeScore) {
    tempoMap = getTempoMapFromScoreText(baseGlobalSco);
  }

  const boundedScore = getBoundedScoreGlobalScore(
    compileData,
    arrangementGlobalSco,
    startTime,
    endTime,
  );
  if (boundedScore) {
    scoreGlobalPrefix = boundedScore.globalScore;
    tempoMap = boundedScore.clock;
  }
  // Pruned tracks still hold their scheduling share of the render length.
  const totalDur = Math.max(getNoteListDuration(blueData, noteList), prunedDurationSink.value);
  const processingStart = startTime;
  const globalSco = preprocessSco(
    [scoreGlobalPrefix, arrangementGlobalSco].filter(Boolean).join('\n'),
    totalDur,
    startTime,
    processingStart,
    tempoMap,
  );
  // The launcher has no timeline end and keeps its mixer and always-on instruments alive until Stop.
  const globalDur = state.runtimeClips
    ? -1
    : Math.max(totalDur, getNoteListDurationFromText(blueData, globalSco)) +
      (clonedMixer.isEnabled() ? clonedMixer.getExtraRenderTime() : 0);

  const alwaysOnInstruments = collectAlwaysOnInstruments(
    blueData,
    clonedArrangement,
    clonedMixer,
    channelIdAssignments,
    parameterMap,
    compileData,
    nchnls,
  );

  const alwaysOnNotes = new NoteList();
  for (const instrument of alwaysOnInstruments) {
    const sourceId = compileData.getInstrSourceId(instrument);
    if (sourceId && /^\d+$/.test(sourceId)) {
      const instrId = clonedArrangement.addInstrumentAtEnd(instrument);
      if (state.sharedPlayback) state.sharedHelperIds.add(instrId);
      addScoreNote(blueData, alwaysOnNotes, `i${instrId} 0 ${globalDur}`);
    } else {
      const alwaysOnId = `${sourceId ?? 'unknown'}_alwaysOn`;
      clonedArrangement.addInstrumentWithId(instrument, alwaysOnId, false);
      addScoreNote(blueData, alwaysOnNotes, `i"${alwaysOnId}" 0 ${globalDur}`);
    }
  }

  noteList.merge(alwaysOnNotes);

  let mixerEffectUDOs: string[] = [];
  let mixerInstruments = '';
  let structuralMixerInstruments = '';
  let liveMixer: LiveMixerManifest | undefined;
  if (clonedMixer.isEnabled()) {
    const mixerOutput = generateMixerOrchestra(
      blueData,
      channelIdAssignments,
      nchnls,
      udos,
      compileData,
      clonedMixer,
      actualEmitMetering,
      gateContext,
      pruneInaudibleTracks,
      state.effectBindings,
      state.performedMixer,
      state.liveMixer?.coldBank,
      state.liveMixer?.coldInstrumentBank,
      state.liveMixer?.routing,
    );
    mixerEffectUDOs = mixerOutput.effectUDOs;
    mixerInstruments = mixerOutput.instrumentsText;
    structuralMixerInstruments = mixerOutput.structuralInstrumentsText;
    liveMixer = mixerOutput.liveMixer;
    addScoreNote(blueData, noteList, `i"BlueMixer" 0 ${runtimeScore ? -1 : globalDur}`);
  }

  if (profile === 'disk') {
    appendParameterAutomationNotes(
      blueData,
      allParameters,
      noteList,
      clonedArrangement,
      startTime,
      startTime + globalDur,
    );
  }

  const arrangementGlobalOrc = processCommandBlocks(
    clonedArrangement.generateGlobalOrc(compileData),
  );

  const initStatements = buildRuntimeInitStatements(
    blueData,
    allParameters,
    scoreStringChannels,
    profile,
    state.sharedPlayback ? blueData.getRenderStartTime() : startTime,
  );
  const effectStringInits = effectStrings
    .flatMap(({ channelName, value }) => [
      `${channelName} = ${formatMixerStringLiteral(value)}`,
      `${channelName} chnexport "${channelName}", 3`,
    ])
    .join('\n');
  const stringInits = buildStringChannelInits(blueData, scoreStringChannels, profile);
  const structuralParamInits =
    profile === 'disk' ? '' : buildStructuralParameterInits(scoreParameters);
  const structuralInitStatements = [stringInits, structuralParamInits]
    .filter((section) => section.length > 0)
    .join('\n');
  if (effectStringInits) appendStandardGlobalOrc(state, effectStringInits, '');
  if (initStatements.length > 0 || structuralInitStatements.length > 0) {
    appendStandardGlobalOrc(
      state,
      initStatements.length > 0 ? `${initStatements}\n` : '',
      structuralInitStatements.length > 0 ? `${structuralInitStatements}\n` : '',
    );
  }

  const referenceControls = state.performedMixer?.globalOrchestra();
  if (referenceControls) appendStandardGlobalOrc(state, referenceControls);

  const compileGlobalOrc = compileData.getGlobalOrc();
  if (compileGlobalOrc.trim().length > 0) {
    appendStandardGlobalOrc(state, compileGlobalOrc);
  }

  const allUDOText: string[] = [];
  const masterUDOText = udos.toString().trim();
  if (masterUDOText.length > 0) {
    allUDOText.push(masterUDOText);
  }
  if (mixerEffectUDOs.length > 0) {
    allUDOText.push(...mixerEffectUDOs);
  }
  const udoText = allUDOText.length > 0 ? `${allUDOText.join('\n')}\n` : '';

  return {
    allParameters,
    allStringChannels,
    parameterMap,
    globalSco,
    liveOnlyAlwaysOnNotes: state.sharedPlayback
      ? alwaysOnNotes.map((note) => note.toScoreText())
      : undefined,
    mixerInstruments,
    structuralMixerInstruments,
    arrangementGlobalOrc,
    udoText,
    structuralUdoText: liveMixer ? masterUDOText : udoText,
    liveMixer,
    effectParameterChannels: new Set(
      effectParameters.map((parameter) => parameter.getCompilationVarName()!),
    ),
  };
}

function buildStartupDependencySignature(
  state: StandardCSDState,
  inputs: StandardCSDOrchestraInputs,
  scoreText: string,
  orc: string,
): string {
  const parameterBindings = inputs.allParameters
    .filter((parameter) => !inputs.effectParameterChannels.has(parameter.getCompilationVarName()!))
    .map((param) => `${param.getCompilationVarName() ?? ''}:${param.getName()}`)
    .join('\n');
  return (
    '<StartupDependencies>\n' +
    '<ParameterBindings>\n' +
    parameterBindings +
    '\n</ParameterBindings>\n' +
    '<CsInstruments>\n' +
    state.orchestraHeader +
    '\n\n' +
    state.structuralGlobalOrc +
    '\n\n' +
    inputs.arrangementGlobalOrc +
    '\n\n' +
    inputs.structuralUdoText +
    '\n\n' +
    orc +
    inputs.structuralMixerInstruments +
    '\n\n</CsInstruments>\n\n' +
    '<CsScore>\n\n' +
    scoreText +
    '</CsScore>\n' +
    '</StartupDependencies>'
  );
}

function buildOptionalLiveOrchestra(
  state: StandardCSDState,
  inputs: StandardCSDOrchestraInputs,
  scoreText: string,
  orc: string,
) {
  const options = state.liveOrchestra;
  const compiled = capturedLiveOrchestraBodies.get(state.compileData);
  if (!options || !compiled) return undefined;
  const { blueData, clonedMixer } = state;
  const props = blueData.getProjectProperties();
  const rate = Number(props.sampleRate);
  if (!Number.isFinite(rate) || rate <= 0) {
    throw new Error('Live Orchestra requires a positive finite realtime sample rate.');
  }
  // Keep the same initialization and declaration order as ordinary CSD generation.
  // Only a voice is recompiled. Globals, UDOs and f statements belong to fixedProgram.
  try {
    qualifyFixedCode(blueData.getGlobalOrcSco().getGlobalOrc());
    qualifyFixedCode(inputs.arrangementGlobalOrc);
    qualifyFixedCode(inputs.structuralUdoText);
  } catch (cause) {
    throw new Error(
      'Live Orchestra cannot preserve instrument references in global code or UDOs.',
      { cause },
    );
  }
  for (const section of [state.clonedTables.getAllTables(), inputs.globalSco]) {
    for (const line of section.split(/\r?\n/)) {
      const statement = line.split(';', 1)[0]!.trim();
      if (
        statement &&
        !/^t[ \t]+[+\d.eE \t-]+$/.test(statement) &&
        !isStartupFunctionTable(statement)
      )
        throw new Error('Live Orchestra cannot reschedule startup Score events.');
    }
  }
  // Named cold runners execute only as inline instances in BlueMixer. The
  // separate cleanup helpers touch detached instances only. All generated
  // helpers fit below the first widened address; no helper can claim a slot.
  const mixerNames = [...inputs.mixerInstruments.matchAll(/^[ \t]*instr[ \t]+(\S+)/gm)].map(
    (match) => match[1]!,
  );
  if (
    mixerNames.length >= 63 ||
    mixerNames.some(
      (name) =>
        name !== 'BlueMixer' &&
        !(
          inputs.liveMixer?.coldInstrumentBank &&
          /^\+blueMixerCold(?:Runner|Cleanup)(?:[0-9]|1[0-5])$/.test(name)
        ),
    )
  ) {
    throw new Error('Live Orchestra cannot pin unaccounted named mixer instruments.');
  }
  if (clonedMixer.isEnabled()) {
    const channels = [
      ...clonedMixer.getAllSourceChannels(),
      ...clonedMixer.getSubChannels(),
      clonedMixer.getMaster(),
    ];
    // The exact compiled mixer signature remains fixed. Also rule out mixer
    // code with indirect access to sources whose numeric addresses move.
    const external =
      /[#{}]|\b(?:active|alwayson|compileorc|compilestr|event(?:_i)?|evalstr|instr|nstrnum|nstrstr|maxalloc|mute|prealloc|readscore|reinit|schedule\w*|scoreline\w*|subinstr\w*|turnoff\w*|turnon)\b/i;
    for (const channel of channels) {
      for (const effect of [...channel.getPreEffects(), ...channel.getPostEffects()]) {
        if (
          effect instanceof Effect &&
          effect.isEnabled() &&
          (effect.getOpcodeList().size() ||
            external.test(effect.getCode().replace(/;[^\r\n]*/g, '')))
        ) {
          throw new Error(
            'Live Orchestra cannot account for instrument references inside a mixer effect.',
          );
        }
      }
    }
  }
  if (compiled.map(({ text }) => text).join('') !== orc) {
    throw new Error('Live Orchestra could not account for the entire generated orchestra.');
  }
  const fixedOpcodeNames: string[] = [];
  if (compiled.some(({ assignment }) => assignment.instr instanceof BlueSynthBuilder)) {
    // Only the verified prefix belongs to these instruments. Live mixer
    // effect definitions follow it and use their original source.
    const structuralUdoText = useMusicalClock(inputs.structuralUdoText);
    inputs = {
      ...inputs,
      udoText: structuralUdoText + inputs.udoText.slice(inputs.structuralUdoText.length),
      structuralUdoText,
    };
    for (const entry of inputs.structuralUdoText.matchAll(
      /^[ \t]*opcode[ \t]+([A-Za-z_]\w*)(?=[ \t,(])/gm,
    )) {
      fixedOpcodeNames.push(entry[1]!);
    }
    for (const entry of compiled) {
      const fixedVoice = entry.assignment.instr instanceof BlueSynthBuilder;
      if (fixedVoice || state.sharedHelperIds.has(Number(entry.assignment.arrangementId))) {
        qualifyFixedCode(entry.expanded, fixedVoice ? 'bsb' : 'dependency');
      }
    }
  }
  // BSB voices historically kept their exact public labels. Reserve their
  // original addresses when a fractional instance ID could lose precision.
  const precisionSensitiveTargets = new Set<number>();
  for (const note of state.orchestraNotes ?? []) {
    const p1 = Number(note.getPField(1));
    if (requiresPinnedAddress(p1)) precisionSensitiveTargets.add(Math.trunc(p1));
  }
  const layout = prepareLiveOrchestraLayout({
    precisionSensitiveTargets,
    authored: blueData.getArrangement().getArrangement(),
    compiled,
    automationTargets: new Set(state.sharedAutomationTargets),
    trackInstrumentIds: state.compileData.getTrackInstrumentIds(),
    sourceId: (instrument) => state.compileData.getInstrSourceId(instrument),
    alwaysOnTargets: state.sharedHelperIds,
    mixer: clonedMixer.isEnabled(),
    coldSources: reservedLiveOrchestraSources.get(state.compileData),
    options,
  });
  // Mirror stock admission before replacing the ordinary startup. The highest
  // address in a bank has the coarsest representable fractional precision.
  for (const note of state.orchestraNotes ?? []) {
    const p1 = Number(note.getPField(1));
    const id = Math.trunc(p1);
    if (layout.helpers.has(id))
      throw new Error('Live Orchestra cannot schedule an authored note on an always-on helper.');
    const address = layout.lastAddressById.get(id);
    const fraction = p1 - id;
    if (address !== undefined && address + fraction - address !== fraction) {
      throw new Error(
        'Live Orchestra cannot preserve this fractional instrument number exactly. Continue with ordinary playback.',
      );
    }
  }
  for (const logical of layout.helpers.keys()) {
    const startup = new RegExp(
      `^i[ \\t]*${logical}[ \\t]+0(?:\\.0+)?[ \\t]+-1(?:\\.0+)?[ \\t]*$`,
      'gm',
    );
    if ([...scoreText.matchAll(startup)].length !== 1) {
      throw new Error('Live Orchestra requires one stock startup note for each always-on helper.');
    }
    // The shared host starts the declared helper on the first musical
    // block. A parked device must not advance its modulation before Play.
    scoreText = scoreText.replace(startup, '');
  }
  if (layout.plan.mixerAddress !== undefined) {
    const address = layout.plan.mixerAddress;
    const actual = pinLiveOrchestraMixer(inputs.mixerInstruments, scoreText, address);
    const fixed = pinLiveOrchestraMixer(inputs.structuralMixerInstruments, scoreText, address);
    inputs = {
      ...inputs,
      mixerInstruments: actual.instruments,
      structuralMixerInstruments: fixed.instruments,
    };
    scoreText = actual.score;
  }
  const markers = layout.markers + '\n';
  const liveOrchestra: LiveOrchestraPlan = Object.freeze({
    ...layout.plan,
    fixedOpcodeNames: Object.freeze(fixedOpcodeNames),
    fixedProgram:
      `${JSON.stringify(layout.plan.inactivePublicIds)}\n` +
      buildStartupDependencySignature(state, inputs, scoreText, markers + layout.fixedBody),
  });
  return { liveOrchestra, inputs, orc: markers + layout.body, scoreText };
}

function assembleStandardCSDResult(
  state: StandardCSDState,
  inputs: StandardCSDOrchestraInputs,
  noteList: NoteList,
  orc: string,
): { result: RenderCsdResult; startupDependencySignature: string } {
  const {
    blueData,
    clonedTables,
    clonedMixer,
    compileData,
    actualEmitMetering,
    channelIdAssignments,
    gateContext,
    gateBindings,
    orchestraHeader,
    nchnls,
    pannerBindings,
  } = state;

  let scoreText = buildScoreText(
    blueData,
    clonedTables.getAllTables(),
    state.runtimeClips
      ? [inputs.globalSco, 'f 0 z'].filter(Boolean).join('\n')
      : state.runtimeScore
        ? 'f 0 z'
        : inputs.globalSco,
    noteList,
  );
  let liveOrchestra: LiveOrchestraPlan | undefined;
  let liveOrchestraUnavailable: string | undefined;
  if (state.liveOrchestra) {
    try {
      const layout = buildOptionalLiveOrchestra(state, inputs, scoreText, orc);
      if (layout) ({ liveOrchestra, inputs, scoreText, orc } = layout);
      else
        liveOrchestraUnavailable = 'Live Orchestra requires the shared Score and Clips scheduler.';
    } catch (error) {
      liveOrchestraUnavailable = error instanceof Error ? error.message : String(error);
    }
  }
  if (inputs.liveMixer?.routing) {
    const routing = includeCompiledRoutingIngress(
      inputs.liveMixer.routing,
      [
        orc,
        inputs.arrangementGlobalOrc,
        inputs.udoText,
        compileData.getGlobalOrc(),
        getBlueDataState(blueData).globalOrcSco.getGlobalOrc(),
      ].join('\n'),
      clonedMixer.getSubChannelDependencies(),
    );
    inputs = { ...inputs, liveMixer: { ...inputs.liveMixer, routing } };
  }
  const namedTargets = [...(compiledNamedPerformanceTargets.get(compileData) ?? [])]
    .filter(([, emitted]) => emitted)
    .map(([name]) => name);
  if (namedTargets.length && state.reservedEndId && !liveOrchestra)
    orc += `\ninstr ${state.reservedEndId} ; reserved disk render end\nendin\n`;
  const numericTargets = compiledClipTargets.get(compileData);
  // Generated inserts belong to the host even if the optional Orchestra layout
  // could not move them. Neither Score nor Clips may trigger another instance.
  for (const id of state.sharedHelperIds) numericTargets?.delete(id);
  const midiInstrumentTargets = state.midiInstrumentTargets.filter((target) =>
    String(target.runtimeInstrumentId)
      .split(',')
      .some((label) => {
        const id = label.trim().replace(/^\+/, '');
        return /^[1-9]\d*$/.test(id) ? numericTargets?.has(Number(id)) : namedTargets.includes(id);
      }),
  );
  const projectInfo = buildProjectInfo(blueData);

  const csdText =
    projectInfo +
    '<CsoundSynthesizer>\n\n' +
    '<CsInstruments>\n' +
    orchestraHeader +
    (state.runtimeScore ? '\n;@blue-score-host-v1' : '') +
    (state.runtimeClips
      ? '\n;@blue-score-clips-v2\n' +
        [';@blue-clip-targets', ...compiledClipTargets.get(compileData)!].join(' ')
      : '') +
    (state.sharedPlayback ? '\n;@blue-score-shared-v1' : '') +
    (namedTargets.length ? `\n;@blue-project-performance-targets ${namedTargets.join(' ')}` : '') +
    (state.sharedAutomationTargets.length
      ? `\n;@blue-shared-automation-targets ${state.sharedAutomationTargets.join(' ')}`
      : '') +
    '\n\n' +
    state.globalOrc +
    '\n\n' +
    inputs.arrangementGlobalOrc +
    '\n\n' +
    inputs.udoText +
    '\n\n' +
    orc +
    inputs.mixerInstruments +
    '\n\n</CsInstruments>\n\n' +
    '<CsScore>\n\n' +
    scoreText +
    '</CsScore>\n\n' +
    '</CsoundSynthesizer>';

  const startupDependencySignature =
    state.runtimeScore || inputs.liveMixer
      ? buildStartupDependencySignature(state, inputs, scoreText, orc)
      : '';
  return {
    result: {
      csdText,
      // The Live Orchestra clock owns relocated helpers and removes their
      // startup statements. Plain layouts keep the exact generated notes.
      ...(!liveOrchestra &&
        inputs.liveOnlyAlwaysOnNotes?.length && {
          liveOnlyAlwaysOnNotes: inputs.liveOnlyAlwaysOnNotes,
        }),
      ...(state.sharedEffectAutomation && { sharedEffectAutomation: state.sharedEffectAutomation }),
      ...(inputs.liveMixer ? { liveMixer: inputs.liveMixer, startupDependencySignature } : {}),
      ...(liveOrchestra ? { liveOrchestra, startupDependencySignature } : {}),
      ...(liveOrchestraUnavailable ? { liveOrchestraUnavailable } : {}),
      parameters: inputs.allParameters,
      stringChannels: inputs.allStringChannels,
      midiInstrumentTargets,
      blueX7Bindings: compileData.getBlueX7Bindings(),
      meterBindingMap:
        actualEmitMetering && clonedMixer.isEnabled()
          ? buildMeterBindingMap(clonedMixer, channelIdAssignments, nchnls)
          : undefined,
      mixerGateBindings: gateContext?.mode === 'live' ? gateBindings : undefined,
      pannerBindings,
    },
    startupDependencySignature,
  };
}

function cleanupStandardCSDState(
  compileData: CompileData,
  logPrefix: string,
  generationError: unknown,
): void {
  try {
    disposeJavaScriptCompileState(compileData);
  } catch (cleanupError) {
    if (generationError === null) {
      throw cleanupError;
    }
    console.warn(`${logPrefix} Failed to dispose JavaScript runtime state:`, cleanupError);
  }
}

/** Generates a disk or realtime CSD and its bindings synchronously. Use the async variant for Java-backed code. */
export function buildStandardCSD(
  blueData: BlueData,
  profile: CsdRenderProfile,
  session?: JavaScriptSession,
  emitMetering = false,
  layoutManifest?: AudioLayoutManifest | null,
  liveMixer?: LiveMixerCompileOptions,
): RenderCsdResult {
  return buildStandardCSDSync(
    blueData,
    profile,
    session,
    emitMetering,
    layoutManifest,
    undefined,
    undefined,
    liveMixer,
  );
}

export function buildRuntimeScoreCSD(
  blueData: BlueData,
  configureGeneration: (compileData: CompileData) => void,
  emitMetering = false,
  layoutManifest?: AudioLayoutManifest | null,
  generateClips?: (compileData: CompileData, options: ScoreGenerationOptions) => void,
  sharedPlayback = false,
  liveMixer?: LiveMixerCompileOptions,
  liveOrchestra?: LiveOrchestraCompileOptions,
) {
  let events = new NoteList();
  let enabledTargets = new Set<number>();
  let startupDependencySignature = '';
  const startup = buildStandardCSDSync(
    blueData,
    'realtime',
    undefined,
    emitMetering,
    layoutManifest,
    {
      configureGeneration,
      generateClips,
      sharedPlayback,
      captureEvents: (notes, state) => {
        events = notes;
        if (state.liveOrchestra) state.orchestraNotes = notes;
        enabledTargets =
          compiledClipTargets.get(state.compileData) ??
          new Set(
            state.clonedArrangement
              .getArrangement()
              .map(({ arrangementId }) => Number(arrangementId)),
          );
      },
      captureStartupSignature: (signature) => {
        startupDependencySignature = signature;
      },
    },
    undefined,
    liveMixer,
    undefined,
    liveOrchestra,
  );
  if (
    !startup.liveOrchestra &&
    (liveOrchestra?.coldSources === true || liveOrchestra?.coldTrackSources === true)
  ) {
    // Failed optional capacity must not affect the ordinary startup. In
    // particular, don't retain the generated silent targets on the fallback.
    return buildRuntimeScoreCSD(
      blueData,
      configureGeneration,
      emitMetering,
      layoutManifest,
      generateClips,
      sharedPlayback,
      liveMixer,
      { ownerByAssignmentId: liveOrchestra.ownerByAssignmentId },
    );
  }
  for (const definition of startup.liveOrchestra?.definitions ?? []) {
    const trackAccepted =
      definition.owner.kind === 'track' &&
      liveOrchestra?.acceptedTrackTargets?.get(definition.owner.trackId) === definition.publicId;
    if (
      definition.dormant &&
      !trackAccepted &&
      !liveOrchestra?.acceptedColdPublicIds?.has(definition.publicId)
    ) {
      enabledTargets.delete(definition.publicId);
    }
  }
  return { startup, events, enabledTargets, startupDependencySignature };
}

export async function buildSharedRuntimeScoreCSDAsync(
  data: BlueData,
  configureGeneration: (compileData: CompileData) => void,
  options: {
    session?: JavaScriptSession;
    javaRuntimeClient?: JavaRuntimeClientContract | null;
    emitMetering?: boolean;
    layoutManifest?: AudioLayoutManifest | null;
    liveMixer?: LiveMixerCompileOptions;
    liveOrchestra?: LiveOrchestraCompileOptions;
  },
) {
  let events = new NoteList();
  let enabledTargets = new Set<number>();
  const { result: startup, startupDependencySignature } = await buildStandardCSDWithRuntimeAsync(
    data,
    'realtime',
    options.session,
    options.javaRuntimeClient,
    options.emitMetering,
    options.layoutManifest,
    undefined,
    options.liveMixer,
    options.liveOrchestra,
    false,
    {
      configureGeneration,
      captureEvents(notes, state) {
        events = notes;
        if (state.liveOrchestra) state.orchestraNotes = notes;
        enabledTargets = compiledClipTargets.get(state.compileData) ?? new Set();
      },
    },
  );
  const orchestra = options.liveOrchestra;
  if (
    !startup.liveOrchestra &&
    (orchestra?.coldSources === true || orchestra?.coldTrackSources === true)
  ) {
    return buildSharedRuntimeScoreCSDAsync(data, configureGeneration, {
      ...options,
      liveOrchestra: { ownerByAssignmentId: orchestra.ownerByAssignmentId },
    });
  }
  for (const definition of startup.liveOrchestra?.definitions ?? []) {
    const trackAccepted =
      definition.owner.kind === 'track' &&
      orchestra?.acceptedTrackTargets?.get(definition.owner.trackId) === definition.publicId;
    if (
      definition.dormant &&
      !trackAccepted &&
      !orchestra?.acceptedColdPublicIds?.has(definition.publicId)
    ) {
      enabledTargets.delete(definition.publicId);
    }
  }
  return { startup, events, enabledTargets, startupDependencySignature };
}

export function buildPerformedDiskCSD(
  blueData: BlueData,
  configureGeneration: (compileData: CompileData) => void,
  editGeneratedNotes: (notes: NoteList) => void,
  layoutManifest?: AudioLayoutManifest | null,
  warmupBeats = 0,
  performedMixer?: PerformedMixerProgram,
): RenderCsdResult {
  return buildStandardCSDSync(
    blueData,
    'disk',
    undefined,
    false,
    layoutManifest,
    undefined,
    {
      configureGeneration,
      editGeneratedNotes,
      warmupBeats,
    },
    undefined,
    performedMixer,
  );
}

export function buildPerformedMixerCSD(
  blueData: BlueData,
  performedMixer: PerformedMixerProgram,
  layoutManifest?: AudioLayoutManifest | null,
): RenderCsdResult {
  return buildStandardCSDSync(
    blueData,
    'disk',
    undefined,
    false,
    layoutManifest,
    undefined,
    undefined,
    undefined,
    performedMixer,
  );
}

function appendSharedAutomation(state: StandardCSDState, notes: NoteList): void {
  const { blueData, compileData, clonedArrangement, clonedMixer } = state;
  const start = blueData.getRenderStartTime();
  const tail = clonedMixer.isEnabled() ? clonedMixer.getExtraRenderTime() : 0;
  const declaredEnd = blueData.getRenderEndTime();
  const end = declaredEnd > start ? declaredEnd + tail : -1;
  const automated = (parameter: Parameter) =>
    parameter.isAutomationEnabled() && parameter.getPointCount() >= 2;
  const effectParameters = new Map(
    [...(state.effectBindings?.keys() ?? [])]
      .filter((effect) => effect.isEnabled() && effect.getCode())
      .flatMap((effect) =>
        effect
          .getParameters()
          .map((parameter) => [parameter.getCompilationVarName()!, parameter] as const),
      ),
  );
  if (state.liveMixer) {
    state.sharedEffectAutomation =
      state.liveMixer.sharedEffectAutomation ??
      [...effectParameters]
        .filter(([, parameter]) => automated(parameter))
        .map(([channel]) => channel);
  }
  const lanes = [
    ...compileData
      .getOriginalParameters()
      .filter(automated)
      .flatMap((parameter) => {
        const channel = parameter.getCompilationVarName();
        return channel ? [{ channel, parameter, effect: false as const }] : [];
      }),
    ...(state.sharedEffectAutomation ?? []).map((channel) => ({
      channel,
      parameter: effectParameters.get(channel),
      effect: true as const,
    })),
  ];
  for (const { channel, parameter, effect } of lanes) {
    if (effect && !/^gk_blueLiveEffect[0-9a-f]{16}_\d+$/.test(channel))
      throw new Error('Shared mixer automation requires a generated effect channel.');
    if (!parameter) appendStandardGlobalOrc(state, `${channel} init 0\n`, '');
    const instrument = new GenericInstrument();
    instrument.setName(effect ? 'Mixer parameter' : `Param: ${parameter.getName()}`);
    // A constant init note already expires at its ordinary Score deadline.
    // Use Csound's stock line opcode for the nonconstant segments.
    instrument.setText(
      getParameterInstrumentTextJava(channel, effect ? -1 : parameter.getResolution()).replace(
        /^turnoff\n?/gm,
        '',
      ),
    );
    const target = clonedArrangement.addInstrumentAtEnd(instrument);
    state.sharedAutomationTargets.push(target);
    // A removed lane retains its instrument number so a later edit cannot redirect its notes.
    if (!parameter || !automated(parameter)) continue;
    const automation = new NoteList();
    if (start > 0) {
      appendParameterScore(blueData, parameter, target, automation, 0, start);
      automation.removeIf((note) => note.getStartTime() >= start);
    }
    const selected = new NoteList();
    appendParameterScore(blueData, parameter, target, selected, start, end);
    for (const note of selected) note.setStartTime(note.getStartTime() + start);
    if (
      start > 0 &&
      parameter.getResolution() > 0 &&
      ![...selected].some((note) => note.getStartTime() === start)
    ) {
      addScoreNote(blueData, selected, `i${target} ${start} 0.0001 ${parameter.getValue(start)}`);
    }
    if (![...automation, ...selected].some((note) => note.getStartTime() === 0)) {
      const value = parameter.getValue(0);
      addScoreNote(
        blueData,
        automation,
        `i${target} 0 0.0001 ${value}${parameter.getResolution() > 0 ? '' : ` ${value}`}`,
      );
    }
    automation.merge(selected);
    if (effect && parameter.getResolution() > 0)
      for (const note of automation) note.setPField(note.getPField(4)!, 5);
    recordSharedAutomation(compileData, channel, automation);
    notes.merge(automation);
  }
}

function buildStandardCSDSync(
  blueData: BlueData,
  profile: CsdRenderProfile,
  session: JavaScriptSession | undefined,
  emitMetering: boolean,
  layoutManifest: AudioLayoutManifest | null | undefined,
  runtime?: {
    configureGeneration: (compileData: CompileData) => void;
    generateClips?: (compileData: CompileData, options: ScoreGenerationOptions) => void;
    sharedPlayback?: boolean;
    captureEvents: (notes: NoteList, state: StandardCSDState) => void;
    captureStartupSignature: (signature: string) => void;
  },
  performed?: {
    configureGeneration: (compileData: CompileData) => void;
    editGeneratedNotes: (notes: NoteList) => void;
    warmupBeats: number;
  },
  liveMixer?: LiveMixerCompileOptions,
  performedMixer?: PerformedMixerProgram,
  liveOrchestra?: LiveOrchestraCompileOptions,
): RenderCsdResult {
  const state = createStandardCSDState(
    blueData,
    profile,
    session,
    undefined,
    emitMetering,
    layoutManifest,
    runtime !== undefined,
    runtime?.sharedPlayback || runtime?.generateClips !== undefined,
    runtime?.sharedPlayback,
    liveMixer,
    liveOrchestra,
  );
  state.performedMixer = performedMixer;
  let generationError: unknown = null;
  const logPrefix = profile === 'disk' ? '[BlueData.toDiskCSD]' : '[BlueData.toCSD]';

  try {
    const scoreOptions = prepareStandardCSDScoreGeneration(state);
    runtime?.configureGeneration(state.compileData);
    performed?.configureGeneration(state.compileData);
    let noteList =
      runtime?.sharedPlayback || !runtime?.generateClips
        ? getBlueDataState(blueData).score.generateForCSD(
            state.compileData,
            state.startTime,
            state.endTime,
            scoreOptions,
          )
        : new NoteList();
    runtime?.generateClips?.(state.compileData, scoreOptions);
    if (state.sharedPlayback) appendSharedAutomation(state, noteList);
    if (performed) {
      state.prunedDurationSink.value = Math.max(
        state.prunedDurationSink.value,
        getNoteListDuration(blueData, noteList),
      );
      performed.editGeneratedNotes(noteList);
    }
    if (runtime) {
      runtime.captureEvents(noteList, state);
      noteList = new NoteList();
    }
    const inputs = prepareStandardCSDOrchestraInputs(state, noteList, performed === undefined);
    if (performed?.warmupBeats) {
      for (const note of noteList) {
        if (note.getPField(1) === '"BlueMixer"') {
          note.setSubjectiveDuration(note.getSubjectiveDuration() + performed.warmupBeats);
        } else {
          note.setStartTime(note.getStartTime() + performed.warmupBeats);
        }
      }
    }
    const orc = state.clonedArrangement.generateOrchestra(
      state.compileData,
      state.clonedMixer,
      state.nchnls,
      inputs.parameterMap,
    );
    const assembled = assembleStandardCSDResult(state, inputs, noteList, orc);
    runtime?.captureStartupSignature(assembled.startupDependencySignature);
    return assembled.result;
  } catch (error) {
    generationError = error;
    throw error;
  } finally {
    cleanupStandardCSDState(state.compileData, logPrefix, generationError);
  }
}

/** Generates a disk or realtime CSD and its bindings, optionally using a host-supplied Java client. */
export async function buildStandardCSDAsync(
  blueData: BlueData,
  profile: CsdRenderProfile,
  session?: JavaScriptSession,
  runtimeClient?: JavaRuntimeClientContract | null,
  emitMetering = false,
  layoutManifest?: AudioLayoutManifest | null,
  liveMixer?: LiveMixerCompileOptions,
): Promise<RenderCsdResult> {
  const assembled = await buildStandardCSDWithRuntimeAsync(
    blueData,
    profile,
    session,
    runtimeClient,
    emitMetering,
    layoutManifest,
    undefined,
    liveMixer,
  );
  return assembled.result;
}

type ClipGeneration = (
  compileData: CompileData,
  options: ScoreGenerationOptions,
) => void | Promise<void>;

export function buildRuntimeClipCSDAsync(
  data: BlueData,
  configure: (compileData: CompileData) => void,
  emitMetering: boolean,
  layoutManifest: AudioLayoutManifest | null | undefined,
  generate: ClipGeneration,
  session?: JavaScriptSession,
  runtimeClient?: JavaRuntimeClientContract | null,
  liveMixer?: LiveMixerCompileOptions,
  liveOrchestra?: LiveOrchestraCompileOptions,
) {
  return buildStandardCSDWithRuntimeAsync(
    data,
    'realtime',
    session,
    runtimeClient,
    emitMetering,
    layoutManifest,
    (compileData, options) => {
      configure(compileData);
      return generate(compileData, options);
    },
    liveMixer,
    liveOrchestra,
  ).then(({ result: startup, startupDependencySignature }) => ({
    startup,
    startupDependencySignature,
  }));
}

/** Builds a managed host for stopped Live performance without generating the authored timeline. */
export function buildSharedLiveOnlyCSD(
  data: BlueData,
  emitMetering: boolean,
  layoutManifest: AudioLayoutManifest | null | undefined,
  session?: JavaScriptSession,
  runtimeClient?: JavaRuntimeClientContract | null,
  liveMixer?: LiveMixerCompileOptions,
) {
  return buildStandardCSDWithRuntimeAsync(
    data,
    'realtime',
    session,
    runtimeClient,
    emitMetering,
    layoutManifest,
    undefined,
    liveMixer,
    undefined,
    true,
  );
}

async function buildStandardCSDWithRuntimeAsync(
  blueData: BlueData,
  profile: CsdRenderProfile,
  session?: JavaScriptSession,
  runtimeClient?: JavaRuntimeClientContract | null,
  emitMetering = false,
  layoutManifest?: AudioLayoutManifest | null,
  generateClips?: ClipGeneration,
  liveMixer?: LiveMixerCompileOptions,
  liveOrchestra?: LiveOrchestraCompileOptions,
  liveOnly = false,
  shared?: {
    configureGeneration: (compileData: CompileData) => void;
    captureEvents: (notes: NoteList, state: StandardCSDState) => void;
  },
) {
  const state = createStandardCSDState(
    blueData,
    profile,
    session,
    runtimeClient,
    emitMetering,
    layoutManifest,
    !!generateClips || liveOnly || !!shared,
    !!generateClips || liveOnly || !!shared,
    liveOnly || !!shared,
    liveMixer,
    liveOrchestra,
    liveOnly,
  );
  let generationError: unknown = null;
  const logPrefix = profile === 'disk' ? '[BlueData.toDiskCSDAsync]' : '[BlueData.toCSDAsync]';

  try {
    const scoreOptions = prepareStandardCSDScoreGeneration(state);
    let noteList = new NoteList();
    shared?.configureGeneration(state.compileData);
    if (generateClips) await generateClips(state.compileData, scoreOptions);
    else if (!liveOnly)
      noteList = await getBlueDataState(blueData).score.generateForCSDAsync(
        state.compileData,
        state.startTime,
        state.endTime,
        scoreOptions,
      );
    if (shared) {
      appendSharedAutomation(state, noteList);
      shared.captureEvents(noteList, state);
      noteList = new NoteList();
    }
    const inputs = prepareStandardCSDOrchestraInputs(state, noteList);
    const orc = await state.clonedArrangement.generateOrchestraAsync(
      state.compileData,
      state.clonedMixer,
      state.nchnls,
      inputs.parameterMap,
    );
    return assembleStandardCSDResult(state, inputs, noteList, orc);
  } catch (error) {
    generationError = error;
    throw error;
  } finally {
    cleanupStandardCSDState(state.compileData, logPrefix, generationError);
  }
}

/** Synchronously generates the CSD and runtime bindings for a Blue Live performance. */
export function toBlueLiveCSD(
  blueData: BlueData,
  session?: JavaScriptSession,
  emitMetering = false,
  layoutManifest?: AudioLayoutManifest | null,
): RenderCsdResult {
  return buildBlueLiveCSD(blueData, session, emitMetering, layoutManifest) as RenderCsdResult;
}

/** Generates a Blue Live CSD with asynchronous support for Java-backed orchestra generation. */
export async function toBlueLiveCSDAsync(
  blueData: BlueData,
  session?: JavaScriptSession,
  runtimeClient?: JavaRuntimeClientContract | null,
  emitMetering = false,
  layoutManifest?: AudioLayoutManifest | null,
): Promise<RenderCsdResult> {
  return buildBlueLiveCSD(blueData, session, emitMetering, layoutManifest, runtimeClient, true);
}

function buildBlueLiveCSD(
  blueData: BlueData,
  session?: JavaScriptSession,
  emitMetering = false,
  layoutManifest?: AudioLayoutManifest | null,
  runtimeClient?: JavaRuntimeClientContract | null,
  asynchronous = false,
): RenderCsdResult | Promise<RenderCsdResult> {
  const {
    arrangement: clonedArrangement,
    tables: clonedTables,
    mixer: clonedMixer,
    compileData,
  } = createRenderSnapshot(blueData, session, runtimeClient, layoutManifest);
  let generationError: unknown = null;
  let pending = false;
  const cleanup = () => {
    try {
      disposeJavaScriptCompileState(compileData);
    } catch (cleanupError) {
      if (generationError === null) {
        throw cleanupError;
      }
      console.warn(
        '[BlueData.toBlueLiveCSD] Failed to dispose JavaScript runtime state:',
        cleanupError,
      );
    }
  };

  try {
    const channelIdAssignments = assignChannelIds(blueData, clonedMixer);
    for (const [channel, id] of channelIdAssignments) {
      compileData.getChannelIdAssignments().set(channel, id);
    }
    compileData.setMixerEnabled(clonedMixer.isEnabled());
    const gateContext = buildBlueMixerGateContext(clonedMixer, 'live');
    const gateBindings = gateContext ? buildCompiledMixerGateBindings(gateContext) : undefined;

    const orchestraHeader = buildOrchestraHeader(blueData);
    const nchnls = getNchnls(blueData);
    configureCompileChannels(compileData, nchnls);
    const pannerBindings =
      clonedMixer.isEnabled() && compileData.isPanningEnabled() && nchnls === 2
        ? buildCompiledPannerBindings(clonedMixer)
        : undefined;

    let globalOrc = getBlueDataState(blueData).globalOrcSco.getGlobalOrc() || '';
    let globalSco = getBlueDataState(blueData).globalOrcSco.getGlobalSco() || '';

    const appendGlobalOrc = (section: string) => {
      if (!section) return;
      globalOrc += `\n${section}`;
    };

    if (clonedMixer.isEnabled()) {
      const mixerInits = clonedMixer.getInitStatements(channelIdAssignments, nchnls, emitMetering);
      if (mixerInits) {
        appendGlobalOrc(`${mixerInits}\n\n`);
      }
      if (gateContext && gateBindings) {
        const gateInits = buildMixerGateInitStatements(gateBindings);
        if (gateInits) {
          appendGlobalOrc(`${gateInits}\n\n`);
        }
      }
      if (pannerBindings) {
        const pannerInits = buildPannerInitStatements(blueData, pannerBindings, clonedMixer);
        if (pannerInits) {
          appendGlobalOrc(`${pannerInits}\n\n`);
        }
      }
    }

    const udos = new OpcodeList(getBlueDataState(blueData).opcodeList);
    clonedArrangement.generateUserDefinedOpcodes(udos);

    const parameters = getAllParameters(
      clonedArrangement,
      clonedMixer,
      compileData.isPanningEnabled(),
    );
    assignParameterNames(parameters);
    const stringChannels = collectStringChannels(blueData, clonedArrangement);
    compileData.registerExistingAutomationState(parameters, stringChannels);
    const stringInits = buildStringChannelInits(blueData, compileData.getStringChannels());
    const paramInits = buildParameterInits(
      blueData,
      compileData.getOriginalParameters(),
      'realtime',
      getBlueDataState(blueData).renderStartTime,
      false,
    );
    const runtimeInitStatements = [stringInits, paramInits]
      .filter((section) => section.length > 0)
      .join('\n');
    if (runtimeInitStatements) {
      appendGlobalOrc(`${runtimeInitStatements}\n`);
    }

    clonedArrangement.generateFTables(clonedTables);
    compileData.registerBlueX7CompiledBindings();

    const ftables = clonedTables.getAllTables();
    const parameterMap = buildParameterMap(blueData, clonedArrangement);
    const totalDur = 36000;

    const baseArrangementItems = clonedArrangement
      .getArrangement()
      .filter((ia) => ia.enabled && ia.instr);
    const baseInstrIds = baseArrangementItems
      .map((ia) => ia.arrangementId)
      .filter((id): id is string => Boolean(id));

    const midiInstrumentTargets = compileData.getCompiledMidiInstrumentTargets();

    const alwaysOnInstruments = collectAlwaysOnInstruments(
      blueData,
      clonedArrangement,
      clonedMixer,
      channelIdAssignments,
      parameterMap,
      compileData,
      nchnls,
    );

    let blueLiveSco = `${globalSco}\n`;
    for (const instrument of alwaysOnInstruments) {
      const sourceId = compileData.getInstrSourceId(instrument);
      if (sourceId && /^\d+$/.test(sourceId)) {
        const instrId = clonedArrangement.addInstrumentAtEnd(instrument);
        blueLiveSco += `i${instrId} 0 ${totalDur}\n`;
      } else {
        const alwaysOnId = `${sourceId ?? 'unknown'}_alwaysOn`;
        clonedArrangement.addInstrumentWithId(instrument, alwaysOnId, false);
        blueLiveSco += `i "${alwaysOnId}" 0 ${totalDur}\n`;
      }
    }

    let mixerEffectUDOs: string[] = [];
    let mixerInstruments = '';
    if (clonedMixer.isEnabled()) {
      const mixerOutput = generateMixerOrchestra(
        blueData,
        channelIdAssignments,
        nchnls,
        udos,
        compileData,
        clonedMixer,
        emitMetering,
        gateContext,
      );
      mixerEffectUDOs = mixerOutput.effectUDOs;
      mixerInstruments = mixerOutput.instrumentsText;
    }

    const arrangementGlobalOrc = clonedArrangement.generateGlobalOrc(compileData);
    const allUDOText: string[] = [];
    const masterUDOText = udos.toString().trim();
    if (masterUDOText.length > 0) {
      allUDOText.push(masterUDOText);
    }
    if (mixerEffectUDOs.length > 0) {
      allUDOText.push(...mixerEffectUDOs);
    }
    const udoText = allUDOText.length > 0 ? `${allUDOText.join('\n')}\n` : '';

    const finish = (orc: string): RenderCsdResult => {
      let blueLiveOrc = orc + mixerInstruments;
      blueLiveOrc += '\n\n' + createAllNotesOffInstrument(blueData, baseInstrIds);

      if (clonedMixer.isEnabled()) {
        blueLiveSco += `i "BlueMixer" 0 ${totalDur}\n`;
      }

      const projectInfo = buildProjectInfo(blueData);

      const csdText =
        projectInfo +
        '<CsoundSynthesizer>\n\n' +
        '<CsInstruments>\n' +
        orchestraHeader +
        '\n\n' +
        globalOrc +
        '\n\n' +
        arrangementGlobalOrc +
        '\n\n' +
        udoText +
        '\n\n' +
        blueLiveOrc +
        '\n\n</CsInstruments>\n\n' +
        '<CsScore>\n\n' +
        ftables +
        '\n\n' +
        blueLiveSco +
        'e ' +
        totalDur +
        '\n\n' +
        '</CsScore>\n\n' +
        '</CsoundSynthesizer>';

      return {
        csdText,
        parameters: compileData.getOriginalParameters(),
        stringChannels: compileData.getStringChannels(),
        midiInstrumentTargets,
        blueX7Bindings: compileData.getBlueX7Bindings(),
        meterBindingMap:
          emitMetering && clonedMixer.isEnabled()
            ? buildMeterBindingMap(clonedMixer, channelIdAssignments, nchnls)
            : undefined,
        mixerGateBindings: gateBindings ?? undefined,
        pannerBindings,
      };
    };
    if (asynchronous) {
      pending = true;
      return clonedArrangement
        .generateOrchestraAsync(compileData, clonedMixer, nchnls, parameterMap)
        .then(finish)
        .catch((error) => {
          generationError = error;
          throw error;
        })
        .finally(cleanup);
    }
    return finish(
      clonedArrangement.generateOrchestra(compileData, clonedMixer, nchnls, parameterMap),
    );
  } catch (error) {
    generationError = error;
    throw error;
  } finally {
    if (!pending) cleanup();
  }
}

function createAllNotesOffInstrument(blueData: BlueData, instrIds: string[]): string {
  const lines: string[] = [];
  lines.push('\tinstr blueAllNotesOff');
  lines.push('koff init 0');
  lines.push('if (koff == 0) then');

  for (let i = 0; i < instrIds.length; i++) {
    const id = instrIds[i] ?? '';
    const parts = id
      .split(',')
      .map((part) => part.trim())
      .filter((part) => part.length > 0);

    for (let j = 0; j < parts.length; j++) {
      const part = parts[j] ?? '';
      const numId = parseInt(part, 10);
      if (!isNaN(numId)) {
        lines.push(`turnoff2 ${numId}, 0, 1`);
      } else {
        lines.push(`insno${i}${j} nstrnum "${part}"`);
        lines.push(`turnoff2 insno${i}${j}, 0, 1`);
      }
    }
  }

  lines.push('koff = 1');
  lines.push('else');
  lines.push('turnoff');
  lines.push('endif');
  lines.push('');
  lines.push('\tendin');
  lines.push('');

  return lines.join('\n');
}

/**
 * Build the orchestra header (sr/ksmps/nchnls/0dbfs).
 */
