import { LiveMachinePlacementError } from '../../shared/project-editor/machine-live-eligibility';
import type { ProjectMutationRoot } from '../project-history-graph';
import { assertTuningDependencies } from '../tuning-scale-dependencies';
import { randomUUID } from 'node:crypto';
import type {
  BlueData,
  Channel,
  Instrument,
  Mixer,
  OpcodeList,
  SoundObject,
  TrackItem,
  XmlDiagnostic,
} from '@blue/data';
import {
  AudioClip,
  assertClipItem,
  readResourceXml,
  XmlLoadError,
  BlueSynthBuilder,
  Effect,
  FrozenSoundObject,
  GenericInstrument,
  Instance,
  JavaScriptInstrument,
  LiveObject,
  OpcodeDefinition,
  PatternsLayerGroup,
  PolyObject,
  PythonInstrument,
  Machine,
  TrackLayerGroup,
  TimeBase,
  TimeDuration,
  TimePosition,
  UDOStyle,
  copyEffectForProject,
  copyClipItem,
  copyInstrumentForProject,
  copySoundObjectForProject,
  copyUdoForProject,
  createSharedSoundObjectInstance,
  createClipId,
  isLiveSoundObjectEligible,
  getTrackPlacementForSoundObject,
} from '@blue/data';
import {
  applyProjectDocumentPatch,
  getMixerChannelSnapshotId,
  getMixerEntrySnapshotId,
  resolveScoreInsertionLocation,
  resolveTimelineTargetWithSelectionId,
} from '../../shared/project-editor';
import { matchesExpectedClipCell } from '../../shared/project-editor/patch-clips';
import { resolveTrackRef } from '../../shared/project-editor/patch-score-objects';
import { getAvailableNumericArrangementId } from '../../shared/unified-library';
import { assertLiveSoundObjectReplacement } from '../../shared/project-editor/machine-live-eligibility';
import { UnifiedLibraryRepositoryClient } from './repository-client';
import type { RepositoryNode } from './repository';
import type {
  InsertionTargetSnapshot,
  LibraryClipBinAddress,
  LibraryExactTransferTarget,
  LibraryInsertionMode,
  LibraryItemKey,
  LibraryItemPreview,
  LibrarySearchResult,
  LibraryType,
  ProjectItemLocator,
  ProjectUdoLocator,
  ProjectMutationReceipt,
  ScoreTimelineSoundObjectRequest,
  TrackInstrumentClipboardRequest,
  BlueLiveSoundObjectClipboardRequest,
} from '../../shared/unified-library';

function collectAllMixerChannels(mixer: Mixer): Channel[] {
  return [
    mixer.getMaster(),
    ...mixer.getChannels(),
    ...mixer.getSubChannels(),
    ...mixer.getChannelListGroups().flatMap((group) => Array.from(group)),
  ];
}

function getProjectEffect(
  data: BlueData,
  locator: Extract<ProjectItemLocator, { kind: 'effect' }>,
) {
  const channel = collectAllMixerChannels(data.getMixer()).find(
    (candidate) => getMixerChannelSnapshotId(candidate) === locator.channelId,
  );
  const chain = locator.chain === 'pre' ? channel?.getPreEffects() : channel?.getPostEffects();
  return chain?.find(
    (candidate): candidate is Effect =>
      candidate instanceof Effect && getMixerEntrySnapshotId(candidate) === locator.entryId,
  );
}

export interface ActiveLibraryProject {
  readonly data: BlueData;
  readonly sessionId: number;
  /** Monotonic revision of the committed project, when provided by the session. */
  readonly revision?: number;
  readonly commit?: (label?: string, clipsOnly?: boolean) => number | Promise<number>;
  readonly relocateClipMedia?: (item: TrackItem) => void;
}

export type ActiveLibraryProjectProvider = (options?: {
  readonly mutable: true;
  readonly rootFields: readonly ProjectMutationRoot[];
}) => ActiveLibraryProject | null;

function projectItemMutationRoots(locator: ProjectItemLocator): readonly ProjectMutationRoot[] {
  switch (locator.kind) {
    case 'instrument':
      return ['arrangement', 'mixer'];
    case 'effect':
      return ['mixer'];
    case 'udo':
      return opcodeOwnerRoots(locator);
    case 'soundObject':
      return ['score', 'sObjLib', 'liveData', 'clips'];
  }
}

function opcodeOwnerRoots(owner: {
  readonly instrumentAssignmentId?: string;
  readonly track?: unknown;
}): readonly ProjectMutationRoot[] {
  if (owner.track) return ['score', 'sObjLib'];
  if (owner.instrumentAssignmentId) return ['arrangement'];
  return ['opcodeList'];
}

function insertionMutationRoots(target: InsertionTargetSnapshot): readonly ProjectMutationRoot[] {
  switch (target.destinationKind) {
    case 'trackInstrument':
      return ['score', 'sObjLib'];
    case 'scoreBsbSound':
      return ['score', 'sObjLib', 'mixer'];
    case 'blueLive':
      return ['liveData', 'sObjLib'];
    case 'clipsBin':
      return ['clips', 'sObjLib'];
    case 'projectSoundObjectLibrary':
      return ['sObjLib'];
  }
  switch (target.libraryType) {
    case 'instrument':
      return ['arrangement', 'mixer'];
    case 'udo':
      return opcodeOwnerRoots(target);
    case 'effect':
      return ['mixer'];
    case 'soundObject':
      return ['score', 'sObjLib', 'mixer'];
  }
}

function clipsBinTargetError(project: ActiveLibraryProject, address: LibraryClipBinAddress) {
  const { sceneId, track, expected } = address;
  const clips = project.data.getClips();
  if (!clips.getScene(sceneId)) return 'The destination scene no longer exists.';
  if (
    !resolveTrackRef(project.data.getScore(), track, {
      projectSessionId: project.sessionId,
      projectRevision: project.revision ?? 0,
    })
  )
    return 'The destination Track is missing, ambiguous or has changed.';
  if (!matchesExpectedClipCell(clips.getCell(sceneId, track.rootGroupId, track.trackId), expected))
    return 'The destination bin changed. Choose it again.';
  return null;
}

function findSharedInstanceUses(data: BlueData, libraryId: string) {
  const library = data.getSoundObjectLibrary();
  const definition = library.getObjectById(libraryId);
  const uses: { instance: Instance; location: string; remove?: () => void }[] = [];
  const visited = new Set<SoundObject>();
  const visit = (
    object: SoundObject | AudioClip | null,
    location: string,
    remove?: () => void,
    protectedOwner = false,
    clearClip?: () => void,
  ): void => {
    if (object instanceof Instance) {
      if (
        object.getLibraryId() === libraryId ||
        (definition && object.getSoundObject() === definition)
      ) {
        uses.push({
          instance: object,
          location,
          remove: clearClip ?? (protectedOwner ? undefined : remove),
        });
      }
      return;
    }
    if (!object || object instanceof AudioClip || visited.has(object)) return;
    visited.add(object);
    if (object instanceof PolyObject) {
      object.forEach((layer, index) =>
        visitLayer(layer, `${location}/layer-${index}`, protectedOwner, clearClip),
      );
    } else if (object instanceof FrozenSoundObject) {
      visit(object.getFrozenSoundObject(), `${location}/frozen-source`, undefined, true, clearClip);
    }
  };
  const visitLayer = (
    items: (SoundObject | AudioClip)[],
    location: string,
    protectedOwner = false,
    clearClip?: () => void,
  ): void => {
    items.forEach((item, index) =>
      visit(
        item,
        `${location}/object-${index}`,
        () => items.splice(index, 1),
        protectedOwner,
        clearClip,
      ),
    );
  };

  data.getScore().forEach((group, index) => {
    const location = `score/group-${index}`;
    if (group instanceof PolyObject) visit(group, location);
    if (group instanceof TrackLayerGroup) {
      group.forEach((track, index) => visitLayer(track, `${location}/layer-${index}`));
    }
    if (group instanceof PatternsLayerGroup) {
      group.forEach((layer, index) =>
        visit(layer.getSoundObject(), `${location}/layer-${index}/source`, undefined, true),
      );
    }
  });
  const bins = data.getLiveData().getLiveObjectBins();
  for (let column = 0; column < bins.getColumnCount(); column++) {
    for (let row = 0; row < bins.getRowCount(); row++) {
      const object = bins.getLiveObject(column, row);
      if (object) {
        visit(object.getSoundObject(), `blueLive/column-${column}/row-${row}`, () =>
          bins.setLiveObject(column, row, null),
        );
      }
    }
  }
  for (const entry of library.getEntries()) {
    if (entry.libraryId !== libraryId)
      visit(entry.object, `library/${entry.libraryId}`, undefined, true);
  }
  const clips = data.getClips();
  for (const scene of clips.scenes) {
    for (const cell of scene.cells) {
      if (cell.kind !== 'clip') continue;
      // A dependent inside a clip invalidates the whole cell, including a frozen original.
      visit(cell.item, `clips/${scene.id}/${cell.groupId}/${cell.trackId}`, undefined, false, () =>
        clips.clearCell(scene.id, cell.groupId, cell.trackId),
      );
    }
  }
  return uses;
}

export interface ProjectInsertionInput {
  readonly key: LibraryItemKey;
  readonly payloadXml?: string;
  readonly target: InsertionTargetSnapshot;
  readonly mode: LibraryInsertionMode;
  readonly fromClipboard?: boolean;
}

export interface ProjectLibraryEditorSource {
  readonly key: LibraryItemKey;
  readonly displayName: string;
  readonly objectType: string;
  readonly breadcrumb: readonly string[];
  readonly revision: string;
  readonly payloadXml: string;
}

export interface TimelineSoundObjectSource {
  readonly displayName: string;
  readonly objectType: string;
  readonly payloadXml: string;
}

export interface TrackInstrumentSource {
  readonly displayName: string;
  readonly objectType: string;
  readonly payloadXml: string;
}

function hashText(value: string): string {
  let hash = 0x811c9dc5;
  for (const byte of new TextEncoder().encode(value)) {
    hash ^= byte;
    hash = Math.imul(hash, 0x01000193) >>> 0;
  }
  return hash.toString(16).padStart(8, '0');
}

function supportStatus(objectType: string): 'supported' | 'unsupported' {
  return objectType.length > 0 ? 'supported' : 'unsupported';
}

function udoStyle(opcode: OpcodeDefinition): 'CLASSIC' | 'MODERN' {
  return opcode.getStyle() === UDOStyle.MODERN ? 'MODERN' : 'CLASSIC';
}

function getInstrumentOpcodeList(data: BlueData, assignmentId: string): OpcodeList | null {
  const instrument = data.getArrangement().getInstrumentById(assignmentId);
  return getOpcodeListFromInstrument(instrument);
}

function getOpcodeListFromInstrument(instrument: Instrument | null | undefined): OpcodeList | null {
  if (
    instrument instanceof GenericInstrument ||
    instrument instanceof JavaScriptInstrument ||
    instrument instanceof PythonInstrument ||
    instrument instanceof BlueSynthBuilder
  ) {
    return instrument.getOpcodeList();
  }
  return null;
}

function getTrackOpcodeList(
  data: BlueData,
  trackRef: { readonly rootGroupId: string; readonly trackId: string },
): OpcodeList | null {
  const group = data
    .getScore()
    .find(
      (candidate): candidate is TrackLayerGroup =>
        candidate instanceof TrackLayerGroup && candidate.getUniqueId() === trackRef.rootGroupId,
    );
  const track = group?.find((candidate) => candidate.getUniqueId() === trackRef.trackId);
  return getOpcodeListFromInstrument(track?.getInstrument() ?? null);
}

function getOpcodeListForOwner(
  data: BlueData,
  owner: {
    readonly instrumentAssignmentId?: string;
    readonly track?: { readonly rootGroupId: string; readonly trackId: string };
  },
): OpcodeList | null {
  if (owner.track) return getTrackOpcodeList(data, owner.track);
  if (owner.instrumentAssignmentId) {
    return getInstrumentOpcodeList(data, owner.instrumentAssignmentId);
  }
  return data.getOpcodeList();
}

function getOpcodeListForLocator(data: BlueData, locator: ProjectUdoLocator): OpcodeList | null {
  return getOpcodeListForOwner(data, locator);
}

function getListedOpcodeIndex(locator: ProjectUdoLocator): number {
  const match = /(?:^|:)udo:(\d+)$/.exec(locator.sessionObjectId);
  return match ? Number(match[1]) : -1;
}

function findOpcodeIndex(opcodeList: OpcodeList, locator: ProjectUdoLocator): number {
  return opcodeList
    .getOpcodes()
    .findIndex(
      (opcode) =>
        opcode.getName() === locator.persistedFingerprint.opcodeName &&
        hashText(opcode.saveAsXML().toXml()) === locator.persistedFingerprint.canonicalHash,
    );
}

function unavailable(reason: string) {
  return { state: 'unavailable' as const, reason };
}

function withProjectRevision<T>(
  project: ActiveLibraryProject,
  label: string,
  fallbackRevision: number,
  createReceipt: (projectRevision: number) => T,
  clipsOnly?: boolean,
): T | Promise<T> {
  const committedRevision = clipsOnly
    ? project.commit?.(label, clipsOnly)
    : project.commit?.(label);
  if (
    typeof committedRevision === 'object' &&
    committedRevision !== null &&
    typeof committedRevision.then === 'function'
  ) {
    return Promise.resolve(committedRevision as Promise<number>).then(createReceipt);
  }
  return createReceipt(
    typeof committedRevision === 'number' ? committedRevision : fallbackRevision,
  );
}

export class UnifiedLibraryProjectAdapter {
  private readonly deleteConfirmations = new Map<
    string,
    { key: string; revision: number; expiresAt: number }
  >();

  private readonly effectBrowseRevisions = new WeakMap<
    Effect,
    { project: BlueData; sessionId: number; revision: number; hash: string }
  >();

  private readEffectRevision(project: ActiveLibraryProject, effect: Effect, singleItem: boolean) {
    const { data, sessionId, revision } = project;
    // Editor reads and save preflight always hash the live payload.
    if (singleItem || revision === undefined) return hashText(effect.saveAsXML().toXml());
    const cached = this.effectBrowseRevisions.get(effect);
    if (
      cached?.project === data &&
      cached.sessionId === sessionId &&
      cached.revision === revision
    ) {
      return cached.hash;
    }
    const hash = hashText(effect.saveAsXML().toXml());
    this.effectBrowseRevisions.set(effect, { project: data, sessionId, revision, hash });
    return hash;
  }

  constructor(private readonly getActiveProject: ActiveLibraryProjectProvider) {}

  getProjectSessionId(): number | null {
    return this.getActiveProject()?.sessionId ?? null;
  }

  getProjectRevision(): number | null {
    return this.getActiveProject()?.revision ?? null;
  }

  getTimelineSoundObjectSource(
    request: ScoreTimelineSoundObjectRequest,
  ): TimelineSoundObjectSource {
    const { soundObject } = this.resolveTimelineSoundObject(request);
    const portable = soundObject instanceof Instance ? soundObject.getSoundObject() : soundObject;
    if (!portable) throw new Error('The selected shared SoundObject is unavailable.');
    return {
      displayName: portable.getName(),
      objectType: portable.constructor.name,
      payloadXml: portable.saveAsXML().toXml(),
    };
  }

  getBlueLiveSoundObjectSource(
    request: BlueLiveSoundObjectClipboardRequest,
  ): TimelineSoundObjectSource {
    const project = this.getActiveProject();
    if (!project || project.sessionId !== request.projectSessionId) {
      throw new Error('The active project changed before Copy.');
    }
    if ((project.revision ?? 0) !== request.projectRevision) {
      throw new Error('The Blue Live object changed before Copy.');
    }
    const soundObject = project.data
      .getLiveData()
      .getLiveObjectBins()
      .getLiveObjectByUniqueId(request.liveObjectId)
      ?.getSoundObject();
    if (!soundObject) throw new Error('The Blue Live SoundObject is unavailable.');
    return {
      displayName: soundObject.getName(),
      objectType: soundObject.constructor.name,
      payloadXml: soundObject.saveAsXML().toXml(),
    };
  }

  getTrackInstrumentSource(request: TrackInstrumentClipboardRequest): TrackInstrumentSource {
    const project = this.getActiveProject();
    if (!project || project.sessionId !== request.projectSessionId) {
      throw new Error('The source project changed.');
    }
    if ((project.revision ?? 0) !== request.projectRevision) {
      throw new Error('The selected Track instrument changed. Copy it again.');
    }
    const group = project.data
      .getScore()
      .find(
        (candidate): candidate is TrackLayerGroup =>
          candidate instanceof TrackLayerGroup && candidate.getUniqueId() === request.rootGroupId,
      );
    const instrument = group
      ?.find((track) => track.getUniqueId() === request.trackId)
      ?.getInstrument();
    if (!instrument) throw new Error('The selected Track instrument is no longer available.');
    return {
      displayName: instrument.getName(),
      objectType: instrument.constructor.name,
      payloadXml: instrument.saveAsXML().toXml(),
    };
  }

  addTimelineSoundObjectToProjectLibrary(
    request: ScoreTimelineSoundObjectRequest,
  ): ProjectMutationReceipt {
    const { project, soundObject, layer, objectIndex } = this.resolveTimelineSoundObject(
      request,
      true,
    );
    if (soundObject instanceof Instance) {
      throw new Error('This timeline item is already linked to Project SoundObjects.');
    }

    const definition = copySoundObjectForProject(soundObject);
    const duration = definition.getSubjectiveDuration();
    if (
      duration.getTimeBase() !== TimeBase.BEATS &&
      (duration.getTimeBase() === TimeBase.BBT ||
        duration.getTimeBase() === TimeBase.BBST ||
        duration.getTimeBase() === TimeBase.BBF)
    ) {
      definition.setSubjectiveDuration(
        TimeDuration.beats(duration.toBeats(project.data.getScore().getTimeContext())),
      );
    }

    const libraryId = project.data.getSoundObjectLibrary().addObject(definition);
    const instance = createSharedSoundObjectInstance(definition, libraryId);
    instance.setStartTime(definition.getStartTime());
    instance.setSubjectiveDuration(definition.getSubjectiveDuration());
    layer[objectIndex] = instance;

    return withProjectRevision(
      project,
      'Insert Shared Sound Object',
      (project.revision ?? 0) + 1,
      (projectRevision) => ({
        projectSessionId: project.sessionId,
        projectRevision,
        libraryType: 'soundObject',
        insertedIdentity: libraryId,
        message: `${definition.getName()} was added to Project SoundObjects.`,
      }),
    ) as ProjectMutationReceipt;
  }

  validateTransferTarget(
    target: LibraryExactTransferTarget,
    libraryType: LibraryType,
  ): string | null {
    const project = this.getActiveProject();
    if (!project || project.sessionId !== target.projectSessionId)
      return 'The destination project changed.';
    if ((project.revision ?? 0) !== target.projectRevision)
      return 'The destination changed. Choose it again.';
    const expectedType =
      target.kind === 'orchestra' || target.kind === 'trackInstrument'
        ? 'instrument'
        : target.kind === 'scoreBsbSound'
          ? 'instrument'
          : target.kind === 'projectUdo'
            ? 'udo'
            : target.kind === 'effectChain'
              ? 'effect'
              : 'soundObject';
    if (libraryType !== expectedType) return 'This item type cannot be placed at that destination.';

    if (target.kind === 'orchestra') {
      const assignmentIds = project.data
        .getArrangement()
        .getArrangement()
        .map((assignment) => assignment.arrangementId);
      return getAvailableNumericArrangementId(assignmentIds, target.insertIndex) === null
        ? 'No unused numeric instrument ID is available at that Orchestra position.'
        : null;
    }
    if (target.kind === 'trackInstrument') {
      const group = project.data
        .getScore()
        .find(
          (candidate): candidate is TrackLayerGroup =>
            candidate instanceof TrackLayerGroup &&
            candidate.getUniqueId() === target.track.rootGroupId,
        );
      return group?.some((track) => track.getUniqueId() === target.track.trackId)
        ? null
        : 'The Track instrument destination changed.';
    }
    if (target.kind === 'blueLive') {
      const bins = project.data.getLiveData().getLiveObjectBins();
      const { column, row, expectedLiveObjectId, expectedColumns, expectedRows } = target.liveCell;
      if (
        (expectedColumns !== undefined && bins.getColumnCount() !== expectedColumns) ||
        (expectedRows !== undefined && bins.getRowCount() !== expectedRows) ||
        column >= bins.getColumnCount() ||
        row >= bins.getRowCount()
      ) {
        return 'The Blue Live cell changed.';
      }
      const currentId = bins.getLiveObject(column, row)?.getUniqueId() ?? null;
      return currentId === expectedLiveObjectId ? null : 'The Blue Live cell changed.';
    }
    if (target.kind === 'clipsBin') return clipsBinTargetError(project, target);
    if (target.kind === 'projectUdo') {
      const opcodeList = getOpcodeListForOwner(project.data, target);
      if (!opcodeList) return 'The Instrument UDO destination changed.';
      return Number.isInteger(target.insertIndex) &&
        target.insertIndex >= 0 &&
        target.insertIndex <= opcodeList.size()
        ? null
        : 'The UDO insertion position changed.';
    }
    if (target.kind === 'projectSoundObjectLibrary') return null;
    if (target.kind === 'effectChain') {
      const channels = collectAllMixerChannels(project.data.getMixer()).filter(
        (candidate) => getMixerChannelSnapshotId(candidate) === target.channelId,
      );
      if (channels.length !== 1) return 'The mixer channel changed.';
      const channel = channels[0]!;
      const chain = target.chain === 'pre' ? channel.getPreEffects() : channel.getPostEffects();
      if (chain.map((entry) => getMixerEntrySnapshotId(entry)).join(':') !== target.chainRevision)
        return 'The Effect chain changed.';
      return Number.isInteger(target.insertIndex) &&
        target.insertIndex >= 0 &&
        target.insertIndex <= chain.length
        ? null
        : 'The Effect insertion position changed.';
    }

    if (target.timeContextRevision !== String(target.projectRevision))
      return 'The Score time context changed.';
    if (!Number.isFinite(target.location.startTime) || target.location.startTime < 0)
      return 'The Score time position is invalid.';
    return resolveScoreInsertionLocation(project.data, target.location)
      ? null
      : 'The Score path or layer changed.';
  }

  list(libraryType: LibraryType): LibrarySearchResult[] {
    const project = this.getActiveProject();
    if (!project) return [];
    return this.listWithProject(project, libraryType);
  }

  private listWithProject(
    project: ActiveLibraryProject,
    libraryType: LibraryType,
    only?: ProjectItemLocator,
  ): LibrarySearchResult[] {
    if (only && only.kind !== libraryType) return [];
    if (libraryType === 'instrument') {
      return project.data
        .getArrangement()
        .getArrangement()
        .filter(
          (assignment) =>
            only?.kind !== 'instrument' || only.assignmentId === assignment.arrangementId,
        )
        .map((assignment) => {
          const objectType = assignment.instr?.constructor.name ?? '';
          return {
            key: {
              scope: 'projectOwned',
              libraryType: 'instrument',
              projectSessionId: project.sessionId,
              locator: { kind: 'instrument', assignmentId: assignment.arrangementId },
            },
            parentId: null,
            libraryType: 'instrument',
            scope: 'projectOwned',
            displayName: assignment.instr?.getName() || `Instrument ${assignment.arrangementId}`,
            breadcrumb: ['Project Orchestra'],
            supportStatus: supportStatus(objectType),
            objectType: objectType || 'Unknown Instrument',
            revision: hashText(assignment.instr?.saveAsXML().toXml() ?? assignment.arrangementId),
          };
        });
    }

    if (libraryType === 'udo') {
      const createResult = (
        opcode: OpcodeDefinition,
        index: number,
        instrumentAssignmentId?: string,
        instrumentName?: string,
        track?: {
          readonly rootGroupId: string;
          readonly trackId: string;
          readonly trackName: string;
        },
      ): LibrarySearchResult => {
        const canonicalHash = hashText(opcode.saveAsXML().toXml());
        const style = udoStyle(opcode);
        return {
          key: {
            scope: 'projectOwned',
            libraryType: 'udo',
            projectSessionId: project.sessionId,
            locator: {
              kind: 'udo',
              ...(instrumentAssignmentId ? { instrumentAssignmentId } : {}),
              ...(track
                ? { track: { rootGroupId: track.rootGroupId, trackId: track.trackId } }
                : {}),
              sessionObjectId: track
                ? `track:${track.rootGroupId}:${track.trackId}:udo:${index}`
                : instrumentAssignmentId
                  ? `instrument:${instrumentAssignmentId}:udo:${index}`
                  : `udo:${index}`,
              persistedFingerprint: {
                canonicalHash,
                opcodeName: opcode.getName(),
                style,
              },
            },
          },
          parentId: null,
          libraryType: 'udo',
          scope: 'projectOwned',
          displayName: opcode.getName(),
          breadcrumb: track
            ? ['Tracks', track.trackName || track.trackId, 'UDOs']
            : instrumentAssignmentId
              ? [
                  'Project Orchestra',
                  `${instrumentAssignmentId} ${instrumentName ?? 'Instrument'}`,
                  'UDOs',
                ]
              : ['Project UDOs'],
          supportStatus: 'supported',
          objectType: 'blue.udo.UserDefinedOpcode',
          revision: canonicalHash,
        };
      };
      if (only?.kind === 'udo') {
        const index = getListedOpcodeIndex(only);
        const opcode = getOpcodeListForLocator(project.data, only)?.getOpcode(index);
        if (!opcode) return [];
        const assignment = only.instrumentAssignmentId
          ? project.data.getArrangement().getInstrumentById(only.instrumentAssignmentId)
          : null;
        const track = only.track;
        const group =
          track &&
          project.data
            .getScore()
            .find(
              (candidate): candidate is TrackLayerGroup =>
                candidate instanceof TrackLayerGroup &&
                candidate.getUniqueId() === track.rootGroupId,
            );
        const trackName = group
          ?.find((candidate) => candidate.getUniqueId() === track?.trackId)
          ?.getName();
        return [
          createResult(
            opcode,
            index,
            only.instrumentAssignmentId,
            assignment?.getName(),
            track ? { ...track, trackName: trackName ?? '' } : undefined,
          ),
        ];
      }
      const projectUdos = project.data
        .getOpcodeList()
        .getOpcodes()
        .map((opcode, index) => createResult(opcode, index));
      const instrumentUdos = project.data
        .getArrangement()
        .getArrangement()
        .flatMap((assignment) => {
          const opcodeList = getInstrumentOpcodeList(project.data, assignment.arrangementId);
          if (!opcodeList) return [];
          return opcodeList
            .getOpcodes()
            .map((opcode, index) =>
              createResult(opcode, index, assignment.arrangementId, assignment.instr?.getName()),
            );
        });
      const trackUdos = project.data.getScore().flatMap((group) => {
        if (!(group instanceof TrackLayerGroup)) return [];
        return group.flatMap((track) => {
          const opcodeList = getOpcodeListFromInstrument(track.getInstrument());
          if (!opcodeList) return [];
          return opcodeList.getOpcodes().map((opcode, index) =>
            createResult(opcode, index, undefined, undefined, {
              rootGroupId: group.getUniqueId(),
              trackId: track.getUniqueId(),
              trackName: track.getName(),
            }),
          );
        });
      });
      return [...projectUdos, ...instrumentUdos, ...trackUdos];
    }

    if (libraryType === 'effect') {
      const channels = collectAllMixerChannels(project.data.getMixer());
      return channels.flatMap((channel) => {
        const channelId = getMixerChannelSnapshotId(channel);
        if (only?.kind === 'effect' && channelId !== only.channelId) return [];
        const channelName = channel.getName();
        return (['pre', 'post'] as const).flatMap((chain) =>
          only?.kind === 'effect' && chain !== only.chain
            ? []
            : (chain === 'pre' ? channel.getPreEffects() : channel.getPostEffects())
                .filter((entry): entry is Effect => entry instanceof Effect)
                .filter(
                  (entry) =>
                    only?.kind !== 'effect' || getMixerEntrySnapshotId(entry) === only.entryId,
                )
                .map((entry) => ({
                  key: {
                    scope: 'projectOwned' as const,
                    libraryType: 'effect' as const,
                    projectSessionId: project.sessionId,
                    locator: {
                      kind: 'effect' as const,
                      channelId,
                      chain,
                      entryId: getMixerEntrySnapshotId(entry),
                    },
                  },
                  parentId: null,
                  libraryType: 'effect' as const,
                  scope: 'projectOwned' as const,
                  displayName: entry.getName() || 'Unnamed Effect',
                  breadcrumb: [channelName, chain === 'pre' ? 'Pre Effects' : 'Post Effects'],
                  supportStatus: 'supported' as const,
                  objectType: 'Effect',
                  revision: this.readEffectRevision(project, entry, only !== undefined),
                })),
        );
      });
    }

    const library = project.data.getSoundObjectLibrary();
    const entries =
      only?.kind === 'soundObject'
        ? [{ libraryId: only.libraryId, object: library.getObjectById(only.libraryId) }]
        : library.getEntries();
    return entries.flatMap(({ libraryId, object }) => {
      if (!object) return [];
      const fingerprint = library.createFingerprint(object);
      return {
        key: {
          scope: 'projectShared',
          libraryType: 'soundObject',
          projectSessionId: project.sessionId,
          locator: { kind: 'soundObject', libraryId, persistedFingerprint: fingerprint },
        },
        parentId: null,
        libraryType: 'soundObject',
        scope: 'projectShared',
        displayName: object.getName(),
        breadcrumb: ['Project Library', 'SoundObjects'],
        supportStatus: 'supported',
        objectType: fingerprint.objectType,
        revision: fingerprint.canonicalHash,
      };
    });
  }

  search(query: string, typeFilter: LibraryType | 'all'): LibrarySearchResult[] {
    const normalized = query.normalize('NFKC').toLocaleLowerCase().trim();
    if (!normalized) return [];
    const project = this.getActiveProject();
    if (!project) return [];
    const types: readonly LibraryType[] =
      typeFilter === 'all' ? ['instrument', 'udo', 'soundObject', 'effect'] : [typeFilter];
    return types
      .flatMap((type) => this.listWithProject(project, type))
      .filter((item) => item.displayName.normalize('NFKC').toLocaleLowerCase().includes(normalized))
      .sort(
        (left, right) =>
          left.libraryType.localeCompare(right.libraryType) ||
          left.displayName.localeCompare(right.displayName) ||
          JSON.stringify(left.key).localeCompare(JSON.stringify(right.key)),
      );
  }

  preview(key: LibraryItemKey): LibraryItemPreview | null {
    if (key.scope === 'user') return null;
    const project = this.getActiveProject();
    if (!project || project.sessionId !== key.projectSessionId) return null;
    const entry = this.listWithProject(project, key.libraryType, key.locator).find(
      (candidate) => JSON.stringify(candidate.key) === JSON.stringify(key),
    );
    if (!entry) return null;

    if (key.locator.kind === 'instrument') {
      const assignmentId = key.locator.assignmentId;
      const assignment = project.data
        .getArrangement()
        .getArrangement()
        .find((candidate) => candidate.arrangementId === assignmentId);
      if (!assignment?.instr) return null;
      const comment = assignment.instr.getComment();
      return this.createPreview(entry, {
        assignmentId: { state: 'available', value: assignment.arrangementId },
        comment: comment ? { state: 'available', value: comment } : unavailable('Not provided'),
      });
    }
    if (key.locator.kind === 'udo') {
      const opcodeList = getOpcodeListForLocator(project.data, key.locator);
      const opcode = opcodeList?.getOpcode(getListedOpcodeIndex(key.locator));
      if (!opcode) return null;
      return this.createPreview(entry, {
        style: { state: 'available', value: udoStyle(opcode) },
        inputs: { state: 'available', value: opcode.getInTypes() || opcode.getInputArguments() },
        outputs: { state: 'available', value: opcode.getOutTypes() },
        comments: opcode.getComments()
          ? { state: 'available', value: opcode.getComments() }
          : unavailable('Not provided'),
      });
    }
    if (key.locator.kind === 'effect') {
      const effect = getProjectEffect(project.data, key.locator);
      if (!effect) return null;
      return this.createPreview(entry, {
        inputs: { state: 'available', value: effect.getNumIns() },
        outputs: { state: 'available', value: effect.getNumOuts() },
        comments: effect.getComments()
          ? { state: 'available', value: effect.getComments() }
          : unavailable('Not provided'),
      });
    }
    const object =
      project.data.getSoundObjectLibrary().getObjectById(key.locator.libraryId) ??
      project.data
        .getSoundObjectLibrary()
        .findUniqueByFingerprint(key.locator.persistedFingerprint);
    if (!object) return null;
    return this.createPreview(entry, {
      objectType: { state: 'available', value: object.constructor.name },
      duration: { state: 'available', value: object.getSubjectiveDuration().getValue() },
    });
  }

  private getEditorEntry(key: LibraryItemKey) {
    if (key.scope === 'user') return null;
    const project = this.getActiveProject();
    if (!project || project.sessionId !== key.projectSessionId) return null;
    const entry = this.listWithProject(project, key.libraryType, key.locator).find((candidate) => {
      if (
        key.locator.kind === 'soundObject' &&
        candidate.key.scope !== 'user' &&
        candidate.key.locator.kind === 'soundObject'
      ) {
        return candidate.key.locator.libraryId === key.locator.libraryId;
      }
      return JSON.stringify(candidate.key) === JSON.stringify(key);
    });
    return entry ? { project, entry } : null;
  }

  getEditorSource(key: LibraryItemKey): ProjectLibraryEditorSource | null {
    const selected = this.getEditorEntry(key);
    if (!selected || key.scope === 'user') return null;
    const {
      project: { data },
      entry,
    } = selected;
    const locator = key.locator;
    let value: Instrument | OpcodeDefinition | Effect | SoundObject | null | undefined;
    switch (locator.kind) {
      case 'instrument':
        value = data.getArrangement().getInstrumentById(locator.assignmentId);
        break;
      case 'udo':
        value = getOpcodeListForLocator(data, locator)?.getOpcode(getListedOpcodeIndex(locator));
        break;
      case 'effect':
        value = getProjectEffect(data, locator);
        break;
      case 'soundObject':
        value = data.getSoundObjectLibrary().getObjectById(locator.libraryId);
        break;
    }
    if (!value) return null;
    return {
      key,
      displayName: value instanceof Effect ? value.getName() || 'Unnamed Effect' : value.getName(),
      objectType: value.constructor.name,
      breadcrumb: entry.breadcrumb,
      revision: String(entry.revision),
      payloadXml: value.saveAsXML().toXml(),
    };
  }

  saveEditorSource(
    key: LibraryItemKey,
    expectedRevision: string,
    payloadXml: string,
  ): ProjectLibraryEditorSource | null {
    if (key.scope === 'user') throw new Error('Project editor requires a project key');
    const selection = this.getEditorEntry(key);
    if (!selection) return null;
    const { entry: current } = selection;
    if (String(current.revision) !== expectedRevision) throw new Error('Project editor conflict');
    const report = readResourceXml(key.libraryType, payloadXml, {
      kind: 'library',
      label: current.displayName,
    });
    if (!report.ok) throw new XmlLoadError(report.diagnostics);
    const project = this.getActiveProject({
      mutable: true,
      rootFields: projectItemMutationRoots(key.locator),
    });
    if (!project || project.sessionId !== key.projectSessionId) return null;
    const accepted = report.value;
    let changed = false;
    if (key.locator.kind === 'instrument') {
      const value = accepted as Instrument;
      if (!value) throw new Error('Unsupported Instrument payload');
      changed = project.data.getArrangement().replaceInstrument(key.locator.assignmentId, value);
    } else if (key.locator.kind === 'udo') {
      const locator = key.locator;
      const opcodeList = getOpcodeListForLocator(project.data, locator);
      const index = getListedOpcodeIndex(locator);
      changed = opcodeList?.replaceOpcodeAt(index, accepted as OpcodeDefinition) ?? false;
    } else if (key.locator.kind === 'effect') {
      const value = accepted as Effect;
      changed = applyProjectDocumentPatch(project.data, {
        mixer: {
          type: 'updateEffect',
          channelId: key.locator.channelId,
          chain: key.locator.chain,
          entryId: key.locator.entryId,
          patch: { effectXml: value.saveAsXML().toXml() },
        },
      });
    } else {
      const value = accepted as SoundObject;
      if (!value) throw new Error('Unsupported SoundObject payload');
      const uses = findSharedInstanceUses(project.data, key.locator.libraryId);
      const previous = project.data.getSoundObjectLibrary().getObjectById(key.locator.libraryId);
      if (previous) {
        assertLiveSoundObjectReplacement(project.data, previous, value);
        for (const scene of project.data.getClips().scenes) {
          for (const cell of scene.cells) {
            if (cell.kind === 'clip') {
              assertClipItem(project.data, cell.item, { previous, next: value });
            }
          }
        }
      }
      changed = project.data
        .getSoundObjectLibrary()
        .replaceObjectById(key.locator.libraryId, value);
      if (changed) {
        for (const { instance } of uses) {
          instance.setSoundObject(value);
          instance.setLibraryId(key.locator.libraryId);
        }
      }
    }
    if (!changed) return null;
    const displayName =
      key.locator.kind === 'instrument'
        ? (project.data.getArrangement().getInstrumentById(key.locator.assignmentId)?.getName() ??
          current.displayName)
        : key.locator.kind === 'udo'
          ? (accepted as OpcodeDefinition).getName()
          : key.locator.kind === 'effect'
            ? (accepted as Effect).getName()
            : (project.data
                .getSoundObjectLibrary()
                .getObjectById(key.locator.libraryId)
                ?.getName() ?? current.displayName);
    const nextKey: LibraryItemKey =
      key.locator.kind === 'udo'
        ? {
            ...key,
            locator: {
              ...key.locator,
              persistedFingerprint: {
                ...key.locator.persistedFingerprint,
                canonicalHash: hashText(payloadXml),
                opcodeName: displayName,
              },
            },
          }
        : key;
    const savedSource: ProjectLibraryEditorSource = {
      key: nextKey,
      displayName,
      objectType: key.locator.kind === 'udo' ? 'OpcodeDefinition' : current.objectType,
      breadcrumb: current.breadcrumb,
      revision: hashText(payloadXml),
      payloadXml,
    };
    return withProjectRevision(
      project,
      'Update Project Item from Library',
      (project.revision ?? 0) + 1,
      (revision) => (revision === project.revision ? this.getEditorSource(key) : savedSource),
    ) as ProjectLibraryEditorSource | null;
  }

  createContextTarget(
    libraryType: LibraryType,
    label: string,
    details: Partial<InsertionTargetSnapshot> = {},
  ): InsertionTargetSnapshot | null {
    const project = this.getActiveProject();
    if (!project) return null;
    const currentRevision = String(project.revision ?? 0);
    const requestedRevision =
      details.targetRevision === 'current'
        ? currentRevision
        : (details.targetRevision ?? currentRevision);
    const valid = requestedRevision === currentRevision;
    return {
      libraryType,
      projectSessionId: project.sessionId,
      label,
      valid,
      ...(valid ? {} : { invalidReason: 'The destination changed. Choose it again.' }),
      ...details,
      targetRevision: requestedRevision,
    };
  }

  applyInsertion(input: ProjectInsertionInput): ProjectMutationReceipt {
    const project = this.requireCurrentTarget(input.target, input.key.libraryType);
    const source = this.resolveInsertionSource(project, input);
    const insertedIdentity = this.insertResolvedSource(project, input, source);
    const clipsOnly = input.target.destinationKind === 'clipsBin';
    let label = 'Insert Library Item';
    if (input.key.libraryType === 'effect') {
      label = input.fromClipboard ? 'Paste Mixer Effect' : 'Add Mixer Effect';
    } else if (clipsOnly) {
      label =
        input.mode === 'sharedInstance'
          ? 'Link Project SoundObject to Clips'
          : 'Copy Library SoundObject to Clips';
    } else if (input.key.libraryType === 'soundObject' && input.target.location) {
      label =
        input.mode === 'sharedInstance'
          ? 'Link Project SoundObject to Score'
          : input.fromClipboard
            ? 'Paste Library SoundObject'
            : 'Insert Library SoundObject';
    }
    return withProjectRevision(
      project,
      label,
      (project.revision ?? 0) + 1,
      (projectRevision) => ({
        projectSessionId: project.sessionId,
        projectRevision,
        libraryType: input.key.libraryType,
        insertedIdentity,
        diagnostics: source.diagnostics,
        message: `${source.displayName} was inserted into ${input.target.label}.`,
      }),
      clipsOnly,
    ) as ProjectMutationReceipt;
  }

  /** Validate the current source without writing a cell or creating history. */
  validateClipsBinSource(input: ProjectInsertionInput): void {
    const project = this.getActiveProject();
    if (!project || project.sessionId !== input.target.projectSessionId)
      throw new Error('The destination project changed.');
    if (String(project.revision ?? 0) !== input.target.targetRevision)
      throw new Error('The destination changed. Choose it again.');
    const address = input.target.clipsBin;
    if (!address) throw new Error('The Clips bin destination is incomplete.');
    const targetError = clipsBinTargetError(project, address);
    if (targetError) throw new Error(targetError);
    const source = this.resolveInsertionSource(project, input);
    this.prepareClipsBinItem(project, input, source);
  }

  getUsage(key: LibraryItemKey): { linkedInstanceCount: number; locations: readonly string[] } {
    if (key.scope === 'user' || key.locator.kind !== 'soundObject') {
      return { linkedInstanceCount: 0, locations: [] };
    }
    const project = this.getActiveProject();
    if (!project || project.sessionId !== key.projectSessionId)
      return { linkedInstanceCount: 0, locations: [] };
    const locations = findSharedInstanceUses(project.data, key.locator.libraryId).map(
      ({ location }) => location,
    );
    return { linkedInstanceCount: locations.length, locations };
  }

  previewDelete(key: LibraryItemKey): {
    confirmationToken: string;
    linkedInstanceCount: number;
    locations: readonly string[];
    requiresConfirmation: boolean;
  } {
    if (key.scope === 'user') throw new Error('Project delete requires a project key');
    const project = this.getActiveProject();
    if (!project || project.sessionId !== key.projectSessionId)
      throw new Error('Stale project session');
    const usage = this.getUsage(key);
    const confirmationToken = randomUUID();
    this.deleteConfirmations.set(confirmationToken, {
      key: JSON.stringify(key),
      revision: project.revision ?? 0,
      expiresAt: Date.now() + 60_000,
    });
    return {
      confirmationToken,
      linkedInstanceCount: usage.linkedInstanceCount,
      locations: usage.locations,
      requiresConfirmation: true,
    };
  }

  deleteProjectItem(
    key: LibraryItemKey,
    confirmationToken: string,
    action: 'remove' | 'cut' = 'remove',
  ): ProjectMutationReceipt {
    if (key.scope === 'user') throw new Error('Project delete requires a project key');
    const confirmation = this.deleteConfirmations.get(confirmationToken);
    this.deleteConfirmations.delete(confirmationToken);
    const project = this.getActiveProject({
      mutable: true,
      rootFields: projectItemMutationRoots(key.locator),
    });
    if (!project || project.sessionId !== key.projectSessionId)
      throw new Error('Stale project session');
    if (
      !confirmation ||
      confirmation.expiresAt < Date.now() ||
      confirmation.key !== JSON.stringify(key) ||
      confirmation.revision !== (project.revision ?? 0)
    )
      throw new Error('Delete confirmation expired');

    let changed = false;
    let identity = '';
    if (key.locator.kind === 'instrument') {
      identity = key.locator.assignmentId;
      changed = project.data.getArrangement().removeInstrumentById(identity) !== null;
    } else if (key.locator.kind === 'udo') {
      const opcodeList = getOpcodeListForLocator(project.data, key.locator);
      const index = opcodeList ? findOpcodeIndex(opcodeList, key.locator) : -1;
      identity = key.locator.sessionObjectId;
      changed = opcodeList?.removeOpcodeAt(index) ?? false;
    } else if (key.locator.kind === 'effect') {
      identity = key.locator.entryId;
      changed = applyProjectDocumentPatch(project.data, {
        mixer: {
          type: 'removeChainEntry',
          channelId: key.locator.channelId,
          chain: key.locator.chain,
          entryId: key.locator.entryId,
        },
      });
    } else {
      identity = key.locator.libraryId;
      if (!project.data.getSoundObjectLibrary().getObjectById(identity)) {
        throw new Error('Project library item not found');
      }
      const uses = findSharedInstanceUses(project.data, identity);
      const protectedUses = uses.filter((use) => !use.remove);
      if (protectedUses.length) {
        throw new Error(
          `Remove shared references from patterns, frozen originals or library definitions first: ${protectedUses.map((use) => use.location).join(', ')}`,
        );
      }
      for (const use of uses.reverse()) use.remove!();
      changed = project.data.getSoundObjectLibrary().removeObjectById(identity) || changed;
    }
    if (!changed) throw new Error('Project library item not found');
    const label =
      key.locator.kind === 'effect'
        ? action === 'cut'
          ? 'Cut Mixer Effect'
          : 'Remove Mixer Effect'
        : 'Delete Project Library Item';
    return withProjectRevision(project, label, (project.revision ?? 0) + 1, (projectRevision) => ({
      projectSessionId: project.sessionId,
      projectRevision,
      libraryType: key.libraryType,
      insertedIdentity: identity,
      message: 'Project library item and linked usages were removed.',
    })) as ProjectMutationReceipt;
  }

  async copyProjectItemToUser(
    key: LibraryItemKey,
    repository: UnifiedLibraryRepositoryClient,
    parentId: string,
  ): Promise<RepositoryNode> {
    if (key.scope === 'user') throw new Error('The item is already user-owned');
    const project = this.getActiveProject();
    if (!project || project.sessionId !== key.projectSessionId)
      throw new Error('Stale project session');
    const source = this.resolveInsertionSource(project, {
      key,
      target: {
        libraryType: key.libraryType,
        projectSessionId: project.sessionId,
        label: 'User Library',
        valid: true,
        targetRevision: String(project.revision ?? 0),
      },
      mode: 'independent',
    });
    const payloadXml = source.value.saveAsXML().toXml();
    return repository.createItem({
      libraryType: key.libraryType,
      parentId,
      displayName: source.displayName,
      payload: {
        embeddedName: source.displayName,
        objectType: source.value.constructor.name,
        supportStatus: 'supported',
        supportReasonCode: null,
        supportMessage: null,
        payloadXml,
        rawHash: hashText(payloadXml),
        canonicalContentHash: hashText(payloadXml),
        serializerRevision: '1',
        preview: {},
        dependencies: { itemOwned: [], unresolvedExternal: [] },
        metadataRevision: 1,
      },
    });
  }

  private requireCurrentTarget(
    target: InsertionTargetSnapshot,
    libraryType: LibraryType,
  ): ActiveLibraryProject {
    if (target.destinationKind === 'clipsBin' && libraryType !== 'soundObject')
      throw new Error('Clips accepts SoundObject Library items only.');
    const project = this.getActiveProject({
      mutable: true,
      rootFields: insertionMutationRoots(target),
    });
    if (!project || project.sessionId !== target.projectSessionId) {
      throw new Error('Stale project session');
    }
    if (target.libraryType !== libraryType) throw new Error('Incompatible insertion target');
    if (target.targetRevision !== String(project.revision ?? 0))
      throw new Error('Stale target revision');
    if (!target.valid) throw new Error(target.invalidReason ?? 'Invalid insertion target');
    return project;
  }

  private resolveTimelineSoundObject(
    request: ScoreTimelineSoundObjectRequest,
    mutable = false,
  ): {
    project: ActiveLibraryProject;
    soundObject: SoundObject;
    layer: Array<SoundObject | AudioClip>;
    objectIndex: number;
  } {
    const project = mutable
      ? this.getActiveProject({ mutable: true, rootFields: ['score', 'sObjLib'] })
      : this.getActiveProject();
    if (!project || project.sessionId !== request.projectSessionId) {
      throw new Error('The source project changed.');
    }
    if ((project.revision ?? 0) !== request.projectRevision) {
      throw new Error('The selected SoundObject changed. Copy it again.');
    }
    const resolved = resolveTimelineTargetWithSelectionId(
      project.data,
      {
        rootGroupIndex: request.location.rootGroupIndex,
        containerPath: request.location.containerPath.map((segment) => ({ ...segment })),
        layerIndex: request.location.layerIndex,
        objectIndex: request.location.objectIndex,
      },
      request.selectionId,
    );
    if (!resolved) throw new Error('The selected timeline SoundObject is no longer available.');
    if (resolved.sObj instanceof AudioClip) {
      throw new Error('Audio clips cannot be stored in the SoundObject Library.');
    }
    return {
      project,
      soundObject: resolved.sObj,
      layer: resolved.layer,
      objectIndex: resolved.objectIndex,
    };
  }

  private resolveInsertionSource(
    project: ActiveLibraryProject,
    input: ProjectInsertionInput,
  ): {
    displayName: string;
    value: Instrument | OpcodeDefinition | Effect | SoundObject;
    libraryId?: string;
    diagnostics?: readonly XmlDiagnostic[];
  } {
    if (input.key.scope === 'user') {
      if (!input.payloadXml) throw new Error('Library payload is unavailable');
      const report = readResourceXml(input.key.libraryType, input.payloadXml, {
        kind: 'library',
        label: `${input.key.libraryType} library item ${input.key.nodeId}`,
        libraryItemId: input.key.nodeId,
      });
      if (!report.ok) throw new XmlLoadError(report.diagnostics);
      const value = report.value as Instrument | OpcodeDefinition | Effect | SoundObject;
      if (input.key.libraryType === 'soundObject') {
        try {
          assertTuningDependencies(value as SoundObject);
        } catch (error) {
          throw new XmlLoadError([
            {
              severity: 'error',
              code: 'external-dependency',
              source: { kind: 'library', label: value.getName(), libraryItemId: input.key.nodeId },
              path: '/soundObject',
              message:
                error instanceof Error ? error.message : 'Unable to resolve tuning dependency.',
              recovery:
                'Restore the referenced Scala file before inserting this resource; the active project remains unchanged.',
            },
          ]);
        }
      }
      return { displayName: value.getName(), value, diagnostics: report.diagnostics };
    }

    if (input.key.projectSessionId !== project.sessionId) throw new Error('Stale project session');
    const locator = input.key.locator;
    if (locator.kind === 'instrument') {
      const value = project.data.getArrangement().getInstrumentById(locator.assignmentId);
      if (!value) throw new Error('Project instrument not found');
      return { displayName: value.getName(), value };
    }
    if (locator.kind === 'udo') {
      const opcodeList = getOpcodeListForLocator(project.data, locator);
      const index = opcodeList ? findOpcodeIndex(opcodeList, locator) : -1;
      const value = index >= 0 ? opcodeList?.getOpcode(index) : undefined;
      if (!value) throw new Error('Project UDO not found');
      return { displayName: value.getName(), value };
    }
    if (locator.kind === 'effect') {
      const entry = getProjectEffect(project.data, locator);
      if (!entry) {
        throw new Error('Project Effect not found');
      }
      // A retained Java envelope can carry a warning on every reload.
      // Preserve it for the receipt instead of failing the detached copy.
      let diagnostics: readonly XmlDiagnostic[] | undefined;
      const value = Effect.loadFromXML(entry.saveAsXML(), undefined, (issues) => {
        diagnostics = issues;
      });
      return { displayName: entry.getName() || 'Unnamed Effect', value, diagnostics };
    }
    const library = project.data.getSoundObjectLibrary();
    const member = library.getObjectById(locator.libraryId);
    const value =
      input.target.destinationKind === 'clipsBin'
        ? member
        : (member ?? library.findUniqueByFingerprint(locator.persistedFingerprint));
    if (!value) throw new Error('Project shared SoundObject not found');
    return { displayName: value.getName(), value, libraryId: locator.libraryId };
  }

  private prepareClipsBinItem(
    project: ActiveLibraryProject,
    input: ProjectInsertionInput,
    source: { value: Instrument | OpcodeDefinition | Effect | SoundObject; libraryId?: string },
  ) {
    if (input.key.libraryType !== 'soundObject')
      throw new Error('Clips accepts SoundObject Library items only.');
    const definition = source.value as SoundObject;
    if (input.mode === 'sharedInstance') {
      if (input.key.scope !== 'projectShared' || !source.libraryId)
        throw new Error('A linked clip requires a current Project SoundObjects definition.');
      const instance = createSharedSoundObjectInstance(definition, source.libraryId);
      instance.setStartTime(TimePosition.beats(0));
      assertClipItem(project.data, instance);
      assertTuningDependencies(instance);
      return instance;
    }
    const item = copyClipItem(project.data, definition);
    if (input.key.scope !== 'user') assertTuningDependencies(definition);
    return item;
  }

  private insertResolvedSource(
    project: ActiveLibraryProject,
    input: ProjectInsertionInput,
    source: {
      displayName: string;
      value: Instrument | OpcodeDefinition | Effect | SoundObject;
      libraryId?: string;
    },
  ): string {
    if (input.target.destinationKind === 'trackInstrument') {
      if (input.key.libraryType !== 'instrument' || !isInstrumentValue(source.value)) {
        throw new Error('Track instruments accept Instrument Library items only.');
      }
      const trackTarget = input.target.track;
      if (!trackTarget) throw new Error('Track instrument target is incomplete.');
      const group = project.data
        .getScore()
        .find(
          (candidate): candidate is TrackLayerGroup =>
            candidate instanceof TrackLayerGroup &&
            candidate.getUniqueId() === trackTarget.rootGroupId,
        );
      const track = group?.find((candidate) => candidate.getUniqueId() === trackTarget.trackId);
      if (!track) throw new Error('Track instrument target is stale.');
      track.setInstrument(copyInstrumentForProject(source.value));
      return track.getUniqueId();
    }

    if (input.target.destinationKind === 'scoreBsbSound') {
      if (input.key.libraryType !== 'instrument' || !(source.value instanceof BlueSynthBuilder)) {
        throw new Error('Paste BSB As Machine requires a BlueSynthBuilder instrument.');
      }
      const location = input.target.location;
      if (!location) throw new Error('Paste BSB As Machine target is incomplete.');
      const resolvedTarget = resolveScoreInsertionLocation(project.data, location);
      if (!resolvedTarget) throw new Error('Score target path or layer is stale.');

      const bsb = source.value.deepCopy() as BlueSynthBuilder;
      for (const parameter of bsb.getParameters()) {
        parameter.setAutomationEnabled(false);
        const value = parameter.getValue(0);
        parameter.setFixedValue(value);
        parameter.setPoints([
          { time: 0, value },
          { time: 1, value },
        ]);
      }

      const machine = new Machine();
      machine.setBlueSynthBuilder(bsb);
      machine.setComment(bsb.getComment());
      machine.setStartTime(TimePosition.beats(location.startTime));
      const selectionId = randomUUID();
      const changed = applyProjectDocumentPatch(project.data, {
        score: {
          type: 'addScoreObjects',
          groupId: resolvedTarget.groupId,
          objects: [
            {
              selectionId,
              layerIndex: resolvedTarget.layerIndex,
              objectType: 'Machine',
              name: machine.getName(),
              startBeats: location.startTime,
              durationBeats: machine
                .getSubjectiveDuration()
                .toBeats(project.data.getScore().getTimeContext()),
              backgroundColor: machine.getBackgroundColor(),
              serializedXml: machine.saveAsXML().toXml(),
            },
          ],
        },
      });
      if (!changed) throw new Error('Stale Score target.');
      return selectionId;
    }

    switch (input.key.libraryType) {
      case 'instrument': {
        const instrument = copyInstrumentForProject(source.value as Instrument);
        const arrangement = project.data.getArrangement();
        const insertIndex = input.target.insertIndex ?? arrangement.size();
        const assignmentId = getAvailableNumericArrangementId(
          arrangement.getArrangement().map((assignment) => assignment.arrangementId),
          insertIndex,
        );
        if (assignmentId === null) {
          throw new Error(
            'No unused numeric instrument ID is available at that Orchestra position.',
          );
        }
        const id = arrangement.addInstrumentAtIndex(instrument, insertIndex, assignmentId);
        return id;
      }
      case 'udo': {
        const opcode = copyUdoForProject(source.value as OpcodeDefinition);
        const opcodeList = getOpcodeListForOwner(project.data, input.target);
        if (!opcodeList) throw new Error('The Instrument UDO destination changed.');
        opcodeList.addOpcodeAt(input.target.insertIndex ?? opcodeList.size(), opcode);
        return hashText(opcode.saveAsXML().toXml());
      }
      case 'effect': {
        if (
          !input.target.channelId ||
          !input.target.chain ||
          input.target.insertIndex === undefined
        ) {
          throw new Error('Effect target is incomplete');
        }
        const effect = copyEffectForProject(source.value as Effect);
        const entryId = randomUUID();
        const changed = applyProjectDocumentPatch(project.data, {
          mixer: {
            type: 'addEffectFromLibrary',
            channelId: input.target.channelId,
            chain: input.target.chain,
            libraryEffectId: input.key.scope === 'user' ? input.key.nodeId : 'project',
            effectXml: effect.saveAsXML().toXml(),
            insertIndex: input.target.insertIndex,
            entryId,
          },
        });
        if (!changed) throw new Error('Stale Effect target');
        return entryId;
      }
      case 'soundObject': {
        if (input.target.destinationKind === 'clipsBin') {
          const address = input.target.clipsBin;
          if (!address) throw new Error('The Clips bin destination is incomplete.');
          const targetError = clipsBinTargetError(project, address);
          if (targetError) throw new Error(targetError);
          const item = this.prepareClipsBinItem(project, input, source);
          project.relocateClipMedia?.(item);
          const id = createClipId();
          project.data.getClips().setCell(address.sceneId, {
            kind: 'clip',
            groupId: address.track.rootGroupId,
            trackId: address.track.trackId,
            mode: 'oneShot',
            id,
            item,
          });
          return id;
        }
        if (input.target.destinationKind === 'blueLive') {
          const target = input.target.liveCell;
          if (!target) throw new Error('Blue Live target is incomplete');
          const bins = project.data.getLiveData().getLiveObjectBins();
          if (
            (target.expectedColumns !== undefined &&
              bins.getColumnCount() !== target.expectedColumns) ||
            (target.expectedRows !== undefined && bins.getRowCount() !== target.expectedRows) ||
            target.column >= bins.getColumnCount() ||
            target.row >= bins.getRowCount()
          ) {
            throw new Error('The Blue Live cell changed.');
          }
          const currentId = bins.getLiveObject(target.column, target.row)?.getUniqueId() ?? null;
          if (currentId !== target.expectedLiveObjectId) {
            throw new Error('The Blue Live cell changed.');
          }
          const soundObject = copySoundObjectForProject(source.value as SoundObject);
          if (!isLiveSoundObjectEligible(soundObject)) {
            throw new LiveMachinePlacementError();
          }
          soundObject.setStartTime(TimePosition.beats(0));
          const liveObject = new LiveObject();
          liveObject.setSoundObject(soundObject);
          bins.setLiveObject(target.column, target.row, liveObject);
          return liveObject.getUniqueId();
        }
        if (input.target.destinationKind === 'projectSoundObjectLibrary') {
          const definition = copySoundObjectForProject(source.value as SoundObject);
          return project.data.getSoundObjectLibrary().addObject(definition);
        }
        const location = input.target.location;
        if (!location) throw new Error('SoundObject target is incomplete');
        const resolvedTarget = resolveScoreInsertionLocation(project.data, location);
        if (!resolvedTarget) throw new Error('SoundObject target path or layer is stale');
        const definition = source.value as SoundObject;
        const soundObject =
          input.mode === 'sharedInstance'
            ? createSharedSoundObjectInstance(definition, source.libraryId ?? '')
            : copySoundObjectForProject(definition);
        if (input.mode === 'sharedInstance' && !source.libraryId) {
          throw new Error('Only project shared SoundObjects can create shared instances');
        }
        if (resolvedTarget.track && !resolvedTarget.track.accepts(soundObject)) {
          throw new Error(
            getTrackPlacementForSoundObject(soundObject).reason ??
              'This SoundObject cannot be placed on a Track.',
          );
        }
        const selectionId = randomUUID();
        const durationBeats = soundObject
          .getSubjectiveDuration()
          .toBeats(project.data.getScore().getTimeContext());
        const changed = applyProjectDocumentPatch(project.data, {
          score: {
            type: 'addScoreObjects',
            groupId: resolvedTarget.groupId,
            objects: [
              {
                selectionId,
                layerIndex: resolvedTarget.layerIndex,
                objectType: soundObject.constructor.name,
                name: soundObject.getName(),
                startBeats: location.startTime,
                durationBeats,
                backgroundColor: soundObject.getBackgroundColor(),
                serializedXml: soundObject.saveAsXML().toXml(),
              },
            ],
          },
        });
        if (!changed) throw new Error('Stale SoundObject target');
        return selectionId;
      }
    }
  }

  private createPreview(
    entry: LibrarySearchResult,
    fields: LibraryItemPreview['fields'],
  ): LibraryItemPreview {
    return {
      key: entry.key,
      displayName: entry.displayName,
      libraryType: entry.libraryType,
      scope: entry.scope,
      objectType: entry.objectType,
      supportStatus: entry.supportStatus,
      supportMessage:
        entry.supportStatus === 'unsupported'
          ? 'This project item contains data that cannot be edited safely.'
          : null,
      fields,
      dependencies: { itemOwned: [], unresolvedExternal: [] },
    };
  }
}

function isInstrumentValue(
  value: Instrument | OpcodeDefinition | Effect | SoundObject,
): value is Instrument {
  return (
    value instanceof GenericInstrument ||
    value instanceof JavaScriptInstrument ||
    value instanceof PythonInstrument ||
    value instanceof BlueSynthBuilder ||
    value.constructor.name === 'BlueX7'
  );
}
