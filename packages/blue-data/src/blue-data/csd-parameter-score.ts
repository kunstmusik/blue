import type { BlueData } from '../blue-data';
import { CSOUND_MAX_OUTPUT_CHANNELS } from '../project-properties';
import { BLUE_VERSION } from '../blue-constants';
import { Arrangement } from '../arrangement';
import {
  blueMixerInLine,
  maskMixerComments,
  parseBlueMixerOut,
  parseOutputArguments,
} from './blue-mixer-out';
import {
  reserveLiveOrchestraSources,
  type LiveOrchestraCompileOptions,
} from './live-orchestra-plan';
import { Tables } from '../tables';
import { Note } from '../sound-objects/note';
import { NoteList } from '../sound-objects/note-list';
import { Mixer } from '../mixer/mixer';
import { Channel } from '../mixer/channel';
import { Send } from '../mixer/send';
import { Effect } from '../mixer/effect';
import {
  copyLiveMixerWidgetIdentities,
  type LiveMixerCompileOptions,
} from '../mixer/live-mixer-plan';
import { Parameter } from '../automation/parameter';
import { Instrument } from '../instruments/instrument';
import { GenericInstrument } from '../instruments/generic-instrument';
import { CompileData } from '../compile-data';
import { BSBCompilationUnit } from '../instruments/blue-synth-builder/bsb-compilation-unit';
import { setJavaScriptSession, type JavaScriptSession } from '../javascript-runtime';
import { setJavaRuntimeClient, type JavaRuntimeClientContract } from '../java-runtime';
import type { AudioLayoutManifest } from '../score/audio/audio-layout';
import { TrackLayerGroup } from '../score/track/track-layer-group';
import {
  appendParameterScoreJava,
  getParameterInstrumentTextJava,
} from '../automation/csd-parameter-automation';
import { getNotes } from '../utilities/score';
import { formatBlueNumber } from '../utilities/number-format';

/** Selects archival realtime export, ordinary realtime playback, or disk rendering. */
export type CsdRenderProfile = 'realtime' | 'realtime-playback' | 'disk';

export function buildOrchestraHeader(
  blueData: BlueData,
  profile: CsdRenderProfile = 'realtime',
): string {
  const props = blueData.getProjectProperties();
  const isDisk = profile === 'disk';
  const nchnls = getNchnls(blueData, profile);

  const lines: string[] = [];
  if (isDisk) {
    if (props.diskSampleRate) lines.push(`sr=${props.diskSampleRate}`);
    if (props.diskKsmps) lines.push(`ksmps=${props.diskKsmps}`);
  } else {
    if (props.sampleRate) lines.push(`sr=${props.sampleRate}`);
    if (props.ksmps) lines.push(`ksmps=${props.ksmps}`);
  }
  lines.push(`nchnls=${nchnls}`);
  if (isDisk) {
    if (props.diskUseZeroDbFS) lines.push(`0dbfs=${props.diskZeroDbFS}`);
  } else if (props.useZeroDbFS) {
    lines.push(`0dbfs=${props.zeroDbFS}`);
  }

  return lines.join('\n');
}

/**
 * Get the number of channels for real-time playback.
 */
export function getNchnls(blueData: BlueData, profile: CsdRenderProfile = 'realtime'): number {
  const props = blueData.getProjectProperties();
  const channels = profile === 'disk' ? props.diskChannels : props.channels;
  if (channels) {
    const n = parseInt(channels, 10);
    if (!isNaN(n)) return n;
  }
  return 2; // Default stereo
}

// Do not let parseInt's tolerance for malformed project text produce a
// different channel count in the startup CSD and the runtime contract.
export function readPlaybackLayout(data: BlueData) {
  const props = data.getProjectProperties();
  const channels = getNchnls(data);
  const requested = props.channels.trim() ? Number(props.channels) : channels;
  const ksmps = Number(props.ksmps);
  const validChannels =
    channels === requested && channels >= 1 && channels <= CSOUND_MAX_OUTPUT_CHANNELS;
  // Csound stores nspout (the number of interleaved samples per block) in int32_t.
  const validBlock =
    Number.isInteger(ksmps) && ksmps > 0 && ksmps * (validChannels ? channels : 1) <= 0x7fffffff;
  return { channels, ksmps, validChannels, validBlock };
}

export function getRenderWindow(
  blueData: BlueData,
  profile: CsdRenderProfile,
): { startTime: number; endTime: number } {
  if (profile === 'disk' && blueData.getProjectProperties().diskAlwaysRenderEntireProject) {
    return { startTime: 0, endTime: -1 };
  }

  return {
    startTime: blueData.getRenderStartTime(),
    endTime: blueData.getRenderEndTime(),
  };
}

/**
 * Assign channel IDs for mixer init statements.
 * Mirrors Java's assignChannelIds().
 */
export function assignChannelIds(
  blueData: BlueData,
  mixer: Mixer = blueData.getMixer(),
): Map<Channel, number> {
  const assignments = new Map<Channel, number>();
  let i = 0;

  // Source channels
  for (const channel of mixer.getAllSourceChannels()) {
    assignments.set(channel, i++);
  }

  // Sub channels
  for (const subChannel of mixer.getSubChannels()) {
    assignments.set(subChannel, i++);
  }

  assignments.set(mixer.getMaster(), i);

  return assignments;
}

/**
 * Build the score section with F-tables, globalSco, and generated score notes.
 */
export function buildScoreText(
  blueData: BlueData,
  ftables: string,
  globalSco: string,
  noteList: NoteList,
): string {
  const noteLines: string[] = [];

  // Generated notes
  if (noteList && noteList.length > 0) {
    for (let i = 0; i < noteList.length; i++) {
      noteLines.push(noteList.getNote(i).toScoreText());
    }
  }

  const scoreGlobalText = globalSco.trimEnd();

  const scoreNotesText = noteLines.length > 0 ? `${noteLines.join('\n')}\n` : '';

  return `${ftables}\n\n${scoreGlobalText}\n\n${scoreNotesText}e\n\n`;
}

export function buildRuntimeInitStatements(
  blueData: BlueData,
  parameters: Parameter[],
  stringChannels: Array<{ objectName: string; value: string; channelName: string }>,
  profile: CsdRenderProfile = 'realtime',
  renderStartTime: number = blueData.getRenderStartTime(),
): string {
  const stringInits = buildStringChannelInits(blueData, stringChannels, profile);
  const paramInits = buildParameterInits(blueData, parameters, profile, renderStartTime);

  return [stringInits, paramInits].filter((section) => section.length > 0).join('\n');
}

export function collectAlwaysOnInstruments(
  blueData: BlueData,
  arrangement: Arrangement,
  mixer: Mixer,
  channelIdAssignments: Map<Channel, number>,
  parameterMap: Map<Instrument, Parameter[]>,
  compileData: CompileData,
  nchnls: number,
): GenericInstrument[] {
  const alwaysOnInstruments: GenericInstrument[] = [];

  const sourceChannels = mixer.getAllSourceChannels();

  for (const ia of arrangement.getArrangement()) {
    if (!ia.enabled || !ia.instr) {
      continue;
    }

    const instr = ia.instr as any;
    let compiled = '';
    const instrParams = parameterMap.get(ia.instr);

    if (typeof instr.generateAlwaysOnInstrument === 'function') {
      compiled = instr.generateAlwaysOnInstrument(instrParams) ?? '';
    }

    if (!compiled && typeof instr.getAlwaysOnInstrumentText === 'function') {
      const alwaysOnText = instr.getAlwaysOnInstrumentText();
      if (!alwaysOnText) {
        continue;
      }

      const unit = new BSBCompilationUnit();
      if (typeof instr.getGraphicInterface === 'function') {
        instr.getGraphicInterface().collectReplacements(unit, instrParams);
      }
      compiled = unit.replaceBSBValues(alwaysOnText);
    }

    if (!compiled || compiled.trim().length === 0) {
      continue;
    }

    const sourceId = compileData.getInstrSourceId(ia.instr);
    const sourceChannel =
      (sourceId
        ? sourceChannels.find((channel) => channel.getAssociation() === sourceId)
        : undefined) ?? sourceChannels.find((channel) => channel.getName() === ia.arrangementId);
    const channelId = sourceChannel ? channelIdAssignments.get(sourceChannel) : undefined;

    if (
      mixer.isEnabled() &&
      channelId !== undefined &&
      (compiled.includes('blueMixerOut') || compiled.includes('blueMixerIn'))
    ) {
      const code = maskMixerComments(compiled).split('\n');
      compiled = compiled
        .split('\n')
        .map((line: string, index) => {
          const activeLine = code[index]!;
          const read = blueMixerInLine.exec(activeLine);
          const write = /^\s*blueMixerOut\b/.test(activeLine);
          if (!read && !write) return line;

          const start = activeLine.search(/\S/);
          const prefix = line.slice(0, start);
          const output = prefix.trim() ? [prefix] : [];
          if (read) {
            const { args } = parseOutputArguments(read[1]!);
            output.push(
              ...args
                .slice(0, nchnls)
                .map(
                  (variable, lane) =>
                    variable.trim() + ' = ' + Mixer.getChannelVar(channelId, lane),
                ),
            );
            const suffix = line.slice(read[0].length);
            if (suffix.trim()) output.push(suffix);
          } else {
            const call = parseBlueMixerOut(line.slice(start));
            if (/^".*"$/.test(call.args[0]?.trim() ?? '')) return line;
            output.push(
              ...call.args
                .slice(0, nchnls)
                .map((arg, lane) => Mixer.getChannelVar(channelId, lane) + ' = ' + arg),
            );
            if (call.comment) output.push(call.comment);
          }
          return output.join('\n');
        })
        .join('\n');
    }

    const alwaysOnInstrument = new GenericInstrument();
    alwaysOnInstrument.setText(compiled);
    compileData.addInstrSourceId(alwaysOnInstrument, ia.arrangementId);
    alwaysOnInstruments.push(alwaysOnInstrument);
  }

  return alwaysOnInstruments;
}

export function appendParameterAutomationNotes(
  blueData: BlueData,
  parameters: Parameter[],
  notes: NoteList,
  arrangement: Arrangement,
  renderStart: number,
  renderEnd: number,
): void {
  for (const param of parameters) {
    if (!param.isAutomationEnabled()) {
      continue;
    }

    const compilationVarName = param.getCompilationVarName();
    if (!compilationVarName) {
      continue;
    }

    const points = param.getPoints();
    if (points.length < 2) {
      continue;
    }

    const instr = new GenericInstrument();
    instr.setName(`Param: ${param.getName()}`);
    instr.setText(getParameterInstrumentTextJava(compilationVarName, param.getResolution()));

    const instrId = arrangement.addInstrumentAtEnd(instr);
    appendParameterScore(blueData, param, instrId, notes, renderStart, renderEnd);
  }
}

export function appendParameterScore(
  blueData: BlueData,
  param: Parameter,
  instrId: number,
  notes: NoteList,
  renderStart: number,
  renderEnd: number,
): void {
  const score = appendParameterScoreJava({
    parameter: param,
    instrumentId: instrId,
    renderStart,
    renderEnd,
  });
  for (const line of score.split('\n')) {
    if (line.length > 0) {
      addScoreNote(blueData, notes, line);
    }
  }
}

export function addScoreNote(blueData: BlueData, notes: NoteList, noteText: string): void {
  const note = Note.createNoteFromText(noteText);
  if (note) {
    notes.add(note);
  }
}

/** Pins the single generated mixer definition and indefinite startup note on the shared path. */
export function pinLiveOrchestraMixer(
  instruments: string,
  score: string,
  address: number,
): { instruments: string; score: string } {
  const declaration = /^(\s*instr[ \t]+)BlueMixer(?=[ \t]*;)/gm;
  const note = /^i[ \t]*"BlueMixer"[ \t]+0(?:\.0+)?[ \t]+-1(?:\.0+)?[ \t]*$/gm;
  if (
    [...instruments.matchAll(declaration)].length !== 1 ||
    [...score.matchAll(note)].length !== 1
  ) {
    throw new Error('Live Orchestra requires a single generated mixer and its startup note.');
  }
  return {
    instruments: instruments.replace(declaration, (_, prefix: string) => `${prefix}${address}`),
    score: score.replace(note, `i ${address} 0 -1`),
  };
}

/**
 * Build project info comments for the top of the CSD.
 * Mirrors Java's appendProjectInfo().
 */
export function buildProjectInfo(blueData: BlueData): string {
  const props = blueData.getProjectProperties();
  const notes = (props.notes || '').replace(/\n/g, '\n; ');

  return (
    ';\n' +
    `; "${props.title || ''}"\n` +
    `; by ${props.author || ''}\n` +
    ';\n' +
    `; ${notes}\n;\n` +
    `; Generated by blue ${BLUE_VERSION} (http://blue.kunstmusik.com)\n` +
    ';\n\n'
  );
}

export function createRenderSnapshot(
  blueData: BlueData,
  session?: JavaScriptSession,
  runtimeClient?: JavaRuntimeClientContract | null,
  layoutManifest?: AudioLayoutManifest | null,
  liveMixer?: LiveMixerCompileOptions,
  liveOrchestra?: LiveOrchestraCompileOptions,
): {
  arrangement: Arrangement;
  tables: Tables;
  mixer: Mixer;
  compileData: CompileData;
} {
  // The live mixer binds controls by parameter ID. Keep the same IDs on
  // instrument copies too, even when several synths share widget names.
  const mode = liveMixer ? 'history' : 'duplication';
  const arrangement = new Arrangement(blueData.getArrangement(), mode);
  const tables = new Tables(blueData.getTableSet());
  const sourceMixer = blueData.getMixer();
  const mixer = sourceMixer.deepCopy(mode) as Mixer;
  copyMixerRuntimeIdentities(sourceMixer, mixer, liveMixer);
  for (const channel of [
    ...mixer.getAllSourceChannels(),
    ...mixer.getSubChannels(),
    mixer.getMaster(),
  ]) {
    // Work with the same Post chain as XML round-trips, including Sends on
    // the in-memory compatibility chain.
    const legacy = channel.getEffectsChain();
    const post = channel.getPostEffects();
    if (legacy !== post && legacy.length) post.push(...legacy.splice(0));
    const level = channel.getLevelParameter();
    // Native route metadata uses exact -Infinity, while Csound and numeric
    // channel IPC require a finite literal. ampdb(-10000) is exactly zero.
    if (level.getFixedValue() === -Infinity) level.setFixedValue(-10000);
  }
  const compileData = new CompileData(arrangement, tables, false);
  const score = blueData.getScore();
  compileData.setPanningEnabled(mixer.isPanningEnabled());
  compileData.setPanLawDb(mixer.getPanLawDb());
  compileData.setPanOffCenterBoost(mixer.isPanOffCenterBoost());
  if (layoutManifest) {
    compileData.setAudioLayoutManifest(layoutManifest);
  }
  // A disabled authored instrument still owns its public ID. Allocate Track
  // IDs before pruning inactive assignments so shared and disk schedules agree.
  score.prepareTrackInstruments(compileData, mode);
  arrangement.clearUnusedInstrAssignments();
  if (liveOrchestra?.coldSources || liveOrchestra?.coldTrackSources) {
    const tracks = Array.from(score).flatMap((group) =>
      group instanceof TrackLayerGroup ? Array.from(group) : [],
    );
    const emptyTrackIds = tracks
      .filter((track) => track.getInstrument() === null)
      .map((track) => track.getUniqueId());
    // Removing a Track must not renumber the running orchestra. Replay only
    // existing reservations for absent startup Tracks, never allocate new ones.
    if (liveOrchestra.coldTrackSources && liveOrchestra.coldTrackSources !== true) {
      const current = new Set(tracks.map((track) => track.getUniqueId()));
      for (const id of liveOrchestra.startupTrackIds ?? []) {
        if (!current.has(id) && liveOrchestra.coldTrackSources.has(id)) emptyTrackIds.push(id);
      }
    }
    reserveLiveOrchestraSources(
      compileData,
      blueData.getArrangement().getArrangement(),
      liveOrchestra.coldSources,
      liveOrchestra.coldTrackSources,
      emptyTrackIds,
      mixer.isEnabled(),
    );
  }
  compileData.setHandleParametersAndChannels(true);

  if (session) {
    setJavaScriptSession(compileData, session);
  }

  if (runtimeClient) {
    setJavaRuntimeClient(compileData, runtimeClient);
  }

  return {
    arrangement,
    tables,
    mixer,
    compileData,
  };
}

/**
 * Route-gate catalogs need to bind back to canonical channels and sends
 * even when the render snapshot uses ordinary duplication copies.
 */
export function copyMixerRuntimeIdentities(
  source: Mixer,
  target: Mixer,
  liveMixer?: LiveMixerCompileOptions,
): void {
  const sourceChannels = [
    ...source.getAllSourceChannels(),
    ...source.getSubChannels(),
    source.getMaster(),
  ];
  const targetChannels = [
    ...target.getAllSourceChannels(),
    ...target.getSubChannels(),
    target.getMaster(),
  ];

  for (let index = 0; index < sourceChannels.length; index++) {
    const sourceChannel = sourceChannels[index];
    const targetChannel = targetChannels[index];
    if (!sourceChannel || !targetChannel) continue;
    targetChannel.setRuntimeIdentity(sourceChannel.getRuntimeIdentity());

    const sourceChains = [
      sourceChannel.getPreEffects(),
      sourceChannel.getPostEffects(),
      sourceChannel.getEffectsChain(),
    ];
    const targetChains = [
      targetChannel.getPreEffects(),
      targetChannel.getPostEffects(),
      targetChannel.getEffectsChain(),
    ];
    for (let chainIndex = 0; chainIndex < sourceChains.length; chainIndex++) {
      const sourceChain = sourceChains[chainIndex];
      const targetChain = targetChains[chainIndex];
      if (!sourceChain || !targetChain) continue;
      for (let itemIndex = 0; itemIndex < sourceChain.length; itemIndex++) {
        const sourceItem = sourceChain[itemIndex];
        const targetItem = targetChain[itemIndex];
        if (sourceItem instanceof Send && targetItem instanceof Send) {
          targetItem.setRuntimeIdentity(sourceItem.getRuntimeIdentity());
        } else if (liveMixer && sourceItem instanceof Effect && targetItem instanceof Effect) {
          targetItem.setRuntimeIdentity(
            liveMixer.effectIdentity?.(sourceItem) ?? sourceItem.getRuntimeIdentity(),
          );
          copyLiveMixerWidgetIdentities(sourceItem, targetItem, liveMixer.widgetIdentity);
        }
      }
    }
  }
}

export function createRenderEndInstrument(blueData: BlueData): GenericInstrument {
  const instr = new GenericInstrument();
  instr.setText('event "e", 0, 0, 0.1');
  return instr;
}

export function getNoteListDuration(blueData: BlueData, notes: NoteList): number {
  let max = 0;
  for (let i = 0; i < notes.length; i++) {
    const note = notes.getNote(i);
    const end = note.getStartTime() + note.getSubjectiveDuration();
    if (end > max) {
      max = end;
    }
  }
  return max;
}

export function getNoteListDurationFromText(blueData: BlueData, scoreText: string): number {
  return getNoteListDuration(blueData, getNotes(scoreText));
}

/**
 * Build parameter init statements for globalOrc.
 * Uses standard chnexport so blue-engine can drive native Csound channels
 * and mirror them into shared memory for external readers.
 *
 * Output:
 *   gk_blue_auto0 init 0.5
 *   gk_blue_auto0 chnexport "gk_blue_auto0", 3
 *   ...
 */
export function buildParameterInits(
  blueData: BlueData,
  parameters: Parameter[],
  profile: CsdRenderProfile = 'realtime',
  renderStartTime: number = blueData.getRenderStartTime(),
  useRenderStartValue: boolean = true,
): string {
  const lines: string[] = [];

  for (const param of parameters) {
    const varName = param.getCompilationVarName();
    if (!varName) continue;

    const initialVal =
      param.isAutomationEnabled() && useRenderStartValue
        ? param.getValue(renderStartTime)
        : param.getFixedValue();

    // Init statement
    lines.push(`${varName} init ${formatBlueNumber(initialVal)}`);

    if (profile !== 'disk') {
      // Standard Csound channel export for engine-side channel bridging
      lines.push(`${varName} chnexport "${varName}", 3`);
    }
  }

  return lines.join('\n');
}

/**
 * Collect all StringChannels from BSB instruments in the arrangement.
 * Mirrors Java's getStringChannels() method.
 */
export function collectStringChannels(
  blueData: BlueData,
  arrangement?: Arrangement,
): Array<{
  objectName: string;
  value: string;
  channelName: string;
}> {
  const channels: Array<{
    objectName: string;
    value: string;
    channelName: string;
  }> = [];
  let idx = 0;

  const arr = arrangement ?? blueData.getArrangement();

  for (const ia of arr.getArrangement()) {
    if (!ia.enabled || !ia.instr) continue;
    const instr = ia.instr as any;
    if (typeof instr.getStringChannels === 'function') {
      for (const sc of instr.getStringChannels()) {
        const channelName = `gS_blue_str${idx++}`;
        sc.channelName = channelName;
        channels.push({
          objectName: sc.objectName,
          value: sc.value,
          channelName,
        });
      }
    }
  }

  return channels;
}

/**
 * Build a per-instrument parameter map for BSB compilation.
 * Each instrument gets its own Parameter[] with compilationVarName set.
 * This is used by generateInstrument() to replace widget values with gk_blue_autoN.
 */
export function buildParameterMap(
  blueData: BlueData,
  arrangement?: Arrangement,
): Map<Instrument, Parameter[]> {
  const map = new Map<Instrument, Parameter[]>();
  const arr = arrangement ?? blueData.getArrangement();

  for (const ia of arr.getArrangement()) {
    if (!ia.enabled || !ia.instr) continue;
    const instr = ia.instr as any;
    if (typeof instr.getParameters === 'function') {
      const instrParams = instr.getParameters();
      if (instrParams && Array.isArray(instrParams) && instrParams.length > 0) {
        map.set(ia.instr, instrParams);
      }
    }
  }

  return map;
}

/**
 * Build string channel init statements for globalOrc.
 * Mirrors Java's handleParameters() string channel handling.
 *
 * Output:
 *   gS_blue_str0 = "/path/to/file.wav"
 *   gS_blue_str0 chnexport "gS_blue_str0", 3
 *   ...
 */
export function buildStringChannelInits(
  blueData: BlueData,
  channels: Array<{ objectName: string; value: string; channelName: string }>,
  profile: CsdRenderProfile = 'realtime',
): string {
  const lines: string[] = [];

  for (const sc of channels) {
    lines.push(`${sc.channelName} = "${sc.value}"`);
    if (profile !== 'disk') {
      lines.push(`${sc.channelName} chnexport "${sc.channelName}", 3`);
    }
  }

  return lines.join('\n');
}

/**
 * Generate the mixer's orchestra code: effect UDOs and the BlueMixer
 * instrument text.
 *
 * Output structure:
 *   opcode blueEffect0,aa,aa ; EffectName
 *   ...
 *   endop
 *
 *   instr BlueMixer
 *   ...
 *   endin
 */
export function appendFtgenTableNumbers(globalOrc: string, tables: Tables): void {
  const pattern = /ftgen\s+-?(\d+)/g;
  let match: RegExpExecArray | null;

  while ((match = pattern.exec(globalOrc)) !== null) {
    const ftgenNum = parseInt(match[1] ?? '0', 10);
    if (ftgenNum !== 0) {
      tables.addFtgenNumber(ftgenNum);
    }
  }
}
