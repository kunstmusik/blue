import { act, type ReactNode } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, expect, it, vi } from 'vite-plus/test';
import { commands, page } from 'vite-plus/test/browser';
import {
  AudioClip,
  BlueData,
  GenericScore,
  Instance,
  TimeDuration,
  TimePosition,
  TrackLayerGroup,
  previewClipPlacement,
} from '@blue/data';
import {
  createProjectEditorSnapshot,
  type ClipPlacementPreviewRequest,
  type ScoreObjectEditorTargetSnapshot,
} from '../../shared/project-editor';
import { applyClipsPatch } from '../../shared/project-editor/patch-clips';
import type {
  LibraryBrowseNode,
  LibraryTransferPreviewRequest,
} from '../../shared/unified-library';
import type { ProjectHistoryCommitRequest } from '../../shared/project-history';
import { BLUE_FILE_MANAGER_DRAG_MIME } from '../../shared/file-manager';
import { LibraryTree } from '../components/libraries/LibraryTree';
import { BLUE_LIBRARY_DRAG_MIME } from '../components/libraries/library-drag-drop';
import SoundObjectLibraryPanel from '../components/workbench/panels/SoundObjectLibraryPanel';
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
        item: { displayName: 'Library phrase' },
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
  const audio = vi.fn(async () => ({ status: 'cancelled' }));
  const api = {
    commitProjectHistory: commit,
    previewClipPlacement: placement,
    requestClipPlayback: playback,
    previewLibraryTransfer: libraryPreview,
    applyLibraryTransfer: libraryApply,
    importAudioClip: audio,
    setLibraryClipboard: vi.fn(async () => true),
    captureScoreSoundObjectClipboard: vi.fn(async () => ({
      ok: true,
      value: {
        operation: 'copy',
        source: { kind: 'buffer', clipboardId: 'score-export', libraryType: 'soundObject' },
        capturedAt: 0,
      },
    })),
    readScoreObjectXml: vi.fn(
      async (target: ScoreObjectEditorTargetSnapshot) =>
        createProjectEditorSnapshot(data, null, sessionId, documentId, {
          includeSerializedXml: true,
        })
          .score!.layerGroups.flatMap((group) => group.layers.flatMap((layer) => layer.items))
          .find((item) => item.objectId === target.selectionId)?.serializedXml ?? null,
    ),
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
    definition,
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
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it('uses both detached Library Copy menus and reports the actual outcome of each drag', async () => {
  const f = setup();
  const host = detachedDocument();
  const selectUser = vi.fn();
  const openProjectItem = vi
    .spyOn(useLibraryStore.getState(), 'openEditor')
    .mockResolvedValue(undefined);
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
  Object.assign(f.api, {
    browseLibraries: vi.fn(async () => ({
      ok: true,
      value: { children: [project], contentRevision: 1 },
    })),
    onLibraryChanged: vi.fn(() => () => {}),
  });
  mount(
    host,
    <>
      <LibraryTree
        label="Libraries"
        nodes={[user]}
        onSelect={selectUser}
        onCopy={(node) => {
          void useLibraryStore.getState().captureClipboard(node, 'copy');
        }}
      />
      <SoundObjectLibraryPanel />
    </>,
  );
  mount(document, <ClipsPanel />);
  const trees = ['Libraries', 'Project SoundObjects'].map((label) =>
    query(host, `[role="tree"][aria-label="${label}"]`),
  );
  await vi.waitFor(() =>
    expect(host.querySelectorAll('[role="treeitem"][draggable=true]')).toHaveLength(2),
  );
  const bin = f.body(document, f.chorus, f.drumAddress);
  for (const [index, tree] of trees.entries()) {
    press(tree, 'ArrowDown');
    expect(tree.getAttribute('aria-activedescendant')).toBeTruthy();
    press(tree, 'F10', { shiftKey: true });
    await vi.waitFor(() => expect(host.querySelector('[role="menu"]')).not.toBeNull());
    expect(document.querySelector('[role="menu"]')).toBeNull();
    const copy = Array.from(host.querySelectorAll<HTMLElement>('[role="menuitem"]')).find(
      (item) => item.textContent === 'Copy',
    )!;
    act(() => copy.focus());
    await vi.waitFor(() => commands.pressPopoutKey('clip-transfers-test', 'ArrowDown'));
    act(() => copy.focus());
    await vi.waitFor(() => commands.pressPopoutKey('clip-transfers-test', 'Enter'));
    expect(selectUser).not.toHaveBeenCalled();
    expect(openProjectItem).not.toHaveBeenCalled();
    await vi.waitFor(() => expect(f.api.setLibraryClipboard).toHaveBeenCalledTimes(index + 1));
    press(bin, 'v', { ctrlKey: true });
    await vi.waitFor(() => expect(f.libraryApply).toHaveBeenCalledTimes(index + 1));
    const request = f.libraryPreview.mock.calls[index]![0];
    expect(request.source.kind).toBe('clipboard');
    expect(request).not.toHaveProperty('mode');
  }
  const previousClipboard = useSoundObjectClipboardIntent.getState().latest;
  const feedback = (tree: HTMLElement) => tree.querySelector('[role="status"]')?.textContent ?? '';
  for (const [index, tree] of trees.entries()) {
    const source = tree.querySelector<HTMLElement>('[role="treeitem"][draggable=true]')!;
    const target = f.bin(document, f.chorus, index ? f.bassAddress : f.hitAddress);
    const transfer = new DataTransfer();
    prepare(source);
    drag(source, 'dragstart', transfer);
    drag(target, 'dragover', transfer);
    expect(target.dataset.clipTransferTarget).toBe('true');
    drag(target, 'drop', transfer);
    drag(source, 'dragend', transfer);
    drag(target, 'drop', transfer);
    await vi.waitFor(() => expect(f.libraryApply).toHaveBeenCalledTimes(index + 3));
    await vi.waitFor(() =>
      expect(feedback(tree)).toBe(
        index ? 'Linked Library phrase in Clips.' : 'Copied Library phrase to Clips.',
      ),
    );
  }
  const target = f.bin(document, f.verse, f.drumAddress);
  const projectSource = query(host, '[data-library-node-id="project-source"]');
  for (const dropEffect of ['move', 'copy'] as const) {
    const unclaimed = new DataTransfer();
    prepare(projectSource);
    drag(projectSource, 'dragstart', unclaimed);
    drag(target, 'dragover', unclaimed);
    expect(target.dataset.clipTransferTarget).toBe('true');
    expect(document.querySelector('[role="status"]')?.textContent).toContain(
      'Link Project SoundObject',
    );
    // Chromium only exposes the OS drop effect on a real native drag end.
    Object.defineProperty(unclaimed, 'dropEffect', { value: dropEffect });
    drag(projectSource, 'dragend', unclaimed);
    expect(feedback(trees[1]!)).toBe('Drag ended');
    expect(target.dataset.clipTransferTarget).toBeUndefined();
    expect(f.libraryPreview).toHaveBeenCalledTimes(4);
    expect(f.libraryApply).toHaveBeenCalledTimes(4);
    expect(f.commit).not.toHaveBeenCalled();
    expect(useSoundObjectClipboardIntent.getState().latest).toBe(previousClipboard);
  }

  const source = trees[0]!.querySelector<HTMLElement>('[role="treeitem"][draggable=true]')!;
  const invalid = new DataTransfer();
  prepare(source);
  drag(source, 'dragstart', invalid);
  invalid.setData(
    BLUE_LIBRARY_DRAG_MIME,
    invalid.getData(BLUE_LIBRARY_DRAG_MIME).replace('soundObject', 'instrument'),
  );
  drag(target, 'dragover', invalid);
  drag(target, 'drop', invalid);
  drag(source, 'dragend', invalid);
  expect(feedback(trees[0]!)).toContain('The dragged item is unavailable.');
  expect(feedback(trees[1]!)).toBe('');
  expect(f.libraryPreview).toHaveBeenCalledTimes(4);
  expect(f.libraryApply).toHaveBeenCalledTimes(4);

  act(() => f.body(document, f.verse, f.hitAddress).focus());
  expect(feedback(trees[0]!)).toContain('The dragged item is unavailable.');
  const refused = new DataTransfer();
  f.libraryPreview.mockResolvedValueOnce({
    ok: true,
    value: {
      previewToken: 'blocked',
      requestedMode: 'independent',
      canApply: false,
      item: { displayName: 'Library phrase' },
      blockingReasons: ['The Library recording is unavailable.'],
    },
  } as Awaited<ReturnType<typeof f.libraryPreview>>);
  prepare(source);
  drag(source, 'dragstart', refused);
  drag(target, 'dragover', refused);
  drag(target, 'drop', refused);
  drag(source, 'dragend', refused);
  await vi.waitFor(() => expect(feedback(trees[0]!)).toBe('The Library recording is unavailable.'));
  expect(document.querySelector('[role="status"]')?.textContent).toBe(
    'The Library recording is unavailable.',
  );
  expect(f.libraryApply).toHaveBeenCalledTimes(4);
  act(() => bin.focus());
  expect(document.querySelector('[role="status"]')?.textContent).toBe(
    'The Library recording is unavailable.',
  );
  expect(feedback(trees[0]!)).toBe('The Library recording is unavailable.');

  const cancelled = new DataTransfer();
  prepare(source);
  drag(source, 'dragstart', cancelled);
  drag(target, 'dragover', cancelled);
  press(bin, 'Escape');
  drag(source, 'dragend', cancelled);
  expect(feedback(trees[0]!)).toContain('Drag cancelled');
  expect(f.libraryApply).toHaveBeenCalledTimes(4);
  expect(useSoundObjectClipboardIntent.getState().latest).toBe(previousClipboard);
  press(bin, 'F10', { shiftKey: true });
  await menuCommand(document, 'Paste Independent Copy');
  await vi.waitFor(() => expect(f.libraryApply).toHaveBeenCalledTimes(5));
  expect(f.libraryPreview.mock.calls.at(-1)![0].mode).toBe('independent');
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

it('uses the named Move to bin and Copy to bin commands and focuses the completed destination', async () => {
  const f = setup();
  mount(document, <ClipsPanel />);
  const source = f.body(document, f.verse);
  press(source, 'F10', { shiftKey: true });
  await menuCommand(document, 'Move to bin');
  await page.getByRole('combobox', { name: 'Scene' }).click();
  await page.getByRole('option', { name: 'Verse', exact: true }).click();
  await page.getByRole('combobox', { name: 'Track' }).click();
  await page.getByRole('option', { name: 'Band / Bass', exact: true }).click();
  await expect.element(page.getByText('This is the source bin.')).toBeVisible();
  await expect.element(page.getByRole('button', { name: 'Move', exact: true })).toBeDisabled();
  expect(f.commit).not.toHaveBeenCalled();
  await page.getByRole('combobox', { name: 'Scene' }).click();
  await page.getByRole('option', { name: 'Chorus', exact: true }).click();
  await page.getByRole('combobox', { name: 'Track' }).click();
  await page.getByRole('option', { name: 'Overdubs / Bass', exact: true }).click();
  await expect
    .element(page.getByText('Move to Chorus / Overdubs / Bass, replacing Stop.'))
    .toBeVisible();
  await page.getByRole('button', { name: 'Move', exact: true }).click();
  const destination = f.body(document, f.chorus, f.hitAddress);
  await vi.waitFor(() => expect(document.activeElement).toBe(destination));
  press(destination, 'F10', { shiftKey: true });
  await menuCommand(document, 'Copy to bin');
  await page.getByRole('combobox', { name: 'Scene' }).click();
  await page.getByRole('option', { name: 'Verse', exact: true }).click();
  await page.getByRole('combobox', { name: 'Track' }).click();
  await page.getByRole('option', { name: 'Band / Bass', exact: true }).click();
  await page.getByRole('button', { name: 'Copy', exact: true }).click();
  await vi.waitFor(() => expect(document.activeElement).toBe(source));
  expect(f.commit.mock.calls.map(([request]) => request.label)).toEqual(['Move clip', 'Copy clip']);
  expect(f.clips.getCell(f.verse.id, f.bassAddress.groupId, f.bassAddress.trackId)).toMatchObject({
    kind: 'clip',
    item: expect.anything(),
  });
  expect(f.playback).not.toHaveBeenCalled();
});

it('copies linked and synced material from detached Score by clipboard and by the same-Track command', async () => {
  const f = setup();
  const host = detachedDocument();
  const time = f.data.getScore().getTimeContext();
  const link = new Instance();
  link.setSoundObject(f.definition);
  link.setLibraryId(f.libraryId);
  link.setName('Score motif');
  link.setStartTime(TimePosition.beats(1));
  link.setSubjectiveDuration(TimeDuration.beats(3));
  const audio = new AudioClip();
  audio.setName('Score excerpt');
  audio.setAudioFile('recordings/take.wav');
  audio.setAudioDuration(12);
  audio.setReverse(true);
  audio.editTiming(time, { kind: 'fitBpm', bpm: 120, startSeconds: 2, endSeconds: 5 });
  audio.setStartTime(TimePosition.beats(2));
  act(() => {
    f.definition.setScoreText('i1 0 1 440 0.1');
    f.band[1]!.push(link);
    f.band[0]!.push(audio);
    f.edit();
  });
  mount(document, <ClipsPanel />);
  mount(host, <ScorePanel />);

  async function copyToClipsFromMenu(source: HTMLElement, track: string) {
    press(source, 'F10', { shiftKey: true });
    await menuCommand(host, 'Copy to Clips…');
    const targetTrack = query<HTMLButtonElement>(host, 'dialog [aria-label="Track"]');
    expect(targetTrack.disabled).toBe(true);
    expect(targetTrack.textContent).toBe(track);
    press(query(host, 'dialog [aria-label="Scene"]'), 'Enter');
    await vi.waitFor(() => {
      const option = Array.from(host.querySelectorAll<HTMLElement>('[role="option"]')).find(
        (entry) => entry.textContent === 'Chorus',
      );
      expect(option).toBeDefined();
      act(() => option!.click());
    });
    act(() => query<HTMLButtonElement>(host, 'dialog button[type="submit"]').click());
  }

  for (const [index, { item, track, clipboardTarget, menuTarget }] of [
    { item: link, track: 'Band / Bass', clipboardTarget: f.hitAddress, menuTarget: f.bassAddress },
    {
      item: audio,
      track: 'Band / Drums',
      clipboardTarget: f.bassAddress,
      menuTarget: f.drumAddress,
    },
  ].entries()) {
    const source = query(host, `[aria-label="${item.getName()}, Track item actions"]`);
    const objectId = source.dataset.trackItemActions!;
    act(() => useScoreSelectionStore.getState().select(objectId, false));
    press(source, 'c', { ctrlKey: true });
    press(f.body(document, f.verse, clipboardTarget), 'v', { ctrlKey: true });
    await vi.waitFor(() => expect(f.commit).toHaveBeenCalledTimes(index * 2 + 1));
    expect(f.commit.mock.calls[index * 2]![0].patches[0]!.clips).toMatchObject({
      type: 'pasteClip',
    });
    const priorClipboard = useScoreSelectionStore.getState().clipboard;
    await copyToClipsFromMenu(source, track);
    await vi.waitFor(() => expect(f.commit).toHaveBeenCalledTimes(index * 2 + 2));
    expect(f.commit.mock.calls[index * 2 + 1]![0].patches[0]!.clips).toMatchObject({
      type: 'copyScore',
      source: { objectId },
    });
    expect(useScoreSelectionStore.getState().clipboard).toBe(priorClipboard);
    for (const [scene, address] of [
      [f.verse, clipboardTarget],
      [f.chorus, menuTarget],
    ] as const) {
      const slot = f.clips.getCell(scene.id, address.groupId, address.trackId);
      expect(slot).toMatchObject({ kind: 'clip', mode: 'oneShot' });
      if (slot?.kind !== 'clip') throw new Error('Missing copied material');
      expect(slot.item).not.toBe(item);
      expect(slot.item.getStartTime().toBeats(time)).toBe(0);
      expect(slot.item.getSubjectiveDuration()).toEqual(item.getSubjectiveDuration());
      if (slot.item instanceof Instance) {
        expect(slot.item.getSoundObject()).toBe(f.definition);
        expect(slot.item.getName()).toBe('Score motif');
      } else if (slot.item instanceof AudioClip) {
        expect(slot.item.getAudioFile()).toBe(audio.getAudioFile());
        expect(slot.item.getExcerpt()).toEqual(audio.getExcerpt());
        expect(slot.item.isReverse()).toBe(true);
      } else throw new Error('Copied material has the wrong type');
    }
  }
  expect(f.band[1]).toContain(link);
  expect(f.band[0]).toContain(audio);
  expect(link.getStartTime().toBeats(time)).toBe(1);
  expect(audio.getStartTime().toBeats(time)).toBe(2);
  expect(f.playback).not.toHaveBeenCalled();
});

it('abandons a hovered scene on source beforeunload and retains a separately claimed preview', async () => {
  const f = setup();
  act(() => {
    f.scoreItem.setStartTime(TimePosition.beats(256));
    f.edit();
  });
  const host = detachedDocument();
  mount(host, <ClipsPanel />);
  mount(document, <ScorePanel />);
  const scene = query(host, '[title="Drag scene Chorus"]');
  const score = query(
    document,
    `[data-track-layer-group][data-group-id="${f.drumAddress.groupId}"]`,
  );
  const rect = score.getBoundingClientRect();
  const scroller = query(document, '.score-timeline-scroll');
  act(() => {
    scroller.scrollLeft = 240;
    scroller.dispatchEvent(new Event('scroll'));
  });
  expect(scroller.scrollLeft).toBe(240);
  const visibleLeft = scroller.getBoundingClientRect().left;
  const point = { clientX: visibleLeft + 5, clientY: rect.y + 5 };

  const cancelled = new DataTransfer();
  drag(scene, 'dragstart', cancelled);
  drag(score, 'dragover', cancelled, point);
  const feedback = score.querySelector<HTMLElement>('[role="status"]')!;
  expect(feedback.textContent).toContain('Place scene at beat');
  expect(feedback.getBoundingClientRect().left).toBeGreaterThanOrEqual(visibleLeft);
  act(() => host.defaultView!.dispatchEvent(new host.defaultView!.Event('beforeunload')));
  drag(score, 'drop', cancelled, point);
  expect(document.querySelector('dialog[open]')).toBeNull();
  expect(f.placement).not.toHaveBeenCalled();

  const claimed = new DataTransfer();
  drag(scene, 'dragstart', claimed);
  drag(score, 'dragover', claimed, point);
  await act(async () => {
    drag(score, 'drop', claimed, point);
    host.defaultView!.dispatchEvent(new host.defaultView!.Event('beforeunload'));
  });
  await vi.waitFor(() => {
    expect(document.querySelector('dialog[open]')).not.toBeNull();
    expect(f.placement).toHaveBeenCalledOnce();
  });
  expect(f.commit).not.toHaveBeenCalled();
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
  const pointerPlan = (await f.placement.mock.results[1]!.value).preview;
  act(() => query<HTMLButtonElement>(host, 'dialog [data-cancel]').click());
  await vi.waitFor(() => expect(host.querySelector('dialog[open]')).toBeNull());
  expect(host.activeElement).toBe(score);
  expect(f.commit).not.toHaveBeenCalled();

  act(() =>
    useProjectStore.setState((state) => ({
      transport: { ...state.transport, renderStartTime: 96 },
    })),
  );
  const sceneActions = query(document, '[aria-label="Verse, scene actions"]');
  press(sceneActions, 'F10', { shiftKey: true });
  await menuCommand(document, 'Place in Score');
  const beat = page.getByRole('spinbutton', { name: 'Insertion beat' });
  await expect.element(beat).toHaveValue(96);
  await beat.fill('0');
  await page.getByRole('button', { name: 'Refresh Preview' }).click();
  const confirmation = page.getByRole('button', { name: 'Place in Score', exact: true });
  await expect.element(confirmation).toBeEnabled();
  const keyboardPlan = (await f.placement.mock.results.at(-1)!.value).preview;
  expect(keyboardPlan).toEqual(pointerPlan);
  const submit = confirmation.element() as HTMLButtonElement;
  act(() => {
    submit.click();
    submit.click();
  });
  await vi.waitFor(() => expect(document.querySelector('dialog[open]')).toBeNull());
  expect(f.commit).toHaveBeenCalledOnce();
  expect(f.placement.mock.calls[1]![0]).toMatchObject({ startBeat: 0 });
  expect(f.band[0]).toHaveLength(4);
  expect(f.band[1]).toHaveLength(2);
  expect(f.overdubs[0]).toHaveLength(1);
  expect(document.activeElement).toBe(sceneActions);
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
