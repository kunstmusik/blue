import {
  BlueData,
  BlueSynthBuilder,
  GenericInstrument,
  OpcodeDefinition,
  isMeterProfileKey,
  UDOStyle,
  convertToModern,
  convertToClassic,
  isValidPanLawDb,
  isValidStereoPanMode,
} from '@blue/data';

import type {
  MixerChannelEditableFields,
  ProjectDocumentPatch,
  ProjectDocumentPatchContext,
  ProjectUdoPatch,
} from './contract';
import {
  BLUE_LIVE_PATCH_PREPARATION_CLASS,
  MIDI_INPUT_PATCH_PREPARATION_CLASS,
  MIXER_CHANNEL_FIELD_PREPARATION_CLASS,
  MIXER_PATCH_PREPARATION_CLASS,
  ORCHESTRA_PATCH_PREPARATION_CLASS,
  PROJECT_UDO_PATCH_PREPARATION_CLASS,
  SCORE_PATCH_PREPARATION_CLASS,
  TRANSPORT_PATCH_FIELD_PREPARATION_CLASS,
} from './contract';
import {
  applyBlueLivePatch,
  applyClojureProjectPatch,
  applyMixerPatchToData,
  applyMidiInputPatch,
  applyProjectPropertiesPatch,
  reconcileMixerWithArrangement,
} from './patch-mixer-bluelive';
import {
  createInstrumentForType,
  createInstrumentFromSnapshot,
  applyInstrumentPatch,
  convertGenericToBsb,
} from './snapshot-mixer-orchestra';
import {
  applyScoreObjectPatch,
  applyMeterMapPatch,
  applyTempoMapPatch,
  scorePatchTouchesMixerAudioChannels,
  isNonEmptyScorePatch,
} from './patch-score';
import { applyClipsPatch, isClipsPatch } from './patch-clips';
import { snapshotToUdo } from './bsb-widgets';

export function applyProjectDocumentPatch(
  data: BlueData,
  patch: ProjectDocumentPatch,
  context?: ProjectDocumentPatchContext,
): boolean {
  const validation = validateProjectDocumentPatch(patch);
  if (!validation.valid) {
    throw new Error(
      validation.reason ??
        `Invalid project document patch: unexpected property key(s) [${validation.unexpectedKeys?.join(', ')}]`,
    );
  }

  let changed = patch.clips === undefined ? false : applyClipsPatch(data, patch.clips, context);

  if (patch.globalOrc !== undefined) {
    data.getGlobalOrcSco().setGlobalOrc(patch.globalOrc);
    changed = true;
  }

  if (patch.globalSco !== undefined) {
    data.getGlobalOrcSco().setGlobalSco(patch.globalSco);
    changed = true;
  }

  if (patch.tablesText !== undefined) {
    data.getTableSet().setTables(patch.tablesText);
    changed = true;
  }

  if (patch.scratchPad) {
    const scratchPad = data.getScratchPadData();
    if (
      patch.scratchPad.text !== undefined &&
      scratchPad.getScratchText() !== patch.scratchPad.text
    ) {
      scratchPad.setScratchText(patch.scratchPad.text);
      changed = true;
    }
    if (
      patch.scratchPad.wordWrapEnabled !== undefined &&
      scratchPad.isWordWrapEnabled() !== patch.scratchPad.wordWrapEnabled
    ) {
      scratchPad.setWordWrapEnabled(patch.scratchPad.wordWrapEnabled);
      changed = true;
    }
  }

  if (patch.projectUdo) {
    changed = applyProjectUdoPatch(data, patch.projectUdo) || changed;
  }

  if (patch.projectProperties) {
    changed =
      applyProjectPropertiesPatch(data.getProjectProperties(), patch.projectProperties) || changed;
  }

  if (patch.clojureProject) {
    changed = applyClojureProjectPatch(data, patch.clojureProject) || changed;
  }

  if (patch.orchestra) {
    const arrangement = data.getArrangement();
    const orchestraPatch = patch.orchestra;

    switch (orchestraPatch.type) {
      case 'addInstrument':
        arrangement.addInstrument(
          createInstrumentForType(orchestraPatch.instrumentType),
          undefined,
        );
        changed = true;
        break;
      case 'removeAssignment':
        changed = arrangement.removeInstrumentById(orchestraPatch.assignmentId) !== null || changed;
        break;
      case 'duplicateAssignment': {
        const current = arrangement.getInstrumentById(orchestraPatch.sourceAssignmentId);
        if (current) {
          arrangement.addInstrument(current.deepCopy(), undefined);
          changed = true;
        }
        break;
      }
      case 'pasteInstrument': {
        const instrument = createInstrumentFromSnapshot(orchestraPatch.instrument);
        const insertAfterIndex = orchestraPatch.insertAfterAssignmentId
          ? arrangement
              .getArrangement()
              .findIndex(
                (assignment) => assignment.arrangementId === orchestraPatch.insertAfterAssignmentId,
              )
          : -1;
        if (insertAfterIndex >= 0) {
          arrangement.addInstrumentAtIndex(instrument, insertAfterIndex + 1);
        } else {
          arrangement.addInstrument(instrument, undefined);
        }
        changed = true;
        break;
      }
      case 'updateAssignment': {
        const oldId = orchestraPatch.assignmentId;
        const newId = orchestraPatch.nextAssignmentId?.trim();
        const assignmentChanged = arrangement.updateAssignment(oldId, {
          enabled: orchestraPatch.enabled,
          nextArrangementId: newId,
        });
        if (newId !== undefined && (newId === '' || newId !== oldId)) {
          if (!assignmentChanged) {
            if (newId === '') throw new Error('The instrument ID must not be blank.');
            if (arrangement.getInstrumentById(newId)) {
              throw new Error(`Instrument ID '${newId}' is already assigned.`);
            }
            throw new Error(`Instrument ID '${oldId}' no longer exists.`);
          }
          const channel = data
            .getMixer()
            .getAllSourceChannels()
            .find((ch) => ch.getAssociation().trim() === oldId);
          if (channel) {
            channel.setAssociation(newId);
            channel.setName(newId);
          }
        }
        changed = assignmentChanged || changed;
        break;
      }
      case 'replaceInstrument':
        changed =
          arrangement.replaceInstrument(
            orchestraPatch.assignmentId,
            createInstrumentForType(orchestraPatch.instrumentType),
          ) || changed;
        break;
      case 'convertGenericToBsb': {
        const current = arrangement.getInstrumentById(orchestraPatch.assignmentId);
        if (current instanceof GenericInstrument) {
          changed =
            arrangement.replaceInstrument(
              orchestraPatch.assignmentId,
              convertGenericToBsb(current),
            ) || changed;
        }
        break;
      }
      case 'updateInstrument': {
        const instrument = arrangement.getInstrumentById(orchestraPatch.assignmentId);
        if (orchestraPatch.patch.bsbInterface && !(instrument instanceof BlueSynthBuilder)) {
          throw new Error(
            `BSB instrument '${orchestraPatch.assignmentId}' no longer exists; edit rejected`,
          );
        }
        if (instrument) {
          changed = applyInstrumentPatch(instrument, orchestraPatch.patch) || changed;
        }
        break;
      }
      case 'updateInstrumentComment': {
        const instrument = arrangement.getInstrumentById(orchestraPatch.assignmentId);
        if (instrument && instrument.getComment() !== orchestraPatch.comment) {
          instrument.setComment(orchestraPatch.comment);
          changed = true;
        }
        break;
      }
    }
  }

  if (patch.mixer) {
    changed = applyMixerPatchToData(data, patch.mixer) || changed;
  }

  if (patch.transport) {
    if (
      patch.transport.renderStartTime !== undefined &&
      data.getRenderStartTime() !== patch.transport.renderStartTime
    ) {
      data.setRenderStartTime(patch.transport.renderStartTime);
      changed = true;
    }

    if (
      patch.transport.renderEndTime !== undefined &&
      data.getRenderEndTime() !== patch.transport.renderEndTime
    ) {
      data.setRenderEndTime(patch.transport.renderEndTime);
      changed = true;
    }

    if (
      patch.transport.loopRendering !== undefined &&
      data.isLoopRendering() !== patch.transport.loopRendering
    ) {
      data.setLoopRendering(patch.transport.loopRendering);
      changed = true;
    }

    if (patch.transport.tempoMap?.enabled !== undefined) {
      data.getScore().getTimeContext().getTempoMap().setEnabled(patch.transport.tempoMap.enabled);
      changed = true;
    }

    if (patch.transport.tempoMap?.visible !== undefined) {
      data.getScore().getTimeContext().getTempoMap().setVisible(patch.transport.tempoMap.visible);
      changed = true;
    }

    if (patch.transport.tempoMapPatch) {
      changed = applyTempoMapPatch(data, patch.transport.tempoMapPatch) || changed;
    }

    if (patch.transport.meterMapPatch) {
      changed = applyMeterMapPatch(data, patch.transport.meterMapPatch) || changed;
    }
  }

  if (patch.blueLive) {
    changed = applyBlueLivePatch(data, patch.blueLive) || changed;
  }

  if (patch.midiInput) {
    changed = applyMidiInputPatch(data, patch.midiInput) || changed;
  }

  if (patch.score) {
    changed = applyScoreObjectPatch(data, patch.score, context) || changed;
  }

  if (
    patch.orchestra ||
    patch.mixer ||
    (patch.score && scorePatchTouchesMixerAudioChannels(patch.score))
  ) {
    changed = reconcileMixerWithArrangement(data) || changed;
  }

  return changed;
}

function applyProjectUdoPatch(data: BlueData, patch: ProjectUdoPatch): boolean {
  const opcodeList = data.getOpcodeList();

  switch (patch.type) {
    case 'add': {
      const udo = patch.definition ? snapshotToUdo(patch.definition) : new OpcodeDefinition();
      const index = patch.index ?? opcodeList.size();
      opcodeList.addOpcodeAt(index, udo);
      return true;
    }
    case 'remove': {
      return opcodeList.removeOpcodeAt(patch.index);
    }
    case 'update': {
      const existing = opcodeList.getOpcode(patch.index);
      if (!existing) return false;
      if (patch.patch.name !== undefined) existing.setName(patch.patch.name);
      if (patch.patch.style !== undefined) existing.setStyle(patch.patch.style as UDOStyle);
      if (patch.patch.outTypes !== undefined) existing.setOutTypes(patch.patch.outTypes);
      if (patch.patch.inTypes !== undefined) existing.setInTypes(patch.patch.inTypes);
      if (patch.patch.inputArguments !== undefined)
        existing.setInputArguments(patch.patch.inputArguments);
      if (patch.patch.code !== undefined) existing.setCode(patch.patch.code);
      if (patch.patch.comments !== undefined) existing.setComments(patch.patch.comments);
      return true;
    }
    case 'reorder': {
      return opcodeList.moveOpcode(patch.from, patch.to);
    }
    case 'convertStyle': {
      const udo = opcodeList.getOpcode(patch.index);
      if (!udo) return false;
      if (patch.style === 'MODERN') {
        convertToModern(udo);
      } else {
        convertToClassic(udo);
      }
      return true;
    }
  }
}

export const KNOWN_PROJECT_DOCUMENT_PATCH_KEYS = [
  'globalOrc',
  'globalSco',
  'tablesText',
  'scratchPad',
  'projectUdo',
  'projectProperties',
  'clojureProject',
  'orchestra',
  'transport',
  'mixer',
  'score',
  'clips',
  'blueLive',
  'midiInput',
] as const;

export type KnownProjectDocumentPatchKey = (typeof KNOWN_PROJECT_DOCUMENT_PATCH_KEYS)[number];

export function validateProjectDocumentPatch(patch: ProjectDocumentPatch): {
  valid: boolean;
  unexpectedKeys?: string[];
  reason?: string;
} {
  const keys = Object.keys(patch);
  const unexpectedKeys = keys.filter(
    (key) => !KNOWN_PROJECT_DOCUMENT_PATCH_KEYS.includes(key as KnownProjectDocumentPatchKey),
  );
  if (unexpectedKeys.length > 0) {
    return { valid: false, unexpectedKeys };
  }

  if (patch.clips !== undefined && !isClipsPatch(patch.clips)) {
    return { valid: false, reason: 'Invalid Clips command, fields, or target.' };
  }

  if (patch.score?.type === 'setSubjectiveDurationToObjective') {
    const durations = patch.score.resolvedObjectiveDurationsBeats;
    if (
      durations !== undefined &&
      (durations.length !== patch.score.targets.length ||
        durations.some(
          (duration) =>
            duration !== null &&
            (typeof duration !== 'number' || !Number.isFinite(duration) || duration <= 0),
        ))
    ) {
      return {
        valid: false,
        reason: 'Resolved objective durations must be positive finite beats aligned with targets',
      };
    }
  }

  const clojureEntries = patch.clojureProject?.libraryEntries;
  if (Array.isArray(clojureEntries)) {
    const entryIds = clojureEntries.map((entry) =>
      typeof entry?.entryId === 'string' ? entry.entryId.trim() : '',
    );
    if (
      entryIds.some((entryId, index) => entryId.length > 0 && entryIds.indexOf(entryId) !== index)
    ) {
      return {
        valid: false,
        reason: 'Clojure library entry IDs must be unique',
      };
    }
  }

  if (patch.mixer?.type === 'setMeterProfile') {
    if (!isMeterProfileKey(patch.mixer.value)) {
      return {
        valid: false,
        reason: `Invalid meter profile key: ${String(patch.mixer.value)}`,
      };
    }
  }

  if (patch.mixer?.type === 'updateMixerPanning') {
    if (typeof patch.mixer.panningEnabled !== 'boolean') {
      return {
        valid: false,
        reason: 'Mixer panningEnabled must be a boolean',
      };
    }
  }

  if (patch.mixer?.type === 'updateMixerPanLaw') {
    if (!isValidPanLawDb(patch.mixer.panLawDb)) {
      return {
        valid: false,
        reason: `Mixer panLawDb must be one of 0, -3, -4.5, -6, got ${String(patch.mixer.panLawDb)}`,
      };
    }
  }

  if (patch.mixer?.type === 'updateMixerPanBoost') {
    if (typeof patch.mixer.panOffCenterBoost !== 'boolean') {
      return {
        valid: false,
        reason: 'Mixer panOffCenterBoost must be a boolean',
      };
    }
  }

  const routing = patch.mixer;
  if (routing && 'chain' in routing && routing.chain !== 'pre' && routing.chain !== 'post') {
    return { valid: false, reason: 'The mixer chain must be Pre or Post.' };
  }
  if (
    routing?.type === 'moveChainEntryAcrossChains' &&
    ((routing.fromChain !== 'pre' && routing.fromChain !== 'post') ||
      (routing.toChain !== 'pre' && routing.toChain !== 'post'))
  ) {
    return {
      valid: false,
      reason: 'The mixer move source and destination chains must be Pre or Post.',
    };
  }
  if (routing?.type === 'addSend' || routing?.type === 'updateSend') {
    const fields = routing.type === 'addSend' ? routing : routing.patch;
    const level = fields.level;
    if (
      level !== undefined &&
      (typeof level !== 'number' || !Number.isFinite(level) || level < 0 || level > 1)
    ) {
      return { valid: false, reason: 'Send amount must be a finite number between 0 and 1' };
    }
    if (
      (routing.type === 'addSend' || fields.sendChannel !== undefined) &&
      (typeof fields.sendChannel !== 'string' || !fields.sendChannel.trim())
    ) {
      return { valid: false, reason: 'Send destination must be a nonempty name' };
    }
    if (
      routing.type === 'updateSend' &&
      routing.patch.enabled !== undefined &&
      typeof routing.patch.enabled !== 'boolean'
    ) {
      return { valid: false, reason: 'Send enabled must be a boolean' };
    }
  }
  if (
    routing?.type === 'addSubChannel' &&
    routing.name !== undefined &&
    (typeof routing.name !== 'string' || !routing.name.trim())
  ) {
    return { valid: false, reason: 'Subchannel name must be nonempty' };
  }
  if (routing?.type === 'pasteChainEntries') {
    if (routing.payload?.sourceKind !== 'project' || !Array.isArray(routing.payload.entries))
      return { valid: false, reason: 'Invalid mixer clipboard payload.' };
    if (
      routing.payload.entries.some((entry) => {
        if (!entry) return true;
        if (entry.kind === 'effect') return typeof entry.effectXml !== 'string' || !entry.effectXml;
        if (entry.kind !== 'send') return true;
        return (
          typeof entry.level !== 'number' ||
          !Number.isFinite(entry.level) ||
          entry.level < 0 ||
          entry.level > 1 ||
          typeof entry.enabled !== 'boolean' ||
          typeof entry.sendChannel !== 'string' ||
          !entry.sendChannel.trim() ||
          (entry.sendXml !== undefined && typeof entry.sendXml !== 'string') ||
          (entry.targetChannelId !== undefined &&
            (typeof entry.targetChannelId !== 'string' || !entry.targetChannelId.trim()))
        );
      })
    ) {
      return {
        valid: false,
        reason:
          'Clipboard effects require XML. Clipboard Sends require a valid destination, amount and enabled state.',
      };
    }
  }
  if (routing?.type === 'updateChannel') {
    const { name, outChannel } = routing.patch;
    if (name !== undefined && (typeof name !== 'string' || !name.trim())) {
      return { valid: false, reason: 'Channel name must be nonempty' };
    }
    if (outChannel !== undefined && (typeof outChannel !== 'string' || !outChannel.trim())) {
      return { valid: false, reason: 'Output destination must be a nonempty name' };
    }
  }

  if (patch.mixer?.type === 'updateChannel') {
    if (patch.mixer.patch.pan !== undefined) {
      const pan = patch.mixer.patch.pan;
      if (typeof pan !== 'number' || !Number.isFinite(pan) || pan < 0 || pan > 1) {
        return {
          valid: false,
          reason: `Mixer channel pan must be a finite number between 0 and 1, got ${String(pan)}`,
        };
      }
    }
    if (patch.mixer.patch.stereoPanMode !== undefined) {
      if (!isValidStereoPanMode(patch.mixer.patch.stereoPanMode)) {
        return {
          valid: false,
          reason: `Mixer channel stereoPanMode must be balance, stereoPan, or dualPan, got ${String(patch.mixer.patch.stereoPanMode)}`,
        };
      }
    }
    if (patch.mixer.patch.panWidth !== undefined) {
      const width = patch.mixer.patch.panWidth;
      if (typeof width !== 'number' || !Number.isFinite(width) || width < 0 || width > 1) {
        return {
          valid: false,
          reason: `Mixer channel panWidth must be a finite number between 0 and 1, got ${String(width)}`,
        };
      }
    }
    if (patch.mixer.patch.dualPanLeft !== undefined) {
      const left = patch.mixer.patch.dualPanLeft;
      if (typeof left !== 'number' || !Number.isFinite(left) || left < 0 || left > 1) {
        return {
          valid: false,
          reason: `Mixer channel dualPanLeft must be a finite number between 0 and 1, got ${String(left)}`,
        };
      }
    }
    if (patch.mixer.patch.dualPanRight !== undefined) {
      const right = patch.mixer.patch.dualPanRight;
      if (typeof right !== 'number' || !Number.isFinite(right) || right < 0 || right > 1) {
        return {
          valid: false,
          reason: `Mixer channel dualPanRight must be a finite number between 0 and 1, got ${String(right)}`,
        };
      }
    }
  }

  return { valid: true };
}

function isEmptyValidatedProjectDocumentPatch(patch: ProjectDocumentPatch): boolean {
  const hasProjectProperties =
    patch.projectProperties !== undefined && Object.keys(patch.projectProperties).length > 0;
  // A supplied replacement list is a candidate edit even when empty: removing
  // the final Clojure dependency must reach the applier's canonical no-op
  // detection instead of being classified away as an empty patch.
  const hasClojureProject = patch.clojureProject !== undefined;
  const hasTransport = patch.transport !== undefined && Object.keys(patch.transport).length > 0;
  const hasOrchestra = patch.orchestra !== undefined && Object.keys(patch.orchestra).length > 0;
  const hasProjectUdo = patch.projectUdo !== undefined && Object.keys(patch.projectUdo).length > 0;
  const hasBlueLive = patch.blueLive !== undefined && Object.keys(patch.blueLive).length > 0;
  const hasMidiInput = patch.midiInput !== undefined;
  const hasScratchPad = patch.scratchPad !== undefined && Object.keys(patch.scratchPad).length > 0;
  const hasMixer = patch.mixer !== undefined;
  const hasScore = patch.score !== undefined && isNonEmptyScorePatch(patch.score);

  return (
    patch.globalOrc === undefined &&
    patch.globalSco === undefined &&
    patch.tablesText === undefined &&
    !hasProjectProperties &&
    !hasClojureProject &&
    !hasTransport &&
    !hasOrchestra &&
    !hasProjectUdo &&
    patch.clips === undefined &&
    !hasBlueLive &&
    !hasMidiInput &&
    !hasScratchPad &&
    !hasMixer &&
    !hasScore
  );
}

export function isEmptyProjectDocumentPatch(patch: ProjectDocumentPatch): boolean {
  const validation = validateProjectDocumentPatch(patch);
  if (!validation.valid) {
    return false;
  }
  return isEmptyValidatedProjectDocumentPatch(patch);
}

export function isScalarProjectDocumentPatch(patch: ProjectDocumentPatch): boolean {
  const validation = validateProjectDocumentPatch(patch);
  return (
    validation.valid &&
    !isEmptyValidatedProjectDocumentPatch(patch) &&
    isScalarValidatedProjectDocumentPatch(patch)
  );
}

function isScalarValidatedProjectDocumentPatch(patch: ProjectDocumentPatch): boolean {
  if (patch.clips !== undefined) return false;
  if (patch.score !== undefined && SCORE_PATCH_PREPARATION_CLASS[patch.score.type] !== 'scalar') {
    return false;
  }
  if (
    patch.orchestra !== undefined &&
    ORCHESTRA_PATCH_PREPARATION_CLASS[patch.orchestra.type] !== 'scalar'
  ) {
    return false;
  }
  if (
    patch.blueLive !== undefined &&
    BLUE_LIVE_PATCH_PREPARATION_CLASS[patch.blueLive.type] !== 'scalar'
  ) {
    return false;
  }
  if (
    patch.midiInput !== undefined &&
    MIDI_INPUT_PATCH_PREPARATION_CLASS[patch.midiInput.type] !== 'scalar'
  ) {
    return false;
  }
  if (patch.clojureProject !== undefined) return false;
  if (
    patch.projectUdo !== undefined &&
    PROJECT_UDO_PATCH_PREPARATION_CLASS[patch.projectUdo.type] !== 'scalar'
  ) {
    return false;
  }

  if (patch.transport !== undefined) {
    for (const key of Object.keys(patch.transport) as Array<
      keyof NonNullable<ProjectDocumentPatch['transport']>
    >) {
      if (TRANSPORT_PATCH_FIELD_PREPARATION_CLASS[key] !== 'scalar') return false;
    }
  }

  if (patch.mixer !== undefined) {
    const m = patch.mixer;
    if (MIXER_PATCH_PREPARATION_CLASS[m.type] !== 'scalar') return false;
    if (m.type === 'updateChannel') {
      for (const key of Object.keys(m.patch) as Array<keyof MixerChannelEditableFields>) {
        if (MIXER_CHANNEL_FIELD_PREPARATION_CLASS[key] !== 'scalar') return false;
      }
    }
  }

  return true;
}

export function classifyProjectDocumentPatch(
  patch: ProjectDocumentPatch,
): 'empty' | 'scalar' | 'structural' | 'invalid' {
  const validation = validateProjectDocumentPatch(patch);
  if (!validation.valid) return 'invalid';
  if (isEmptyValidatedProjectDocumentPatch(patch)) return 'empty';
  if (isScalarValidatedProjectDocumentPatch(patch)) return 'scalar';
  return 'structural';
}
