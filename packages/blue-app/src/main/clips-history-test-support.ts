import { AudioClip, BlueData, GenericScore, Instance, TrackLayerGroup } from '@blue/data';
import type { ClipsPatch, ProjectDocumentPatch } from '../shared/project-editor/contract';
import { clipsPatchActionLabel } from '../shared/project-editor/patch-clips';
import type { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import { ProjectSession } from './project-session';
import { ProjectHistory, type ProjectHistoryDependencies } from './project-history';
import { MockHistoryContext } from './project-history-test-support';

export function clipsHistory(
  reconciliation?: ProjectRuntimeReconciliation,
  options: Pick<ProjectHistoryDependencies, 'captureSnapshot' | 'publishUpdated'> & {
    filePath?: string;
  } = {},
) {
  const data = new BlueData();
  data.getScore().length = 0;
  const group = new TrackLayerGroup();
  group.newLayerAt(0);
  group.newLayerAt(1);
  data.getScore().push(group);
  const session = new ProjectSession();
  const { filePath, ...publication } = options;
  session.replace(data, filePath);
  const history = new ProjectHistory({ session, reconciliation, ...publication });
  history.markClean();
  const context = new MockHistoryContext('clips-test');
  const documentId = session.read().documentId!;
  const revision = () => session.read().revision;
  const track = (index = 0, rootGroup = group) => ({
    rootGroupId: rootGroup.getUniqueId(),
    trackId: rootGroup[index].getUniqueId(),
    projectRevision: revision(),
    projectSessionId: session.read().sessionId,
  });
  const request = (patch: ClipsPatch) =>
    context.nextCommitRequest(documentId, revision(), clipsPatchActionLabel(patch), [
      { clips: patch },
    ]);
  const apply = (patch: ClipsPatch) => history.commit(request(patch));
  const commit = (patch: ProjectDocumentPatch) =>
    history.commit(context.nextCommitRequest(documentId, revision(), 'Edit Score', [patch]));
  const undo = () => history.undo(context.nextUndoRequest(documentId, revision()));
  const redo = () => history.redo(context.nextRedoRequest(documentId, revision()));
  return {
    data,
    group,
    session,
    history,
    context,
    documentId,
    revision,
    track,
    request,
    apply,
    commit,
    undo,
    redo,
  };
}

/** Two scenes with known material on distinguishable, same-named root Tracks. */
export function clipsTransferHistory(options?: Parameters<typeof clipsHistory>[1]) {
  const fixture = clipsHistory(undefined, options);
  const { data, group, track } = fixture;
  const otherGroup = new TrackLayerGroup();
  otherGroup.newLayerAt(0).setName(group[0].getName());
  data.getScore().push(otherGroup);

  const definition = new GenericScore();
  const libraryId = data.getSoundObjectLibrary().addObject(definition);
  const linked = new Instance();
  linked.setSoundObject(definition);
  linked.setLibraryId(libraryId);
  linked.setName('Linked phrase');
  linked.setBackgroundColor(0xff447799);

  const audio = new AudioClip();
  audio.setName('Reversed excerpt');
  audio.setAudioFile('media/recording.wav');
  audio.setAudioDuration(12);
  audio.setReverse(true);
  audio.editTiming(data.getScore().getTimeContext(), {
    kind: 'fitBpm',
    bpm: 120,
    startSeconds: 2,
    endSeconds: 5,
  });

  const clips = data.getClips();
  const scene = clips.addScene();
  const otherScene = clips.addScene();
  const address = (index = 0, rootGroup = group) => ({
    groupId: rootGroup.getUniqueId(),
    trackId: track(index, rootGroup).trackId,
  });
  clips.setCell(scene.id, {
    ...address(),
    kind: 'clip',
    id: 'linked-source',
    mode: 'loop',
    item: linked,
  });
  clips.setCell(otherScene.id, { ...address(), kind: 'stop' });
  clips.setCell(otherScene.id, {
    ...address(0, otherGroup),
    kind: 'clip',
    id: 'audio-source',
    mode: 'oneShot',
    item: audio,
  });
  return { ...fixture, otherGroup, scene, otherScene, definition, linked, audio };
}
