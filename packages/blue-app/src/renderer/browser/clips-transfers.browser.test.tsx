import { act, type ReactNode } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, expect, it, vi } from 'vite-plus/test';
import { page } from 'vite-plus/test/browser';
import {
  BlueData,
  GenericScore,
  TimeDuration,
  TimePosition,
  TrackLayerGroup,
  previewClipPlacement,
} from '@blue/data';
import {
  createProjectEditorSnapshot,
  type ClipPlacementPreviewRequest,
} from '../../shared/project-editor';
import { applyClipsPatch } from '../../shared/project-editor/patch-clips';
import type {
  LibraryBrowseNode,
  LibraryTransferPreviewRequest,
} from '../../shared/unified-library';
import type { ProjectHistoryCommitRequest } from '../../shared/project-history';
import { BLUE_FILE_MANAGER_DRAG_MIME, type AudioClipImportIntent } from '../../shared/file-manager';
import { LibraryTree } from '../components/libraries/LibraryTree';
import { ProjectLibraryDragSource } from '../components/libraries/ProjectLibraryDragSource';
import ClipsPanel from '../components/workbench/panels/ClipsPanel';
import ScorePanel from '../components/workbench/panels/ScorePanel';
import { clipTransferGesture } from '../components/workbench/panels/clips/clip-transfers';
import { useLibraryStore } from '../stores/library-store';
import { usePlaybackStore } from '../stores/playback-store';
import { acceptProjectDocumentRevision, useProjectStore } from '../stores/project-store';
import { useScoreSelectionStore } from '../stores/score-selection-store';
import { useSoundObjectClipboardIntent } from '../stores/sound-object-clipboard-intent';
import { HostDocumentContext } from '../hooks/use-host-document';
import '../styles/index.css';

const roots: Root[] = [];
let popout: Window | null;
const sessionId = 83;
const documentId = 'clip-transfers';

function detachedDocument() {
  popout = window.open('about:blank', 'clip-transfers-test', 'popup,width=1000,height=700');
  const host = popout!.document;
  for (const stylesheet of document.head.querySelectorAll('style, link[rel="stylesheet"]')) {
    host.head.appendChild(stylesheet.cloneNode(true));
  }
  return host;
}

function mount(host: Document, child: ReactNode) {
  const node = host.body.appendChild(host.createElement('div'));
  node.style.height = '90vh';
  const root = createRoot(node);
  roots.push(root);
  act(() =>
    root.render(<HostDocumentContext.Provider value={host}>{child}</HostDocumentContext.Provider>),
  );
}

function query<T extends HTMLElement = HTMLElement>(host: Document, selector: string): T {
  const element = host.querySelector<T>(selector);
  expect(element, selector).not.toBeNull();
  return element!;
}

function press(element: HTMLElement, key: string, modifiers: KeyboardEventInit = {}) {
  act(() => {
    element.focus();
    element.dispatchEvent(
      new element.ownerDocument.defaultView!.KeyboardEvent('keydown', {
        key,
        bubbles: true,
        cancelable: true,
        ...modifiers,
      }),
    );
  });
}

function drag(
  element: HTMLElement,
  type: string,
  dataTransfer: DataTransfer,
  options: DragEventInit = {},
) {
  act(() =>
    element.dispatchEvent(
      new element.ownerDocument.defaultView!.DragEvent(type, {
        dataTransfer,
        bubbles: true,
        cancelable: true,
        ...options,
      }),
    ),
  );
}

function prepare(element: HTMLElement) {
  act(() =>
    element.dispatchEvent(
      new element.ownerDocument.defaultView!.PointerEvent('pointerdown', { bubbles: true }),
    ),
  );
}

function menuCommand(host: Document, item: string) {
  return vi.waitFor(() => {
    const match = Array.from(host.querySelectorAll<HTMLElement>('[role="menuitem"]')).find(
      (e) => e.textContent === item,
    );
    expect(match, item).toBeDefined();
    act(() => match!.click());
  });
}

function setup() {
  const data = new BlueData();
  const score = data.getScore();
  score.length = 0;
  const band = new TrackLayerGroup(),
    overdubs = new TrackLayerGroup();
  band.setName('Band');
  overdubs.setName('Overdubs');
  score.push(band, overdubs);
  const drums = band.newLayerAt(0),
    bass = band.newLayerAt(1),
    hit = overdubs.newLayerAt(0);
  drums.setName('Drums');
  bass.setName('Bass');
  hit.setName('Bass');
  const clips = data.getClips();
  const verse = clips.addScene(),
    chorus = clips.addScene();
  verse.name = 'Verse';
  chorus.name = 'Chorus';
  const address = (group: TrackLayerGroup, layer: (typeof band)[number]) => ({
    groupId: group.getUniqueId(),
    trackId: layer.getUniqueId(),
  });
  const drumAddress = address(band, drums),
    bassAddress = address(band, bass),
    hitAddress = address(overdubs, hit);
  function phrase(name: string, beats: number) {
    const item = new GenericScore();
    item.setName(name);
    item.setSubjectiveDuration(TimeDuration.beats(beats));
    return item;
  }
  const source = phrase('Score fill', 2);
  source.setStartTime(TimePosition.beats(6));
  bass.push(source);
  const definition = phrase('Library phrase', 4);
  const libraryId = data.getSoundObjectLibrary().addObject(definition);
  clips.setCell(verse.id, {
    ...drumAddress,
    kind: 'clip',
    id: 'drums',
    mode: 'loop',
    item: phrase('Drum loop', 4),
  });
  clips.setCell(verse.id, {
    ...bassAddress,
    kind: 'clip',
    id: 'bass',
    mode: 'oneShot',
    item: phrase('Long bass', 16),
  });
  clips.setCell(verse.id, {
    ...hitAddress,
    kind: 'clip',
    id: 'hit',
    mode: 'oneShot',
    item: phrase('Hit', 1),
  });
  clips.setCell(chorus.id, { ...hitAddress, kind: 'stop' });
  let revision = 0;
  function publish(dirty = true) {
    const snapshot = createProjectEditorSnapshot(data, null, sessionId, documentId);
    if (!useProjectStore.getState().loaded) useProjectStore.getState().setProjectInfo(snapshot);
    useProjectStore.getState().refreshFromCanonical(snapshot, dirty);
    acceptProjectDocumentRevision(sessionId, revision);
  }
  publish(false);
  const commit = vi.fn(async (request: ProjectHistoryCommitRequest) => {
    expect(request.expectedRevision).toBe(revision);
    const patch = request.patches[0]!.clips!;
    applyClipsPatch(data, patch, { projectSessionId: sessionId, projectRevision: revision });
    revision++;
    publish();
    return { status: 'committed', revision };
  });
  const playback = vi.fn();
  const placement = vi.fn(async (request: ClipPlacementPreviewRequest) => ({
    ok: true,
    ...request,
    preview: previewClipPlacement(data, request),
  }));
  const dragSessions = new Map<string, LibraryBrowseNode['key']>();
  const libraryPreview = vi.fn(async (request: LibraryTransferPreviewRequest) => {
    const key =
      request.source.kind === 'drag'
        ? dragSessions.get(request.source.dragSessionId)
        : request.source.source.kind === 'library'
          ? request.source.source.key
          : null;
    const requestedMode =
      request.mode ?? (key?.scope === 'projectShared' ? 'sharedInstance' : 'independent');
    return {
      ok: true,
      value: {
        previewToken: String(libraryPreview.mock.calls.length),
        requestedMode,
        canApply: true,
      },
    };
  });
  const libraryApply = vi.fn(async (token: string) => {
    const request = libraryPreview.mock.calls[Number(token) - 1]![0];
    if (request.target.kind !== 'clipsBin') throw new Error('Expected a bin');
    const { sceneId, track } = request.target;
    clips.setCell(sceneId, {
      groupId: track.rootGroupId,
      trackId: track.trackId,
      kind: 'clip',
      id: `library-${token}`,
      mode: 'oneShot',
      item: phrase('Library phrase', 4),
    });
    revision++;
    publish();
    return { ok: true, value: {} };
  });
  const audio = vi.fn(async (_: AudioClipImportIntent) => ({ status: 'cancelled' }));
  const api = {
    commitProjectHistory: commit,
    previewClipPlacement: placement,
    requestClipPlayback: playback,
    previewLibraryTransfer: libraryPreview,
    applyLibraryTransfer: libraryApply,
    importAudioClip: audio,
    setLibraryClipboard: vi.fn(async () => true),
    beginLibraryDrag: vi.fn(
      async (request: { dragSessionId: string; key: LibraryBrowseNode['key'] }) => {
        dragSessions.set(request.dragSessionId, request.key);
      },
    ),
    cancelLibraryDrag: vi.fn(async () => {}),
  };
  vi.stubGlobal('blueAPI', api);
  function bin(host: Document, scene: typeof verse, slot = bassAddress) {
    return query(
      host,
      `[data-grid-target=${JSON.stringify(JSON.stringify([scene.id, slot.groupId, slot.trackId]))}]`,
    );
  }
  function body(host: Document, scene: typeof verse, slot = bassAddress) {
    return query<HTMLButtonElement>(
      bin(host, scene, slot).ownerDocument,
      `[data-grid-target=${JSON.stringify(JSON.stringify([scene.id, slot.groupId, slot.trackId]))}] [data-grid-focus]`,
    );
  }
  return {
    data,
    clips,
    band,
    overdubs,
    drumAddress,
    bassAddress,
    hitAddress,
    verse,
    chorus,
    scoreItem: source,
    bin,
    body,
    commit,
    playback,
    placement,
    libraryPreview,
    libraryApply,
    audio,
    libraryId,
    edit: () => {
      revision++;
      publish();
    },
    api,
  };
}

afterEach(() => {
  clipTransferGesture.cancel();
  while (roots.length) act(() => roots.pop()!.unmount());
  popout?.close();
  popout = null;
  useScoreSelectionStore.getState().clearSelection();
  useScoreSelectionStore.getState().clearClipboard();
  useSoundObjectClipboardIntent.setState({ latest: null });
  useProjectStore.getState().clearProject();
  usePlaybackStore.getState().reset();
  document.body.replaceChildren();
  vi.unstubAllGlobals();
});

it('accepts each Library drag from a detached document while keeping explicit paste provenance', async () => {
  const f = setup();
  const host = detachedDocument();
  const user: LibraryBrowseNode = {
    nodeId: 'user-source',
    parentId: null,
    key: { scope: 'user', libraryType: 'soundObject', nodeId: 'user-source' },
    scope: 'user',
    libraryType: 'soundObject',
    nodeKind: 'item',
    displayName: 'Library phrase',
    breadcrumb: [],
    objectType: 'GenericScore',
    revision: 1,
    hasChildren: false,
  };
  const project: LibraryBrowseNode = {
    ...user,
    nodeId: 'project-source',
    scope: 'projectShared',
    key: {
      scope: 'projectShared',
      libraryType: 'soundObject',
      projectSessionId: sessionId,
      locator: {
        kind: 'soundObject',
        libraryId: f.libraryId,
        persistedFingerprint: {
          canonicalHash: 'fixture',
          displayName: 'Library phrase',
          objectType: 'GenericScore',
        },
      },
    },
  };
  mount(
    host,
    <>
      <LibraryTree label="Libraries" nodes={[user]} onSelect={() => {}} />
      <ProjectLibraryDragSource node={project}>
        <button>Project motif</button>
      </ProjectLibraryDragSource>
    </>,
  );
  mount(document, <ClipsPanel />);
  await useLibraryStore.getState().captureClipboard(project, 'copy');
  const previousClipboard = useSoundObjectClipboardIntent.getState().latest;
  for (const [index, source] of [
    query(host, '[role="treeitem"][draggable]'),
    query(host, 'button[draggable]'),
  ].entries()) {
    const target = f.bin(document, f.chorus, index ? f.bassAddress : f.hitAddress);
    const transfer = new DataTransfer();
    prepare(source);
    drag(source, 'dragstart', transfer);
    drag(target, 'dragover', transfer);
    expect(target.dataset.clipTransferTarget).toBe('true');
    drag(target, 'drop', transfer);
    drag(source, 'dragend', transfer);
    drag(target, 'drop', transfer);
    await vi.waitFor(() => expect(f.libraryApply).toHaveBeenCalledTimes(index + 1));
    expect(f.libraryPreview.mock.calls[index]![0]).not.toHaveProperty('mode');
  }
  expect(useSoundObjectClipboardIntent.getState().latest).toBe(previousClipboard);
  const bin = f.body(document, f.chorus, f.drumAddress);
  press(bin, 'v', { ctrlKey: true });
  await vi.waitFor(() => expect(f.libraryApply).toHaveBeenCalledTimes(3));
  expect(f.libraryPreview.mock.calls[2]![0].source.kind).toBe('clipboard');
  press(bin, 'F10', { shiftKey: true });
  await menuCommand(document, 'Paste Independent Copy');
  await vi.waitFor(() => expect(f.libraryApply).toHaveBeenCalledTimes(4));
  expect(f.libraryPreview.mock.calls[3]![0].mode).toBe('independent');
  expect(document.activeElement).toBe(bin);
  expect(f.playback).not.toHaveBeenCalled();
});

it('moves, copies, reorders and cancels with one winning drop across window documents', async () => {
  const f = setup();
  const host = detachedDocument();
  mount(document, <ClipsPanel />);
  mount(host, <ClipsPanel />);
  const source = f.body(host, f.verse),
    target = f.bin(document, f.chorus, f.hitAddress);
  const data = new DataTransfer();
  drag(source, 'dragstart', data);
  drag(target, 'dragover', data);
  expect(document.querySelector('[role="status"]')?.textContent).toContain('replacing Stop');
  drag(target, 'drop', data);
  drag(target, 'drop', data);
  drag(source, 'dragend', data);
  await vi.waitFor(() => expect(f.commit).toHaveBeenCalledTimes(1));
  expect(f.commit.mock.calls[0]![0].label).toBe('Move clip');
  expect(document.activeElement).toBe(f.body(document, f.chorus, f.hitAddress));
  const copy = new DataTransfer();
  const moved = f.body(document, f.chorus, f.hitAddress);
  const newTarget = f.bin(host, f.chorus, f.drumAddress);
  drag(moved, 'dragstart', copy);
  drag(newTarget, 'dragover', copy, { altKey: true, ctrlKey: true });
  drag(newTarget, 'drop', copy, { altKey: true, ctrlKey: true });
  drag(moved, 'dragend', copy);
  await vi.waitFor(() => expect(f.commit).toHaveBeenCalledTimes(2));
  expect(f.commit.mock.calls[1]![0].label).toBe('Copy clip');
  const scene = query(host, '[title="Drag scene Verse"]');
  const reorder = new DataTransfer();
  drag(scene, 'dragstart', reorder);
  drag(query(document, '[data-scene-drop-end]'), 'drop', reorder);
  drag(scene, 'dragend', reorder);
  await vi.waitFor(() => expect(f.commit).toHaveBeenCalledTimes(3));
  expect(f.clips.scenes.at(-1)?.id).toBe(f.verse.id);
  const cancelled = new DataTransfer();
  drag(moved, 'dragstart', cancelled);
  drag(target, 'dragover', cancelled);
  press(f.body(document, f.chorus), 'Escape');
  drag(target, 'drop', cancelled);
  drag(moved, 'dragend', cancelled);
  expect(f.commit).toHaveBeenCalledTimes(3);
  expect(f.playback).not.toHaveBeenCalled();
});

it('copies the selected detached Score item only to its owning Track and rejects stale targets', async () => {
  const f = setup();
  const host = detachedDocument();
  mount(document, <ClipsPanel />);
  mount(host, <ScorePanel />);
  const scoreItem = query(host, '[aria-label="Score fill, Track item actions"]');
  const objectId = scoreItem.dataset.trackItemActions!;
  act(() => useScoreSelectionStore.getState().select(objectId, false));
  const handle = query(host, '[aria-label="Transfer selected item to Clips"]');
  const source = new DataTransfer();
  drag(handle, 'dragstart', source);
  const wrong = f.bin(document, f.chorus, f.hitAddress);
  drag(wrong, 'dragover', source);
  expect(document.querySelector('[role="status"]')?.textContent).toContain('Band / Bass');
  drag(wrong, 'drop', source);
  expect(f.commit).not.toHaveBeenCalled();
  const right = f.bin(document, f.chorus);
  drag(right, 'dragover', source);
  drag(right, 'drop', source);
  drag(handle, 'dragend', source);
  await vi.waitFor(() => expect(f.commit).toHaveBeenCalledOnce());
  expect(f.commit.mock.calls[0]![0].patches[0]!.clips).toMatchObject({
    type: 'copyScore',
    source: { objectId },
  });
  expect(useScoreSelectionStore.getState().selectedObjectIds.has(objectId)).toBe(true);
  const stale = new DataTransfer();
  drag(handle, 'dragstart', stale);
  drag(right, 'dragover', stale);
  act(() => f.edit());
  drag(right, 'drop', stale);
  drag(handle, 'dragend', stale);
  expect(f.commit).toHaveBeenCalledOnce();
  expect(f.playback).not.toHaveBeenCalled();
});

it('previews six scene placements at the captured beat and preserves focus when the preview closes', async () => {
  const f = setup();
  act(() => {
    f.scoreItem.setStartTime(TimePosition.beats(64));
    f.edit();
  });
  const host = detachedDocument();
  mount(document, <ClipsPanel />);
  mount(host, <ScorePanel />);
  const scene = query(document, '[title="Drag scene Verse"]');
  const score = query(host, `[data-track-layer-group][data-group-id="${f.drumAddress.groupId}"]`);
  const row = query(
    host,
    `[data-track-layer-group][data-group-id="${f.drumAddress.groupId}"] [data-timeline-layer-row]`,
  );
  const rect = row.getBoundingClientRect();
  const drop = { clientX: rect.x, clientY: rect.y + 5 };
  const data = new DataTransfer();
  drag(scene, 'dragstart', data);
  drag(score, 'dragover', data, drop);
  drag(score, 'drop', data, drop);
  drag(scene, 'dragend', data);
  await vi.waitFor(() =>
    expect(host.querySelector('dialog[open]')?.textContent).toContain('Band / Drums · 4 items'),
  );
  expect(document.querySelector('dialog[open]')).toBeNull();
  expect(f.placement.mock.calls[0]![0]).toMatchObject({ startBeat: 0, sceneId: f.verse.id });
  act(() =>
    useProjectStore.setState((state) => ({
      transport: { ...state.transport, renderStartTime: 96 },
    })),
  );
  act(() => f.edit());
  const refreshed = Array.from(host.querySelectorAll<HTMLButtonElement>('dialog button')).find(
    (button) => button.textContent === 'Refresh Preview',
  )!;
  act(() => refreshed.click());
  await vi.waitFor(() => expect(f.placement).toHaveBeenCalledTimes(2));
  expect(f.placement.mock.calls[1]![0].startBeat).toBe(0);
  await vi.waitFor(() => {
    const submit = query<HTMLButtonElement>(host, 'dialog button[type="submit"]');
    expect(submit.disabled).toBe(false);
    act(() => {
      submit.click();
      submit.click();
    });
  });
  await vi.waitFor(() => expect(host.querySelector('dialog[open]')).toBeNull());
  expect(f.commit).toHaveBeenCalledOnce();
  expect(f.placement.mock.calls[1]![0]).toMatchObject({ startBeat: 0 });
  expect(f.band[0]).toHaveLength(4);
  expect(f.band[1]).toHaveLength(2);
  expect(f.overdubs[0]).toHaveLength(1);
  expect(host.activeElement).toBe(score);
  expect(f.playback).not.toHaveBeenCalled();
});

it('keeps single-file audio routing and rejects a mixed transfer before any handler acts', async () => {
  const f = setup();
  mount(document, <ClipsPanel />);
  window.blueAPI.importAudioClip = f.audio as typeof window.blueAPI.importAudioClip;
  const target = f.bin(document, f.chorus);
  const data = new DataTransfer();
  data.items.add(new File(['audio'], 'sound.wav', { type: 'audio/wav' }));
  drag(target, 'dragover', data);
  drag(target, 'drop', data);
  await vi.waitFor(() => expect(f.audio).toHaveBeenCalledOnce());
  const mixed = new DataTransfer();
  mixed.items.add(new File(['audio'], 'sound.wav', { type: 'audio/wav' }));
  mixed.setData(BLUE_FILE_MANAGER_DRAG_MIME, 'malformed');
  drag(target, 'dragover', mixed);
  drag(target, 'drop', mixed);
  expect(f.audio).toHaveBeenCalledOnce();
  expect(f.commit).not.toHaveBeenCalled();
  expect(f.playback).not.toHaveBeenCalled();
  await expect.element(page.getByText('Choose one transfer source.')).toBeVisible();
});
