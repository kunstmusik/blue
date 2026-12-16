import { useLibraryStore } from '../stores/library-store';
import { act, useState } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { toast, Toaster } from 'sonner';
import { afterEach, beforeEach, expect, it, vi } from 'vite-plus/test';
import { commands, page, userEvent } from 'vite-plus/test/browser';
import {
  AudioClip,
  BlueData,
  LiveObject,
  LiveObjectBins,
  LiveObjectSet,
  PianoRoll,
  TimeDuration,
  TimePosition,
  TrackLayerGroup,
  previewClipPlacement,
} from '@blue/data';
import {
  createEmptyProjectEditorSnapshot,
  createScoreObjectPropertiesTarget,
  resolveEditorTarget,
  applyProjectDocumentPatch,
  createProjectEditorSnapshot,
  createScoreObjectEditorDocument,
  type ClipPlacementPreviewRequest,
  type TrackLayerGroupSnapshot,
} from '../../shared/project-editor';
import type {
  ClipEligibilityRequest,
  ClipEligibilityResult,
  ClipPlaybackStatus,
  SharedPlaybackStatus,
} from '../../shared/clip-playback';
import {
  BLUE_FILE_MANAGER_DRAG_MIME,
  serializeFileManagerDragPayload,
  type AudioClipImportIntent,
  type AudioClipImportResult,
} from '../../shared/file-manager';
import { PROJECT_MESSAGES_TAB } from '../../shared/xml-diagnostics';
import { useWorkbenchStore } from '../stores/workbench-store';
import { useOutputStore } from '../stores/output-store';
import MainToolbar from '../components/menu-bar/MainToolbar';
import ClipsPanel from '../components/workbench/panels/ClipsPanel';
import { ClipsDialog } from '../components/workbench/panels/clips/ClipsDialog';
import ScorePanel from '../components/workbench/panels/ScorePanel';
import ScoreObjectPropertiesPanel from '../components/workbench/panels/ScoreObjectPropertiesPanel';
import ScoreObjectEditorPanel from '../components/workbench/panels/ScoreObjectEditorPanel';
import LiveSpaceTab from '../components/workbench/panels/blue-live/LiveSpaceTab';
import TrackLayerGroupCanvas from '../components/workbench/panels/score/layer-groups/TrackLayerGroupCanvas';
import {
  clearActiveFileManagerDragPayload,
  writeFileManagerDragPayload,
} from '../components/workbench/panels/tools/file-manager/file-manager-drag-drop';
import { applyClipsPatch } from '../../shared/project-editor/patch-clips';
import { useScoreSelectionStore } from '../stores/score-selection-store';
import { HostDocumentContext } from '../hooks/use-host-document';
import {
  acceptProjectDocumentRevision,
  getProjectDocumentRevision,
  handleProjectHistoryBoundary,
  handleProjectHistoryRelease,
  useProjectStore,
} from '../stores/project-store';
import { settleHistoryEditors } from '../lib/history-scope-router';
import { setProjectHistoryProjection } from '../hooks/use-project-history';
import { usePlaybackStore } from '../stores/playback-store';
import '../styles/index.css';

let root: Root | undefined;
let popout: Window | null = null;
const commitProjectHistory = vi.fn();
const requestClipPlayback = vi.fn();
const getClipPlaybackStatus = vi.fn<() => Promise<ClipPlaybackStatus>>();
const acknowledgeHistoryBoundary = vi.fn(async () => {});
let onPlaybackStatus: ((status: ClipPlaybackStatus) => void) | undefined;
let playbackStatusSubscribeCount = 0;
let playbackStatusUnsubscribeCount = 0;

const preview =
  vi.fn<
    (request: ClipPlacementPreviewRequest) => ReturnType<typeof window.blueAPI.previewClipPlacement>
  >();
function group(id: string, name: string, withTrack = true): TrackLayerGroupSnapshot {
  const layers = withTrack
    ? [
        {
          layerId: 'track-' + id,
          name: 'Lead',
          height: 48,
          backgroundColor: 0,
          items: [],
          layerKind: 'track' as const,
          instrument: null,
        },
      ]
    : [];
  return {
    groupType: 'track',
    groupId: id,
    name,
    layers,
    defaultHeightIndex: 0,
    isOpenableContainer: false,
    layerCount: layers.length,
  };
}
function mount(host = document, content = <ClipsPanel />) {
  const node = host.createElement('div');
  node.style.height = '100vh';
  node.style.width = '100vw';
  host.body.appendChild(node);
  root = createRoot(node);
  act(() =>
    root!.render(
      <HostDocumentContext.Provider value={host}>{content}</HostDocumentContext.Provider>,
    ),
  );
}
function load(groups: TrackLayerGroupSnapshot[]) {
  const snapshot = createEmptyProjectEditorSnapshot();
  useProjectStore.getState().setProjectInfo({
    ...snapshot,
    sessionId: 21,
    documentId: 'clips',
    loaded: true,
    score: { ...useProjectStore.getState().score, layerGroups: groups },
    clips: {
      scenes: [
        {
          id: 'verse',
          name: 'Verse',
          color: '#bc8013',
          cells: [{ kind: 'stop', groupId: 'bass', trackId: 'track-bass' }],
        },
        { id: 'chorus', name: 'Chorus', color: '#124578', cells: [] },
      ],
    },
  });
}

beforeEach(() => {
  useProjectStore.getState().clearProject();
  useOutputStore.setState({ tabs: {}, tabOrder: [], activeTabId: null });
  commitProjectHistory.mockReset();
  preview.mockReset();
  usePlaybackStore.getState().reset();
  commitProjectHistory.mockResolvedValue({ status: 'committed' });
  acknowledgeHistoryBoundary.mockClear();
  requestClipPlayback.mockReset().mockResolvedValue({ ok: true });
  getClipPlaybackStatus.mockReset().mockImplementation(async () => ({
    documentId: null,
    sessionId: useProjectStore.getState().sessionId,
    performanceId: null,
    sequence: 0,
    playingClipIds: [],
  }));
  playbackStatusSubscribeCount = 0;
  playbackStatusUnsubscribeCount = 0;
  vi.stubGlobal('blueAPI', {
    commitProjectHistory,
    previewClipPlacement: preview,
    requestClipPlayback,
    acknowledgeHistoryBoundary,
    getClipPlaybackStatus,
    onClipPlaybackStatus: (listener: (status: ClipPlaybackStatus) => void) => {
      playbackStatusSubscribeCount++;
      onPlaybackStatus = listener;
      return () => {
        playbackStatusUnsubscribeCount++;
        if (onPlaybackStatus === listener) onPlaybackStatus = undefined;
      };
    },
  });
});
afterEach(() => {
  act(() => root?.unmount());
  root = undefined;
  popout?.close();
  popout = null;
  document.body.replaceChildren();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  useScoreSelectionStore.getState().clearSelection();
  useScoreSelectionStore.getState().clearClipboard();
  useProjectStore.getState().clearProject();
});

it('shows scenes without Tracks and adds through the existing Score actions', async () => {
  load([]);
  mount();
  await expect.element(page.getByRole('button', { name: 'Create Scene' })).toBeVisible();
  const add = page.getByRole('button', { name: 'Add Track Layer' });
  const apply = vi
    .spyOn(useProjectStore.getState(), 'applyProjectDocumentPatch')
    .mockResolvedValue();
  await add.click();
  expect(apply).toHaveBeenCalledWith(
    { score: { type: 'addLayerGroup', groupType: 'track' } },
    expect.objectContaining({ label: expect.any(String) }),
  );
  act(() => load([group('empty', 'Existing', false)]));
  const addLayer = vi.spyOn(useProjectStore.getState(), 'addLayer').mockImplementation(() => {});
  await add.click();
  expect(addLayer).toHaveBeenCalledWith('empty', 0);
  expect(commitProjectHistory).not.toHaveBeenCalled();
  apply.mockRestore();
  addLayer.mockRestore();
});

it('navigates same-named Tracks and opens their keyboard menus before abandoning a replaced project', async () => {
  load([group('synth', 'Synths'), group('bass', 'Basses')]);
  mount();
  const grid = page.getByRole('grid', { name: 'Clips' });
  await expect.element(grid).toBeVisible();
  expect(grid.element().getBoundingClientRect().width).toBeLessThanOrEqual(1280);
  const row = page.getByRole('button', { name: 'Verse, scene actions' });
  const launch = page.getByRole('button', { name: 'Launch scene Verse', exact: true });
  await expect.element(launch).toHaveAttribute('tabindex', '0');
  await expect.element(row).toHaveAttribute('tabindex', '-1');
  (launch.element() as HTMLElement).focus();
  await userEvent.keyboard('{ArrowDown}');
  await expect.element(page.getByRole('button', { name: 'Launch scene Chorus' })).toHaveFocus();
  await userEvent.keyboard('{ArrowUp}{ArrowRight}');
  await expect.element(row).toHaveFocus();
  await expect.element(row).toHaveAttribute('tabindex', '0');
  await expect.element(launch).toHaveAttribute('tabindex', '-1');
  await userEvent.keyboard('{ArrowRight}');
  const firstBin = page.getByRole('button', { name: 'Verse, Synths / Lead, Keep Playing' });
  await expect.element(firstBin).toHaveFocus();
  await userEvent.keyboard('{ArrowLeft}');
  await expect.element(row).toHaveFocus();
  await userEvent.keyboard('{ArrowLeft}');
  await expect.element(launch).toHaveFocus();
  await userEvent.keyboard('{End}');
  const stop = page.getByRole('button', { name: 'Verse, Basses / Lead, Stop' });
  expect(document.activeElement).toBe(stop.element());
  await userEvent.keyboard('{Shift>}{F10}{/Shift}');
  await expect.element(page.getByRole('menu', { name: 'New SoundObject' })).toBeVisible();
  await expect.element(page.getByRole('menuitem', { name: 'PianoRoll' })).toBeVisible();
  await expect.element(page.getByRole('menuitem', { name: 'Clear slot' })).not.toBeInTheDocument();
  await userEvent.keyboard('{Escape}');
  await vi.waitFor(() => expect(document.activeElement).toBe(stop.element()));
  await userEvent.keyboard('{ArrowDown}');
  expect(document.activeElement?.getAttribute('aria-label')).toBe(
    'Chorus, Basses / Lead, Keep Playing',
  );
  (row.element() as HTMLElement).focus();
  await userEvent.keyboard('{Enter}');
  await page.getByRole('menuitem', { name: 'Delete scene' }).click();
  await expect.element(page.getByRole('dialog', { name: 'Delete scene?' })).toBeVisible();
  act(() =>
    useProjectStore.getState().setProjectInfo({
      ...createEmptyProjectEditorSnapshot(),
      sessionId: 22,
      documentId: 'another',
      loaded: true,
    }),
  );
  await expect.element(page.getByRole('dialog')).not.toBeInTheDocument();
  expect(commitProjectHistory).not.toHaveBeenCalled();
});

it.each(['main', 'detached'])(
  'restores focus owned by Clips when replacing the project in the %s host',
  async (hostKind) => {
    const windowName = 'clips-replacement-focus';
    if (hostKind === 'detached') {
      popout = window.open('about:blank', windowName, 'popup,width=850,height=700');
      expect(popout).toBeTruthy();
    }
    const host = popout?.document ?? document;
    if (popout) {
      for (const style of document.head.querySelectorAll('style, link[rel="stylesheet"]'))
        host.head.appendChild(style.cloneNode(true));
    }
    load([group('synth', 'Synths')]);
    mount(
      host,
      <>
        <button type="button" id="another-panel">
          Another panel
        </button>
        <ClipsPanel />
      </>,
    );

    const sceneButton = (name: string) =>
      host.querySelector<HTMLButtonElement>(`[aria-label="${name}, scene actions"]`)!;
    const replaceProject = (sessionId: number, name?: string) =>
      act(() =>
        useProjectStore.getState().setProjectInfo({
          ...createEmptyProjectEditorSnapshot(),
          sessionId,
          documentId: 'replacement-' + sessionId,
          loaded: true,
          clips: {
            scenes: name ? [{ id: name, name, color: '#124578', cells: [] }] : [],
          },
        }),
      );

    act(() => sceneButton('Chorus').focus());
    expect(host.activeElement).toBe(sceneButton('Chorus'));
    replaceProject(22, 'Bridge');
    expect(host.activeElement).toBe(sceneButton('Bridge'));

    act(() =>
      sceneButton('Bridge').dispatchEvent(
        new host.defaultView!.KeyboardEvent('keydown', { key: 'Enter', bubbles: true }),
      ),
    );
    const remove = [...host.querySelectorAll<HTMLElement>('[role="menuitem"]')].find(
      (item) => item.textContent === 'Delete scene',
    )!;
    act(() => remove.click());
    const dialog = host.querySelector<HTMLElement>('[role="dialog"][aria-modal="true"]')!;
    expect(dialog.contains(host.activeElement)).toBe(true);
    expect(host.activeElement?.textContent).toBe('Cancel');
    act(() => dialog.parentElement!.click());
    expect(host.querySelector('[role="dialog"][aria-modal="true"]')).toBeNull();
    expect(commitProjectHistory).not.toHaveBeenCalled();
    act(() =>
      sceneButton('Bridge').dispatchEvent(
        new host.defaultView!.KeyboardEvent('keydown', { key: 'Enter', bubbles: true }),
      ),
    );
    act(() =>
      [...host.querySelectorAll<HTMLElement>('[role="menuitem"]')]
        .find((item) => item.textContent === 'Delete scene')!
        .click(),
    );
    replaceProject(23);
    expect(host.querySelector('[role="dialog"][aria-modal="true"]')).toBeNull();
    expect(host.activeElement?.textContent).toBe('Create Scene');

    const elsewhere = host.querySelector<HTMLButtonElement>('#another-panel')!;
    act(() => elsewhere.focus());
    replaceProject(24, 'Outro');
    expect(host.activeElement).toBe(elsewhere);
    expect(commitProjectHistory).not.toHaveBeenCalled();
  },
);

it.each(['main', 'detached'])(
  'preserves the keyboard focus owner when Tracks or scenes disappear in the %s host',
  async (hostKind) => {
    const windowName = 'clips-deletion-focus';
    if (hostKind === 'detached') {
      popout = window.open('about:blank', windowName, 'popup,width=850,height=700');
      expect(popout).toBeTruthy();
    }
    const host = popout?.document ?? document;
    if (popout) {
      for (const style of document.head.querySelectorAll('style, link[rel="stylesheet"]'))
        host.head.appendChild(style.cloneNode(true));
    }
    const synth = group('synth', 'Synths');
    const bass = group('bass', 'Basses');
    load([synth, bass]);
    mount(
      host,
      <>
        <input aria-label="Score editor" />
        <ClipsPanel />
      </>,
    );

    const target = (label: string) =>
      host.querySelector<HTMLButtonElement>(`[aria-label="${label}"]`)!;
    const removeTracks = (layerGroups: TrackLayerGroupSnapshot[]) =>
      act(() => useProjectStore.setState((state) => ({ score: { ...state.score, layerGroups } })));
    const removeScene = (id: string) =>
      act(() =>
        useProjectStore.setState((state) => ({
          clips: { scenes: state.clips.scenes.filter((scene) => scene.id !== id) },
        })),
      );
    const editor = host.querySelector<HTMLInputElement>('[aria-label="Score editor"]')!;
    const typeInEditor = async (key: string, contents: string) => {
      expect(host.activeElement).toBe(editor);
      if (popout) await vi.waitFor(() => commands.pressPopoutKey(windowName, key));
      else await userEvent.keyboard(key);
      expect(editor.value).toBe(contents);
    };

    act(() => target('Verse, Synths / Lead, Keep Playing').focus());
    act(() => editor.focus());
    removeTracks([bass]);
    await typeInEditor('a', 'a');

    act(() => target('Chorus, Basses / Lead, Keep Playing').focus());
    act(() => editor.focus());
    removeScene('chorus');
    await typeInEditor('b', 'ab');

    act(() => target('Verse, Basses / Lead, Stop').focus());
    removeTracks([]);
    expect(host.activeElement).toBe(target('Verse, scene actions'));
    removeScene('verse');
    expect(host.activeElement?.textContent).toBe('Create Scene');
    expect(commitProjectHistory).not.toHaveBeenCalled();
  },
);

it('focuses the canonical new row and a surviving neighbor after deletion', async () => {
  load([group('synth', 'Synths')]);
  const before = useProjectStore.getState().clips.scenes;
  const after = [...before, { id: 'new-id', name: 'Scene 3', color: '#404040', cells: [] }];
  commitProjectHistory.mockImplementationOnce(async () => {
    useProjectStore.setState({ clips: { scenes: after } });
    return { status: 'committed' };
  });
  mount();
  await page.getByRole('button', { name: 'Create Scene' }).click();
  const created = page.getByRole('button', { name: 'Scene 3, scene actions' });
  await vi.waitFor(() =>
    expect(document.activeElement?.getAttribute('aria-label')).toBe('Scene 3, scene actions'),
  );
  await created.click();
  await page.getByRole('menuitem', { name: 'Delete scene' }).click();
  commitProjectHistory.mockImplementationOnce(async () => {
    useProjectStore.setState({ clips: { scenes: before } });
    return { status: 'committed' };
  });
  await page.getByRole('button', { name: 'Delete scene', exact: true }).click();
  await vi.waitFor(() =>
    expect(document.activeElement?.getAttribute('aria-label')).toBe('Chorus, scene actions'),
  );
  expect(commitProjectHistory.mock.calls.map(([request]) => request.patches)).toEqual([
    [{ clips: { type: 'createScene' } }],
    [{ clips: { type: 'removeScene', sceneId: 'new-id' } }],
  ]);
});

it('focuses Create Scene when the final deletion publishes before its commit returns', async () => {
  load([group('synth', 'Synths')]);
  useProjectStore.setState((state) => ({ clips: { scenes: state.clips.scenes.slice(0, 1) } }));
  const commit = Promise.withResolvers<{ status: 'committed' }>();
  commitProjectHistory.mockReturnValueOnce(commit.promise);
  mount();
  await act(() => page.getByRole('button', { name: 'Verse, scene actions', exact: true }).click());
  await act(() => page.getByRole('menuitem', { name: 'Delete scene', exact: true }).click());
  await act(() => page.getByRole('button', { name: 'Delete scene', exact: true }).click());
  const create = page.getByRole('button', { name: 'Create Scene', exact: true });
  await expect.element(create).toHaveAttribute('aria-disabled', 'true');

  act(() => useProjectStore.setState({ clips: { scenes: [] } }));
  expect(document.activeElement).toBe(create.element());
  await act(() => userEvent.keyboard('{Enter}'));
  expect(commitProjectHistory).toHaveBeenCalledTimes(1);

  await act(async () => commit.resolve({ status: 'committed' }));
  await expect.element(create).toBeEnabled();
  expect(document.activeElement).toBe(create.element());
});

it('duplicates on the source Track as soon as the chosen destination is accepted', async () => {
  load([group('synth', 'Synths'), group('bass', 'Basses')]);
  useProjectStore.setState({
    clips: {
      scenes: [
        {
          id: 'verse',
          name: 'Verse',
          color: '#785123',
          cells: [
            {
              kind: 'clip',
              groupId: 'synth',
              trackId: 'track-synth',
              clipId: 'solo',
              name: 'Solo',
              color: '#225588',
              durationBeats: 4,
              itemType: 'PianoRoll',
              editorTarget: {
                selectionId: 'solo',
                selectedObjectType: 'PianoRoll',
                editorObjectType: 'PianoRoll',
                ownerKind: 'clips',
                displayContext: 'clips',
                clips: {
                  sceneId: 'verse',
                  groupId: 'synth',
                  trackId: 'track-synth',
                  clipId: 'solo',
                },
                supportsTimeBehavior: true,
                supportsRepeatPoint: true,
                supportsNoteProcessorChain: true,
              },
              mode: 'oneShot',
            },
          ],
        },
        {
          id: 'chorus',
          name: 'Chorus',
          color: '#805124',
          cells: [{ kind: 'stop', groupId: 'synth', trackId: 'track-synth' }],
        },
      ],
    },
  });
  mount();
  async function chooseDestination() {
    await page
      .getByRole('button', { name: 'Verse, Synths / Lead, Clip Solo, One-shot' })
      .click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Duplicate clip' }).click();
    const reason = 'Clip duplicates stay on the source Track to keep its routing.';
    const track = page.getByRole('combobox', { name: 'Track' });
    await expect.element(track).toBeDisabled();
    await expect.element(track).toHaveAccessibleDescription(reason);
    await expect.element(page.getByText(reason)).toBeVisible();
    expect(commitProjectHistory).not.toHaveBeenCalled();
    const scene = page.getByRole('combobox', { name: 'Scene' });
    await expect.element(scene).toBeVisible();
    expect(scene.element().textContent).not.toContain('Verse');
    await expect.element(page.getByRole('combobox', { name: 'Track' })).toBeDisabled();
    await scene.click();
    await page.getByRole('option', { name: 'Chorus', exact: true }).click();
  }
  await chooseDestination();
  await page.getByRole('button', { name: 'Cancel', exact: true }).click();
  expect(commitProjectHistory).not.toHaveBeenCalled();
  await chooseDestination();
  await page.getByRole('button', { name: 'Duplicate', exact: true }).click();
  await expect.element(page.getByRole('dialog')).not.toBeInTheDocument();
  expect(commitProjectHistory).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({
      documentId: 'clips',
      expectedRevision: 0,
      label: 'Duplicate clip',
      patches: [
        {
          clips: {
            type: 'duplicateClip',
            sceneId: 'verse',
            clipId: 'solo',
            destinationSceneId: 'chorus',
            expected: { kind: 'stop' },
            track: {
              rootGroupId: 'synth',
              trackId: 'track-synth',
              projectSessionId: 21,
              projectRevision: 0,
            },
          },
        },
      ],
    }),
  );
});

it('opens cell actions and edit dialogs in the detached host document', async () => {
  load([group('synth', 'Synths')]);
  popout = window.open('about:blank', 'clips-browser-test', 'popup,width=620,height=400');
  expect(popout).toBeTruthy();
  const host = popout!.document;
  for (const style of document.head.querySelectorAll('style, link[rel="stylesheet"]'))
    host.head.appendChild(style.cloneNode(true));
  mount(host);
  const button = host.querySelector<HTMLButtonElement>('[aria-label="Verse, scene actions"]')!;
  act(() => {
    button.focus();
    button.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
  });
  await vi.waitFor(() => expect(host.querySelector('[role="menu"]')).toBeTruthy());
  expect(document.querySelector('[role="menu"]')).toBeNull();
  const edit = Array.from(host.querySelectorAll<HTMLElement>('[role="menuitem"]')).find(
    (item) => item.textContent === 'Edit scene',
  )!;
  act(() => edit.click());
  await vi.waitFor(() => expect(host.querySelector('dialog[open]')).toBeTruthy());
  expect(document.querySelector('dialog')).toBeNull();
  const cancel = host.querySelector<HTMLButtonElement>('dialog [data-cancel]')!;
  act(() => cancel.click());
  await vi.waitFor(() => expect(host.activeElement).toBe(button));
  act(() => {
    placementFixture([{ name: 'Lead', beats: 2 }], 8);
  });
  const lead = host.querySelector<HTMLButtonElement>(
    '[aria-label="Verse, Band / Lead, Clip Lead, One-shot"]',
  )!;
  act(() => {
    lead.focus();
    lead.dispatchEvent(
      new host.defaultView!.KeyboardEvent('keydown', {
        key: 'F10',
        shiftKey: true,
        bubbles: true,
        cancelable: true,
      }),
    );
  });
  await vi.waitFor(() => expect(host.querySelector('[role="menu"]')).toBeTruthy());
  const place = Array.from(host.querySelectorAll<HTMLElement>('[role="menuitem"]')).find(
    (item) => item.textContent === 'Place in Score',
  )!;
  act(() => place.click());
  await vi.waitFor(() =>
    expect(host.querySelector('dialog[open]')?.textContent).toContain('Beats 8 to 10'),
  );
  expect(preview.mock.calls[0]![0]).toMatchObject({ clipId: 'clip-0', startBeat: 8 });
  act(() => host.querySelector<HTMLButtonElement>('dialog [data-cancel]')!.click());
  await vi.waitFor(() => expect(host.activeElement).toBe(lead));
  expect(document.querySelector('dialog')).toBeNull();
  expect(commitProjectHistory).not.toHaveBeenCalled();
});

function placementFixture(
  parts: { name: string; beats: number; loop?: boolean; audio?: boolean; clipName?: string }[],
  beat = 0,
) {
  const data = new BlueData();
  data.setRenderStartTime(beat);
  const group = new TrackLayerGroup();
  group.setName('Band');
  data.getScore().push(group);
  const clips = data.getClips();
  const scene = clips.addScene();
  clips.renameScene(scene.id, 'Verse');
  const tracks = parts.map((part, i) => {
    const track = group.newLayerAt(i);
    track.setName(part.name);
    const item = part.audio ? new AudioClip() : new PianoRoll();
    item.setName(part.clipName ?? part.name);
    item.setSubjectiveDuration(TimeDuration.beats(part.beats));
    if (item instanceof AudioClip) {
      item.setAudioFile('media/cymbal.wav');
      item.setAudioDuration(12);
    }
    clips.setCell(scene.id, {
      kind: 'clip',
      groupId: group.getUniqueId(),
      trackId: track.getUniqueId(),
      id: 'clip-' + i,
      mode: part.loop ? 'loop' : 'oneShot',
      item,
    });
    return track;
  });
  const stop = group.newLayerAt(tracks.length);
  stop.setName('Stop');
  clips.setCell(scene.id, {
    kind: 'stop',
    groupId: group.getUniqueId(),
    trackId: stop.getUniqueId(),
  });
  group.newLayerAt(tracks.length + 1).setName('Keep');
  function publish(revision: number) {
    const snapshot = createProjectEditorSnapshot(data, null, 23, 'band');
    useProjectStore.getState().setProjectInfo(snapshot);
    acceptProjectDocumentRevision(23, revision);
    useProjectStore.getState().refreshFromCanonical(snapshot, revision !== 0);
  }
  publish(0);
  preview.mockImplementation(async (request) => ({
    ok: true,
    ...request,
    preview: previewClipPlacement(data, request),
  }));
  return { data, tracks, scene, publish };
}

function useCanonicalClipCommits(fixture: ReturnType<typeof placementFixture>) {
  commitProjectHistory.mockImplementation(async (request) => {
    const patch = request.patches[0].clips;
    applyClipsPatch(fixture.data, patch, {
      projectSessionId: 23,
      projectRevision: request.expectedRevision,
    });
    fixture.publish(request.expectedRevision + 1);
    return { status: 'committed' };
  });
}

it('shows a one-bar project grid by default and changes it through project history', async () => {
  const fixture = placementFixture([]);
  useCanonicalClipCommits(fixture);
  mount();
  const grid = page.getByRole('combobox', { name: 'Launch Quantization' });
  await expect.element(grid).toHaveTextContent('1 Bar');
  await grid.click();
  await page.getByRole('option', { name: '1/8', exact: true }).click();
  await expect.element(grid).toHaveTextContent('1/8');
  expect(fixture.data.getClips().launchQuantization).toBe('1/8');
  expect(commitProjectHistory).toHaveBeenCalledTimes(1);
  expect(requestClipPlayback).not.toHaveBeenCalled();
});

it.each(['main', 'detached'])(
  'keeps launch mode independent of quantization in the %s window',
  async (hostKind) => {
    const { host, tabTo, press } = keyboardHost(hostKind, 'clips-launch-mode-keys');
    const fixture = placementFixture([]);
    useCanonicalClipCommits(fixture);
    mount(host);
    const mode = host.querySelector<HTMLElement>('[role="combobox"][aria-label="Launch Mode"]')!;
    const grid = host.querySelector<HTMLElement>(
      '[role="combobox"][aria-label="Launch Quantization"]',
    )!;
    expect(mode).toHaveTextContent('Trigger from Start');
    await tabTo(mode);
    await press('Enter');
    await vi.waitFor(() => expect(host.querySelector('[role="listbox"]')).toBeTruthy());
    await press('Escape');
    expect(host.querySelector('[role="listbox"]')).toBeNull();
    expect(commitProjectHistory).not.toHaveBeenCalled();
    await press('Enter');
    await press('End');
    await press('Enter');
    await vi.waitFor(() => expect(mode).toHaveTextContent('Legato from Project'));
    expect(grid).toHaveTextContent('1 Bar');
    expect(fixture.data.getClips().launchMode).toBe('legatoFromProject');
    expect(commitProjectHistory).toHaveBeenCalledTimes(1);
    expect(requestClipPlayback).not.toHaveBeenCalled();
  },
);

it('selects an occupied body and launches or stops only through the runtime transport', async () => {
  placementFixture([
    { name: 'Lead', beats: 2 },
    { name: '   ', clipName: 'Bassline', beats: 2 },
  ]);
  const open = vi.spyOn(useWorkbenchStore.getState(), 'openPanel').mockImplementation(() => {});
  mount();
  try {
    await expect.element(page.getByRole('columnheader', { name: 'Track 2' })).toBeVisible();
    const body = page.getByRole('button', { name: 'Verse, Band / Lead, Clip Lead, One-shot' });
    await body.click();
    expect(useScoreSelectionStore.getState().selectedObjectTarget?.clips?.clipId).toBe('clip-0');
    expect(open).not.toHaveBeenCalled();
    const launch = page.getByRole('button', { name: 'Launch Lead in Verse on Lead' });
    const button = launch.element() as HTMLButtonElement;
    act(() => button.focus());
    await userEvent.keyboard('{Enter}');
    const repeated = new KeyboardEvent('keydown', {
      key: 'Enter',
      repeat: true,
      bubbles: true,
      cancelable: true,
    });
    act(() => button.dispatchEvent(repeated));
    expect(repeated.defaultPrevented).toBe(true);
    expect(requestClipPlayback).toHaveBeenCalledTimes(1);
    expect(requestClipPlayback).toHaveBeenCalledWith({
      documentId: 'band',
      revision: 0,
      sessionId: 23,
      performanceId: null,
      type: 'launch-clip',
      sceneId: useProjectStore.getState().clips.scenes[0].id,
      clipId: 'clip-0',
    });
    await expect.element(launch).toBeVisible();
    act(() =>
      onPlaybackStatus?.({
        documentId: 'different-project',
        sessionId: 23,
        performanceId: 'perf-other',
        sequence: 1,
        playingClipIds: ['clip-0'],
      }),
    );
    await expect.element(launch).toBeVisible();
    act(() =>
      onPlaybackStatus?.({
        documentId: 'band',
        sessionId: 23,
        performanceId: 'perf-1',
        sequence: 2,
        playingClipIds: ['clip-0'],
      }),
    );
    const stop = page.getByRole('button', { name: 'Stop Lead in Verse on Lead' });
    await stop.click();
    expect(requestClipPlayback).toHaveBeenLastCalledWith(
      expect.objectContaining({ type: 'stop-clip', clipId: 'clip-0', performanceId: 'perf-1' }),
    );
    await expect.element(stop).toBeVisible();
    act(() =>
      onPlaybackStatus?.({
        documentId: 'band',
        sessionId: 23,
        performanceId: 'perf-1',
        sequence: 3,
        playingClipIds: ['clip-0'],
        queuedClipIds: ['clip-0'],
      }),
    );
    const queued = page.getByRole('button', {
      name: 'Cancel queued launch of Lead in Verse on Lead',
    });
    await queued.click();
    expect(requestClipPlayback).toHaveBeenLastCalledWith(
      expect.objectContaining({
        type: 'cancel-launch',
        clipId: 'clip-0',
        performanceId: 'perf-1',
      }),
    );
    act(() =>
      onPlaybackStatus?.({
        documentId: 'band',
        sessionId: 23,
        performanceId: 'perf-1',
        sequence: 4,
        playingClipIds: [],
        clockRunning: true,
        preparing: false,
      }),
    );
    await expect.element(launch).toBeVisible();
    const toastError = vi.spyOn(toast, 'error').mockImplementation(() => '');
    try {
      requestClipPlayback.mockResolvedValueOnce({ ok: false, reason: 'Runtime Score is busy.' });
      await page.getByRole('button', { name: 'Launch scene Verse' }).click();
      expect(requestClipPlayback).toHaveBeenLastCalledWith(
        expect.objectContaining({ type: 'launch-scene', performanceId: 'perf-1' }),
      );
      await vi.waitFor(() =>
        expect(toastError).toHaveBeenCalledWith(
          'Playback failed',
          expect.objectContaining({
            id: 'playback-error',
            description: 'Runtime Score is busy.',
          }),
        ),
      );
      expect(document.querySelector('[role="alert"]:not(:empty)')).toBeNull();
    } finally {
      toastError.mockRestore();
    }
    await body.dblClick();
    expect(open).toHaveBeenCalledWith('ScoreObjectEditorTopComponent');
    expect(commitProjectHistory).not.toHaveBeenCalled();
  } finally {
    open.mockRestore();
  }
});

it.each(['docked', 'detached'])(
  'drops obsolete deferred transport gestures and results from the %s grid',
  async (kind) => {
    const { host } = keyboardHost(kind, 'clips-deferred-transport');
    placementFixture([
      { name: 'Lead', beats: 4 },
      { name: 'Bass', beats: 4 },
    ]);
    mount(host);
    const changePerformance = (sequence: number, performanceId: string) => {
      act(() =>
        onPlaybackStatus?.({
          documentId: 'band',
          sessionId: 23,
          performanceId,
          sequence,
          playingClipIds: ['clip-0'],
          queuedClipIds: ['clip-1'],
        }),
      );
    };
    const click = (label: string) => {
      const button = host.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`);
      expect(button).toBeTruthy();
      act(() => button!.click());
    };
    changePerformance(1, 'first');

    let commit!: (result: unknown) => void;
    commitProjectHistory.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          commit = resolve;
        }),
    );
    click('Add stop marker in Verse on Keep');
    await vi.waitFor(() => expect(commitProjectHistory).toHaveBeenCalledTimes(1));
    click('Launch scene Verse');
    click('Stop Lead in Verse on Lead');
    click('Cancel queued launch of Bass in Verse on Bass');
    click('Stop All Clips');
    changePerformance(2, 'replacement');
    await act(async () => {
      commit({ status: 'committed' });
    });
    expect(requestClipPlayback).not.toHaveBeenCalled();

    const toastError = vi.spyOn(toast, 'error').mockImplementation(() => '');
    try {
      let finish!: (result: unknown) => void;
      requestClipPlayback.mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            finish = resolve;
          }),
      );
      click('Stop All Clips');
      await vi.waitFor(() =>
        expect(requestClipPlayback).toHaveBeenCalledWith(
          expect.objectContaining({ type: 'stop-all', performanceId: 'replacement' }),
        ),
      );
      if (popout) popout.dispatchEvent(new Event('pagehide'));
      else changePerformance(3, 'third');
      await act(async () => {
        finish({ ok: false, reason: 'Obsolete playback error' });
      });
      expect(toastError).not.toHaveBeenCalled();
    } finally {
      toastError.mockRestore();
    }
  },
);

it('shares one status subscription across docked and detached panels and fences late reads on close/reattach', async () => {
  placementFixture([{ name: 'Lead', beats: 2 }]);
  let resolveInitialRead: ((status: ClipPlaybackStatus) => void) | undefined;
  getClipPlaybackStatus.mockImplementationOnce(
    () =>
      new Promise<ClipPlaybackStatus>((resolve) => {
        resolveInitialRead = resolve;
      }),
  );

  // Mount docked panel (registers one push listener and one initial read).
  mount();
  expect(playbackStatusSubscribeCount).toBe(1);
  expect(getClipPlaybackStatus).toHaveBeenCalledTimes(1);

  // Mount detached panel concurrently — reuses the shared store without extra reads/subscriptions.
  popout = window.open('about:blank', 'clips-shared-sub-popout', 'popup,width=850,height=700');
  expect(popout).toBeTruthy();
  const popoutNode = popout!.document.createElement('div');
  popout!.document.body.appendChild(popoutNode);
  const popoutRoot = createRoot(popoutNode);
  try {
    act(() =>
      popoutRoot.render(
        <HostDocumentContext.Provider value={popout!.document}>
          <ClipsPanel />
        </HostDocumentContext.Provider>,
      ),
    );
    expect(playbackStatusSubscribeCount).toBe(1);
    expect(getClipPlaybackStatus).toHaveBeenCalledTimes(1);

    // A newer push arrives before the initial read resolves.
    act(() =>
      onPlaybackStatus?.({
        documentId: 'band',
        sessionId: 23,
        performanceId: 'perf-1',
        sequence: 2,
        playingClipIds: ['clip-0'],
        clockRunning: true,
        preparing: false,
      }),
    );
    await expect
      .element(page.getByRole('button', { name: 'Stop Lead in Verse on Lead' }))
      .toBeVisible();
    expect(
      popout!.document.querySelector('button[aria-label="Stop Lead in Verse on Lead"]'),
    ).toBeTruthy();

    // Late initial read with older sequence (0) must not overwrite sequence 2.
    await act(async () => {
      resolveInitialRead?.({
        documentId: null,
        sessionId: 23,
        performanceId: null,
        sequence: 0,
        playingClipIds: [],
      });
    });
    await expect
      .element(page.getByRole('button', { name: 'Stop Lead in Verse on Lead' }))
      .toBeVisible();

    // Unmount docked panel while detached stays open: subscription stays alive.
    act(() => root?.unmount());
    root = undefined;
    expect(playbackStatusUnsubscribeCount).toBe(0);

    // Reopen docked panel: immediately reflects active state without extra subscription.
    mount();
    expect(playbackStatusSubscribeCount).toBe(1);
    await expect
      .element(page.getByRole('button', { name: 'Stop Lead in Verse on Lead' }))
      .toBeVisible();

    // Close BOTH panels -> drops subscription cleanly.
    act(() => popoutRoot.unmount());
    act(() => root?.unmount());
    root = undefined;
    expect(playbackStatusUnsubscribeCount).toBe(1);

    // Reopen after full close: re-subscribes and reads current owner state.
    let resolveReopenRead: ((status: ClipPlaybackStatus) => void) | undefined;
    getClipPlaybackStatus.mockImplementationOnce(
      () =>
        new Promise<ClipPlaybackStatus>((resolve) => {
          resolveReopenRead = resolve;
        }),
    );
    mount();
    expect(playbackStatusSubscribeCount).toBe(2);
    expect(getClipPlaybackStatus).toHaveBeenCalledTimes(2);

    // A reset push arrives (sequence 4) before the reopen read finishes with stale sequence 3.
    act(() =>
      onPlaybackStatus?.({
        documentId: null,
        sessionId: 23,
        performanceId: null,
        sequence: 4,
        playingClipIds: [],
      }),
    );
    await act(async () => {
      resolveReopenRead?.({
        documentId: 'band',
        sessionId: 23,
        performanceId: 'perf-1',
        sequence: 3,
        playingClipIds: ['clip-0'],
      });
    });
    await expect
      .element(page.getByRole('button', { name: 'Launch Lead in Verse on Lead' }))
      .toBeVisible();

    // A push for sequence 5 starts playback, and changing sessionId clears it immediately.
    act(() =>
      onPlaybackStatus?.({
        documentId: 'band',
        sessionId: 23,
        performanceId: 'perf-2',
        sequence: 5,
        playingClipIds: ['clip-0'],
      }),
    );
    await expect
      .element(page.getByRole('button', { name: 'Stop Lead in Verse on Lead' }))
      .toBeVisible();

    act(() => {
      useProjectStore.getState().setProjectInfo({
        ...createEmptyProjectEditorSnapshot(),
        sessionId: 24,
        documentId: 'band',
        loaded: true,
        score: useProjectStore.getState().score,
        clips: useProjectStore.getState().clips,
      });
    });
    await expect
      .element(page.getByRole('button', { name: 'Launch Lead in Verse on Lead' }))
      .toBeVisible();
  } finally {
    act(() => popoutRoot.unmount());
  }
});

it.each(['main', 'detached'])(
  'executes Track Stop, Stop All Clips, and Cancel queued stop by keyboard independent of cell selection in the %s window',
  async (hostKind) => {
    const { host, tabTo, press } = keyboardHost(hostKind, 'clips-scoped-stop-keys');
    const fixture = placementFixture([
      { name: 'Drums', beats: 4, loop: true },
      { name: 'Bass', beats: 16, loop: true },
    ]);
    const groupId = fixture.data.getClips().getScene(useProjectStore.getState().clips.scenes[0].id)!
      .cells[0]!.groupId;
    const drumsTrackId = fixture.data
      .getClips()
      .getScene(useProjectStore.getState().clips.scenes[0].id)!.cells[0]!.trackId;
    const sceneId = useProjectStore.getState().clips.scenes[0].id;
    mount(host);

    const grid = host.querySelector<HTMLElement>('[role="grid"][aria-label="Clips"]')!;
    expect(grid).toBeTruthy();
    expect(grid.querySelectorAll('[scope="col"]')).toHaveLength(5);
    const drumsHeader = host.querySelector<HTMLElement>('th[scope="col"][aria-label="Drums"]')!;
    expect(drumsHeader).toBeTruthy();

    // Select Bass bin and confirm roving focus works independently of header/toolbar stops.
    const bassBody = host.querySelector<HTMLButtonElement>(
      'button[aria-label="Verse, Band / Bass, Clip Bass, Loop"]',
    )!;
    expect(bassBody).toBeTruthy();
    act(() => {
      bassBody.focus();
      bassBody.click();
    });
    expect(useScoreSelectionStore.getState().selectedObjectTarget?.clips?.clipId).toBe('clip-1');
    await press('ArrowLeft');
    expect(host.activeElement?.getAttribute('aria-label')).toBe(
      'Verse, Band / Drums, Clip Drums, Loop',
    );
    await press('ArrowRight');
    expect(host.activeElement).toBe(bassBody);

    // Sounding performance with both Drums and Bass active.
    act(() =>
      onPlaybackStatus?.({
        documentId: 'band',
        sessionId: 23,
        performanceId: 'perf-1',
        sequence: 1,
        playingClipIds: ['clip-0', 'clip-1'],
        clockRunning: true,
        preparing: false,
      }),
    );

    // Keyboard-focus Track Stop for Drums without changing selected Bass cell.
    const stopDrums = host.querySelector<HTMLButtonElement>('button[aria-label="Stop Drums"]')!;
    expect(stopDrums).toBeTruthy();
    await tabTo(stopDrums);
    await press('Enter');
    expect(requestClipPlayback).toHaveBeenLastCalledWith({
      documentId: 'band',
      sessionId: 23,
      revision: 0,
      performanceId: 'perf-1',
      type: 'stop-track',
      groupId,
      trackId: drumsTrackId,
    });
    expect(useScoreSelectionStore.getState().selectedObjectTarget?.clips?.clipId).toBe('clip-1');
    expect(host.querySelector('[role="alert"]:not(:empty)')).toBeNull();

    // Pending stop arrives: accessible text is present without relying on color/animation.
    act(() =>
      onPlaybackStatus?.({
        documentId: 'band',
        sessionId: 23,
        performanceId: 'perf-1',
        sequence: 2,
        playingClipIds: ['clip-0', 'clip-1'],
        pendingStops: [
          {
            groupId,
            trackId: drumsTrackId,
            clipId: 'clip-0',
            instanceId: '1',
            stopRevision: '2',
            quantizationLabel: '1 bar',
          },
        ],
        clockRunning: true,
        preparing: false,
      }),
    );

    const drumsBin = host
      .querySelector('button[aria-label^="Stop Drums in Verse on Drums"]')
      ?.closest('[data-playing]') as HTMLElement | null;
    expect(drumsBin?.dataset.playing).toBe('true');
    expect(drumsBin?.dataset.stopping).toBe('true');
    expect(drumsHeader.querySelector('[data-track-pending-stop]')).toHaveTextContent('Queued');
    expect(drumsBin?.textContent).toContain('Stopping');
    expect(host.querySelector('[data-clips-playback-status]')?.textContent).toContain('1 bar');
    expect(host.querySelector('[role="alert"]:not(:empty)')).toBeNull();

    const drumsActions = host.querySelector<HTMLButtonElement>(
      'button[aria-label="Drums actions"]',
    )!;
    await tabTo(drumsActions);
    await press('Enter');
    const cancelDrums = Array.from(host.querySelectorAll<HTMLElement>('[role="menuitem"]')).find(
      (item) => item.textContent === 'Cancel queued stop',
    );
    expect(cancelDrums).toBeVisible();
    cancelDrums!.focus();
    await press('Enter');
    expect(requestClipPlayback).toHaveBeenLastCalledWith({
      documentId: 'band',
      sessionId: 23,
      revision: 0,
      performanceId: 'perf-1',
      type: 'cancel-track-stop',
      groupId,
      trackId: drumsTrackId,
      instanceId: '1',
      stopRevision: '2',
    });

    // Direct bin Stop remains immediate.
    const directStopBass = host.querySelector<HTMLButtonElement>(
      'button[aria-label="Stop Bass in Verse on Bass"]',
    )!;
    expect(directStopBass).toBeTruthy();
    act(() => directStopBass.click());
    await vi.waitFor(() =>
      expect(requestClipPlayback).toHaveBeenLastCalledWith({
        documentId: 'band',
        sessionId: 23,
        revision: 0,
        performanceId: 'perf-1',
        type: 'stop-clip',
        sceneId,
        clipId: 'clip-1',
      }),
    );

    // Keyboard-focus Stop All Clips in the toolbar.
    const stopAll = host.querySelector<HTMLButtonElement>('button[aria-label="Stop All Clips"]')!;
    expect(stopAll).toBeTruthy();
    for (const button of [stopDrums, stopAll]) {
      const square = button.querySelector('svg[aria-hidden="true"] rect')!;
      expect(getComputedStyle(square).fill).toBe(getComputedStyle(button).color);
    }
    await tabTo(stopAll);
    await press('Space');
    expect(requestClipPlayback).toHaveBeenLastCalledWith({
      documentId: 'band',
      sessionId: 23,
      revision: 0,
      performanceId: 'perf-1',
      type: 'stop-all',
    });
  },
);

const playbackCheck = 'Check Playback';
const sceneActions = 'Verse, scene actions';
const audioBin = 'Verse, Band / Audio, Clip Recording, One-shot';
const leadBin = 'Verse, Band / Lead, Clip Lead, One-shot';

function clipGridButton(host: Document, label: string) {
  const button = host.querySelector<HTMLButtonElement>('button[aria-label="' + label + '"]');
  expect(button).toBeTruthy();
  return button!;
}

function playbackCheckItem(host: Document) {
  return host.querySelector<HTMLElement>('[role="menuitem"][aria-label="Check Playback"]');
}

async function runPlaybackCheck(host: Document, label: string) {
  rightClickAt(clipGridButton(host, label));
  await vi.waitFor(() => expect(playbackCheckItem(host)).toBeVisible());
  act(() => playbackCheckItem(host)!.click());
  expect(host.querySelector('[role="menu"]')).toBeNull();
}

function projectMessages() {
  const tab = useOutputStore.getState().tabs[PROJECT_MESSAGES_TAB];
  return tab ? [...tab.lines.map((line) => line.text), tab.pendingText].join('\n') : '';
}

function stoppedSharedPlayback() {
  return {
    sequence: '1',
    available: true,
    fence: {
      documentId: 'band',
      sessionId: 23,
      documentRevision: 0,
      generation: '1',
      runToken: '0',
      appliedRevision: '0',
      trackIntents: {},
    },
    desired: 'renderOnPlay',
    effective: 'renderOnPlay',
    readiness: 'off',
    transport: 'stopped',
    scoreParticipating: false,
    tracks: [],
  } as const satisfies SharedPlaybackStatus;
}

it.each([1280, 700])('keeps the transport and Clips geometry stable at %i px', async (width) => {
  await page.viewport(width, 960);
  try {
    const clipName = 'A long Clip name that must stay inside its Track';
    const { scene, tracks } = placementFixture([{ name: 'Lead', clipName, beats: 4, loop: true }]);
    const initial = stoppedSharedPlayback();
    const playback = usePlaybackStore.getState();
    let publish: (status: SharedPlaybackStatus) => void;
    window.blueAPI.getSharedPlaybackStatus = async () => initial;
    window.blueAPI.onSharedPlaybackStatus = (listener) => {
      publish = listener;
      return () => {};
    };
    await act(async () =>
      mount(
        document,
        <div className="flex h-full flex-col">
          <MainToolbar />
          <ClipsPanel />
        </div>,
      ),
    );
    const audio = page.getByRole('button', { name: 'Project Audio', exact: true });
    const play = page.getByRole('button', { name: /^(Play|Pause playback|Resume playback)$/ });
    const stop = page.getByRole('button', { name: /^(?:Stop|Stopping) playback(?:\.\.\.)?$/ });
    await expect.element(audio).toHaveAttribute('aria-pressed', 'false');
    await expect.element(stop).toBeDisabled();
    await document.fonts.ready;

    const filled = clipGridButton(document, `Verse, Band / Lead, Clip ${clipName}, Loop`).closest(
      '[data-clip-bin]',
    )!;
    const empty = clipGridButton(document, 'Verse, Band / Keep, Keep Playing').closest(
      '[data-clip-bin]',
    )!;
    const header = document.querySelector('header')!;
    const display = header.querySelector('.toolbar-displays__inner')!;
    const cards = Array.from(display.querySelectorAll('section.toolbar-display-card'));
    const clipsToolbar = document.querySelector('[data-clips-toolbar]')!;
    const trackHeaders = Array.from(document.querySelectorAll('th[scope="col"][aria-label]'));
    const rect = (element: Element) => {
      const { x, y, width, height } = element.getBoundingClientRect();
      return { x, y, width, height };
    };
    const geometry = () => ({
      header: rect(header),
      play: rect(play.element()),
      stop: rect(stop.element()),
      power: rect(audio.element()),
      display: rect(display),
      cards: cards.map(rect),
      clipsToolbar: rect(clipsToolbar),
      clipsControls: Array.from(clipsToolbar.querySelectorAll('button')).map(rect),
      gridHeader: rect(document.querySelector('[role="grid"] thead')!),
      trackHeaders: trackHeaders.map(rect),
      trackControls: trackHeaders.map((track) =>
        Array.from(track.querySelectorAll('button')).map(rect),
      ),
      filled: rect(filled),
      empty: rect(empty),
    });
    const baseline = geometry();
    const progress = () => filled.querySelector<HTMLElement>('[data-clip-progress]');
    expect(progress()).toBeNull();
    expect(cards.map((card) => card.querySelector('.toolbar-display-label')?.textContent)).toEqual([
      'Playhead',
      'Selection',
    ]);
    const left = Math.min(...baseline.cards.map((card) => card.x));
    const right = Math.max(...baseline.cards.map((card) => card.x + card.width));
    expect((left + right) / 2).toBeCloseTo(baseline.header.x + baseline.header.width / 2, 0);
    expect(header.scrollWidth).toBeLessThanOrEqual(header.clientWidth);
    expect(baseline.filled.height).toBeGreaterThan(0);
    expect(baseline.empty.height).toBe(baseline.filled.height);
    expect(baseline.trackHeaders.map(({ width }) => width)).toEqual(
      Array(trackHeaders.length).fill(baseline.trackHeaders[0]!.width),
    );

    const initialPlayhead = cards[0]!.textContent;
    const update = (status: SharedPlaybackStatus) =>
      act(() => {
        publish(status);
        playback.acceptSharedPlaybackStatus(status);
      });
    act(() => playback.setStatus({ status: 'starting' }));
    update({ ...initial, sequence: '2', readiness: 'preparing' });
    await expect.element(audio).toHaveAttribute('aria-pressed', 'true');
    expect(geometry(), 'starting').toEqual(baseline);

    const track = {
      trackId: tracks[0]!.getUniqueId(),
      source: 'clip',
      clipId: 'clip-0',
      sceneId: scene.id,
      clipPhase: { phaseFrames: 24000, cycleFrames: 96000 },
    } as const;
    const playing = {
      ...initial,
      sequence: '3',
      readiness: 'ready',
      transport: 'playing',
      positionBeat: 1024,
      tracks: [track],
    } as const satisfies SharedPlaybackStatus;
    update(playing);
    await expect.element(play).toHaveAccessibleName('Pause playback');
    await expect.element(stop).toBeEnabled();
    expect(cards[0]!.textContent).not.toBe(initialPlayhead);
    const elapsed = cards[0]!.querySelector('.toolbar-display-secondary--playhead')!;
    expect(elapsed.scrollWidth).toBeLessThanOrEqual(elapsed.clientWidth);
    expect(filled).toHaveAttribute('data-playing', 'true');
    expect(progress()).toBeVisible();
    expect(progress()?.style.width).toBe('25%');
    const phaseBounds = progress()!.getBoundingClientRect();
    expect(phaseBounds.bottom).toBeLessThan(baseline.filled.y + baseline.filled.height);
    expect(phaseBounds.top).toBeGreaterThan(baseline.filled.y + baseline.filled.height - 12);
    expect(empty.querySelector('[data-clip-progress]')).toBeNull();
    expect(geometry(), 'playing').toEqual(baseline);

    const queued = {
      ...playing,
      sequence: '4',
      tracks: [
        {
          ...track,
          clipPhase: { ...track.clipPhase, phaseFrames: 72000 },
          pending: {
            source: 'clip',
            clipId: track.clipId,
            sceneId: scene.id,
            commandId: '1',
            beat: 1028,
          },
        },
      ],
    };
    update(queued);
    expect(filled).toHaveAttribute('data-queued', 'true');
    expect(progress()?.style.width).toBe('75%');
    expect(geometry(), 'queued').toEqual(baseline);

    update({ ...queued, sequence: '5', transport: 'paused' });
    await expect.element(play).toHaveAccessibleName('Resume playback');
    expect(progress()?.style.width).toBe('75%');
    expect(geometry(), 'paused').toEqual(baseline);

    update({
      ...playing,
      sequence: '6',
      tracks: [{ ...track, clipPhase: { ...track.clipPhase, phaseFrames: 6000 } }],
    });
    expect(progress()?.style.width).toBe('6.25%');
    expect(geometry(), 'loop wrap').toEqual(baseline);

    act(() => playback.setStatus({ status: 'stopping' }));
    await expect.element(stop).toBeDisabled();
    expect(geometry(), 'stopping').toEqual(baseline);

    update({ ...initial, sequence: '7' });
    await expect.element(play).toHaveAccessibleName('Play');
    expect(filled).not.toHaveAttribute('data-playing');
    expect(filled).not.toHaveAttribute('data-queued');
    expect(progress()).toBeNull();
    expect(geometry(), 'stopped').toEqual(baseline);
  } finally {
    await page.viewport(1280, 960);
  }
});

it.each(['clip', 'detached scene', 'superseded clip'] as const)(
  'reports a missing instrument only for the current shared launch (%s)',
  async (target) => {
    const { scene, tracks } = placementFixture([{ name: 'Lead', beats: 4 }]);
    const trackId = tracks[0]!.getUniqueId();
    const isScene = target === 'detached scene';
    const { host } = keyboardHost(isScene ? 'detached' : 'main', 'clips-launch-error');
    const initial = {
      ...stoppedSharedPlayback(),
      readiness: 'ready',
      transport: 'playing',
      scoreParticipating: true,
      tracks: [{ trackId, source: 'score' }],
    } as const satisfies SharedPlaybackStatus;
    const reason = 'Choose an enabled Arrangement instrument for p1 (currently 3.125).';
    const result = { ok: false, reason, missingInstrument: 3, launchIntentId: '1' } as const;
    const terminal = Promise.withResolvers<typeof result>();
    let push: (status: SharedPlaybackStatus) => void;
    window.blueAPI.getSharedPlaybackStatus = async () => initial;
    window.blueAPI.onSharedPlaybackStatus = (listener) => {
      push = listener;
      return () => {};
    };
    const request = vi.fn(() => terminal.promise);
    window.blueAPI.requestSharedPlayback = request;
    await act(async () =>
      mount(
        host,
        <>
          <ClipsPanel />
          <Toaster />
        </>,
      ),
    );
    const button = isScene ? 'Launch scene Verse' : 'Launch Lead in Verse on Lead';
    await act(async () => clipGridButton(host, button).click());
    expect(request).toHaveBeenCalledOnce();
    const ids = isScene ? scene.cells.map((cell) => cell.trackId) : [trackId];
    const trackIntents = Object.fromEntries(ids.map((id) => [id, '1']));
    act(() =>
      push({
        ...initial,
        sequence: '2',
        fence: { ...initial.fence, trackIntents },
        tracks: [{ trackId, source: 'score', issue: { commandId: '1', reason } }],
      }),
    );
    expect(host.querySelector('th [title*="3.125"]')).toBeTruthy();
    expect(host.querySelector('[data-sonner-toast]')).toBeNull();
    if (target === 'superseded clip') {
      act(() =>
        push({
          ...initial,
          sequence: '3',
          fence: { ...initial.fence, trackIntents: { [trackId]: '2' } },
        }),
      );
    }
    await act(async () => terminal.resolve(result));
    if (target === 'superseded clip') {
      expect(host.querySelector('[data-sonner-toast]')).toBeNull();
      return;
    }
    const notices = () => host.querySelectorAll('[data-sonner-toast]');
    await vi.waitFor(() => expect(notices()).toHaveLength(1));
    expect(notices()[0]!.textContent).toContain(
      isScene ? 'Cannot launch scene' : 'Cannot launch clip',
    );
    expect(notices()[0]!.textContent).toContain('Instrument 3 is missing or disabled.');
    act(() => {
      toast.dismiss('playback-error');
    });
    await vi.waitFor(() => expect(notices()).toHaveLength(0));
  },
);

it.each(['bin', 'scene', 'superseded bin', 'newer retry', 'bin details'] as const)(
  'reports only a current first shared launch rejection from the %s',
  async (target) => {
    const { scene, tracks } = placementFixture([{ name: 'Lead', beats: 4 }]);
    const trackId = tracks[0]!.getUniqueId();
    const targetTrackIds =
      target === 'scene' ? scene.cells.map(({ trackId }) => trackId) : [trackId];
    const offered = stoppedSharedPlayback();
    const reason = 'The orchestra uses setksmps in an effect that needs separate playback.';
    const rejected = {
      ...offered,
      sequence: '4',
      fence: {
        ...offered.fence,
        trackIntents: Object.fromEntries(targetTrackIds.map((id) => [id, '1'])),
      },
      readiness: 'failed',
      reason,
    } as const satisfies SharedPlaybackStatus;
    const outcome = {
      ok: false,
      reason,
      standaloneRetry: { status: rejected, trackIds: targetTrackIds },
    } as const;
    const terminal = Promise.withResolvers<typeof outcome>();
    let push: ((status: SharedPlaybackStatus) => void) | undefined;
    const request = vi.fn(() => terminal.promise);
    window.blueAPI.getSharedPlaybackStatus = async () => offered;
    window.blueAPI.onSharedPlaybackStatus = (listener) => {
      push = listener;
      return () => {};
    };
    window.blueAPI.requestSharedPlayback = request;
    const open = vi.spyOn(useWorkbenchStore.getState(), 'openPanel').mockImplementation(() => {});
    try {
      await act(async () =>
        mount(
          document,
          <>
            <ClipsPanel />
            <Toaster />
          </>,
        ),
      );
      const launch = page.getByRole('button', {
        name: target === 'scene' ? 'Launch scene Verse' : 'Launch Lead in Verse on Lead',
        exact: true,
      });
      act(() => (launch.element() as HTMLButtonElement).focus());
      await userEvent.keyboard('{Enter}');
      const intent =
        target === 'scene' ? { sceneId: scene.id } : { sceneId: scene.id, clipId: 'clip-0' };
      expect(request).toHaveBeenCalledExactlyOnceWith({
        ...offered.fence,
        type: 'launch',
        ...intent,
      });
      act(() =>
        push?.(
          target === 'scene'
            ? { ...rejected, sequence: '3', readiness: 'preparing', reason: undefined }
            : rejected,
        ),
      );
      expect(document.querySelector('[data-sonner-toast]')).toBeNull();

      if (target === 'superseded bin') {
        act(() =>
          push?.({
            ...rejected,
            sequence: '5',
            fence: { ...rejected.fence, trackIntents: { [trackId]: '2' } },
          }),
        );
      }
      await act(async () => terminal.resolve(outcome));
      expect(requestClipPlayback).not.toHaveBeenCalled();
      if (target === 'superseded bin') {
        expect(document.querySelector('[data-sonner-toast]')).toBeNull();
        expect(projectMessages()).toBe('');
        return;
      }
      await expect.element(page.getByText('Launch again to play Clips separately.')).toBeVisible();
      expect(document.querySelectorAll('[data-sonner-toast]')).toHaveLength(1);
      expect(projectMessages()).toContain(reason);
      expect(open).not.toHaveBeenCalled();
      if (target === 'bin details') {
        const details = page.getByRole('button', { name: 'Show details', exact: true });
        (details.element() as HTMLButtonElement).focus();
        await userEvent.keyboard('{Enter}');
        expect(open).toHaveBeenCalledExactlyOnceWith('OutputTopComponent');
        expect(useOutputStore.getState().activeTabId).toBe(PROJECT_MESSAGES_TAB);
        return;
      }

      act(() => toast.error('Another Track needs attention'));
      const standalone = Promise.withResolvers<{ ok: true }>();
      requestClipPlayback.mockReturnValueOnce(standalone.promise);
      await launch.click();
      expect(request).toHaveBeenCalledOnce();
      expect(requestClipPlayback).toHaveBeenCalledExactlyOnceWith({
        documentId: 'band',
        sessionId: 23,
        revision: 0,
        performanceId: null,
        type: target === 'scene' ? 'launch-scene' : 'launch-clip',
        ...intent,
      });

      const notice = page.getByText('Launch again to play Clips separately.');
      await expect.element(notice).not.toBeInTheDocument();
      if (target === 'newer retry') {
        requestClipPlayback.mockResolvedValueOnce({
          ok: false,
          reason: 'The newer launch failed.',
        });
        await launch.click();
        await expect.element(page.getByText('The newer launch failed.')).toBeVisible();
      }
      await act(async () => standalone.resolve({ ok: true }));
      act(() =>
        onPlaybackStatus?.({
          documentId: 'band',
          sessionId: 23,
          performanceId: 'standalone-retry',
          sequence: 2,
          playingClipIds: ['clip-0'],
        }),
      );
      await expect.element(notice).not.toBeInTheDocument();
      await expect.element(page.getByText('Another Track needs attention')).toBeVisible();
      if (target === 'newer retry') {
        await expect.element(page.getByText('The newer launch failed.')).toBeVisible();
      }
      expect(projectMessages()).toContain(reason);
    } finally {
      act(() => toast.dismiss());
      open.mockRestore();
    }
  },
);

it.each([
  { original: 'bin', next: 'bin', keepsNotice: false },
  { original: 'scene', next: 'scene', keepsNotice: false },
  { original: 'bin', next: 'detached bin', keepsNotice: false },
  { original: 'bin', next: 'another bin', keepsNotice: true },
  { original: 'scene', next: 'bin', keepsNotice: true },
  { original: 'bin', next: 'observed bin', keepsNotice: false },
  { original: 'bin', next: 'refused bin', keepsNotice: false },
] as const)(
  'scopes a late shared $original refusal when $next comes first',
  async ({ original, next, keepsNotice }) => {
    const { scene, tracks } = placementFixture([
      { name: 'Lead', beats: 4 },
      { name: 'Second', beats: 4 },
    ]);
    const trackIds =
      original === 'scene' ? scene.cells.map(({ trackId }) => trackId) : [tracks[0]!.getUniqueId()];
    const offered = stoppedSharedPlayback();
    const reason = 'This orchestra requires separate playback.';
    const rejected = {
      ...offered,
      sequence: '4',
      fence: {
        ...offered.fence,
        trackIntents: Object.fromEntries(trackIds.map((id) => [id, '1'])),
      },
      readiness: 'failed',
      reason,
    } as const satisfies SharedPlaybackStatus;
    const outcome = { ok: false, reason, standaloneRetry: { status: rejected, trackIds } } as const;
    const shared = Promise.withResolvers<typeof outcome>();
    const standalone = Promise.withResolvers<{ ok: true } | { ok: false; reason: string }>();
    requestClipPlayback.mockReturnValueOnce(standalone.promise);
    let push: ((status: SharedPlaybackStatus) => void) | undefined;
    const request = vi.fn(() => shared.promise);
    window.blueAPI.getSharedPlaybackStatus = async () => offered;
    window.blueAPI.onSharedPlaybackStatus = (listener) => {
      push = listener;
      return () => {};
    };
    window.blueAPI.requestSharedPlayback = request;
    let detached: Root | undefined;
    const launchBin = 'Launch Lead in Verse on Lead';
    const launchScene = 'Launch scene Verse';
    try {
      await act(async () =>
        mount(
          document,
          <>
            <ClipsPanel />
            <Toaster />
          </>,
        ),
      );
      await page
        .getByRole('button', { name: original === 'scene' ? launchScene : launchBin, exact: true })
        .click();
      await vi.waitFor(() => expect(request).toHaveBeenCalledOnce());
      act(() => push?.(rejected));
      expect(projectMessages()).toBe('');

      if (next === 'detached bin') {
        const { host } = keyboardHost('detached', 'clips-late-retry');
        const node = host.createElement('div');
        host.body.append(node);
        detached = createRoot(node);
        await act(async () =>
          detached!.render(
            <HostDocumentContext.Provider value={host}>
              <ClipsPanel />
            </HostDocumentContext.Provider>,
          ),
        );
        act(() => clipGridButton(host, launchBin).click());
      } else if (next !== 'observed bin') {
        const name =
          next === 'scene'
            ? launchScene
            : next === 'another bin'
              ? 'Launch Second in Verse on Second'
              : launchBin;
        await page.getByRole('button', { name, exact: true }).click();
      }
      if (next === 'observed bin') expect(requestClipPlayback).not.toHaveBeenCalled();
      else await vi.waitFor(() => expect(requestClipPlayback).toHaveBeenCalledOnce());

      const observed = {
        documentId: 'band',
        sessionId: 23,
        performanceId: 'standalone-retry',
        sequence: 2,
        playingClipIds: [next === 'another bin' ? 'clip-1' : 'clip-0'],
      };
      if (
        next === 'observed bin' ||
        next === 'another bin' ||
        (original === 'scene' && next === 'bin')
      )
        act(() => onPlaybackStatus?.(observed));
      if (next === 'refused bin') {
        await act(async () =>
          standalone.resolve({ ok: false, reason: 'The standalone launch was refused.' }),
        );
        await expect.element(page.getByText('The standalone launch was refused.')).toBeVisible();
      }
      await act(async () => shared.resolve(outcome));
      const notices = () =>
        toast
          .getToasts()
          .filter((item) => 'title' in item && item.title === 'Clips did not launch');
      expect(notices()).toHaveLength(keepsNotice ? 1 : 0);
      if (keepsNotice) expect(projectMessages()).toContain(reason);
      else expect(projectMessages()).toBe('');

      if (next === 'refused bin') {
        await expect.element(page.getByText('The standalone launch was refused.')).toBeVisible();
      } else {
        await act(async () => standalone.resolve({ ok: true }));
        act(() => onPlaybackStatus?.(observed));
      }
      expect(notices()).toHaveLength(keepsNotice ? 1 : 0);
    } finally {
      act(() => {
        detached?.unmount();
        toast.dismiss();
      });
    }
  },
);

function expectQuietClipGrid(host: Document) {
  const panel = host.querySelector('[aria-label="Clips panel"]');
  expect(panel).toBeTruthy();
  const announcements = Array.from(
    panel!.querySelectorAll('[role="status"], [role="alert"], [aria-live]'),
    (node) => node.textContent?.trim(),
  ).filter(Boolean);
  expect(announcements).toEqual([]);
  expect(panel).not.toHaveTextContent(playbackCheck);
  expect(host.querySelector('[data-sonner-toast]')).toBeNull();
}

function mockPendingPlaybackChecks() {
  const reads = new Map<string, ReturnType<typeof Promise.withResolvers<ClipEligibilityResult>>>();
  const read = vi.fn((_request: ClipEligibilityRequest, id: string) => {
    const response = Promise.withResolvers<ClipEligibilityResult>();
    reads.set(id, response);
    return response.promise;
  });
  const cancel = vi.fn(async (_id: string) => {});
  window.blueAPI = { ...window.blueAPI, readClipEligibility: read, cancelClipEligibility: cancel };

  function finish(index: number, message?: string) {
    const [request, id] = read.mock.calls[index]!;
    return act(async () =>
      reads.get(id)!.resolve({
        ...request,
        mediaAnchor: null,
        status: message ? 'blocked' : 'passed',
        reasons: message ? [{ kind: 'project', status: 'blocked', code: 'test', message }] : [],
        deferredChecks: [],
      }),
    );
  }

  return { read, cancel, finish };
}

it('keeps opening, selecting, navigating, editing and relinking the Clips grid quiet', async () => {
  const fixture = placementFixture([
    { name: 'Audio', clipName: 'Recording', beats: 4, audio: true },
  ]);
  useCanonicalClipCommits(fixture);
  const { read } = mockPendingPlaybackChecks();
  window.blueAPI.getScoreObjectEditorDocument = async (request) =>
    createScoreObjectEditorDocument(fixture.data, request);
  const relink = vi.fn<typeof window.blueAPI.editAudioClipMedia>(async (request) => {
    if (request.kind !== 'relink') return { status: 'cancelled' };
    const cell = fixture.data.getClips().getScene(fixture.scene.id)!.cells[0];
    if (cell?.kind !== 'clip' || !(cell.item instanceof AudioClip)) throw new Error('Missing clip');
    cell.item.setAudioFile('media/relinked.wav');
    const revision = request.revision + 1;
    fixture.publish(revision);
    return {
      status: 'settled',
      receipt: { documentId: 'band', sessionId: 23, revision, changed: true },
    };
  });
  window.blueAPI.editAudioClipMedia = relink;
  const open = vi.spyOn(useWorkbenchStore.getState(), 'openPanel').mockImplementation(() => {});
  try {
    await act(async () =>
      mount(
        document,
        <div className="grid h-full grid-rows-2">
          <ClipsPanel />
          <ScoreObjectEditorPanel />
          <Toaster />
        </div>,
      ),
    );
    expectQuietClipGrid(document);

    const bin = page.getByRole('button', { name: audioBin, exact: true });
    await act(() => bin.click());
    expect(useScoreSelectionStore.getState().selectedObjectIds.has('clip-0')).toBe(true);
    await act(() => userEvent.keyboard('{ArrowRight}'));
    await expect
      .element(page.getByRole('button', { name: 'Verse, Band / Stop, Stop', exact: true }))
      .toHaveFocus();
    await act(() => bin.click({ button: 'right' }));
    await act(() => page.getByRole('menuitem', { name: 'Edit clip', exact: true }).click());
    const dialog = page.getByRole('dialog', { name: 'Edit clip' });
    await act(() =>
      dialog.getByRole('textbox', { name: 'Name', exact: true }).fill('Edited recording'),
    );
    await act(() => dialog.getByRole('button', { name: 'Apply', exact: true }).click());
    await expect
      .element(
        page.getByRole('button', { name: 'Verse, Band / Audio, Clip Edited recording, One-shot' }),
      )
      .toBeVisible();
    await act(() => page.getByRole('button', { name: 'Replace Audio File', exact: true }).click());

    expect(relink).toHaveBeenCalledWith(
      expect.objectContaining({ kind: 'relink', revision: 1, selectionId: 'clip-0' }),
    );
    expect(getProjectDocumentRevision()).toBe(2);
    expect(commitProjectHistory).toHaveBeenCalledOnce();
    expect(read).not.toHaveBeenCalled();
    expect(requestClipPlayback).not.toHaveBeenCalled();
    expect(open).not.toHaveBeenCalledWith('OutputTopComponent');
    expect(useOutputStore.getState().tabs[PROJECT_MESSAGES_TAB]).toBeUndefined();
    expectQuietClipGrid(document);
  } finally {
    open.mockRestore();
  }
});

it.each(['docked', 'detached'])(
  'reports an explicit occupied bin or scene playback check in Project Messages from the %s window',
  async (hostKind) => {
    const { host, press } = keyboardHost(hostKind, 'clips-explicit-check-playback');
    const { scene, tracks } = placementFixture([
      { name: 'Lead', beats: 4 },
      { name: 'Audio', clipName: 'Recording', beats: 4, audio: true },
    ]);
    const reason = 'The recording file is missing.';
    const remedy = 'Relink the recording to an existing WAV or AIFF file.';
    const read = vi.fn(
      async (request: ClipEligibilityRequest, _id: string): Promise<ClipEligibilityResult> => ({
        ...request,
        mediaAnchor: 'original',
        status: 'blocked',
        reasons: [
          {
            kind: 'bin',
            status: 'blocked',
            code: 'missing-audio-file',
            message: reason,
            remedy,
            sceneId: scene.id,
            groupId: scene.cells[1]!.groupId,
            trackId: tracks[1]!.getUniqueId(),
            clipId: 'clip-1',
          },
        ],
        deferredChecks: [],
      }),
    );
    window.blueAPI.readClipEligibility = read;
    const open = vi.spyOn(useWorkbenchStore.getState(), 'openPanel').mockImplementation(() => {});
    useOutputStore.getState().getOrCreateTab('Csound');
    try {
      mount(
        host,
        <>
          <ClipsPanel />
          <Toaster />
        </>,
      );
      expectQuietClipGrid(host);
      expect(read).not.toHaveBeenCalled();

      rightClickAt(clipGridButton(host, audioBin));
      await vi.waitFor(() => expect(playbackCheckItem(host)).toBeVisible());
      if (host !== document) expect(playbackCheckItem(document)).toBeNull();
      await press('Escape');
      expect(host.querySelector('[role="menu"]')).toBeNull();
      expect(read).not.toHaveBeenCalled();

      await runPlaybackCheck(host, audioBin);
      await vi.waitFor(() => expect(projectMessages()).toContain(reason));
      expect(read.mock.calls.map(([request]) => request)).toEqual([
        { documentId: 'band', sessionId: 23, revision: 0, sceneId: scene.id, clipId: 'clip-1' },
      ]);
      expect(projectMessages()).toContain(remedy);
      expect(useOutputStore.getState().activeTabId).toBe(PROJECT_MESSAGES_TAB);
      expect(open).toHaveBeenCalledExactlyOnceWith('OutputTopComponent');
      expectQuietClipGrid(host);
      expect(host.querySelector('[aria-label="Clips panel"]')).not.toHaveTextContent(reason);

      act(() => useOutputStore.getState().selectTab('Csound'));
      await runPlaybackCheck(host, sceneActions);
      await vi.waitFor(() => expect(open).toHaveBeenCalledTimes(2));
      expect(read).toHaveBeenLastCalledWith(
        { documentId: 'band', sessionId: 23, revision: 0, sceneId: scene.id },
        expect.any(String),
      );
      expect(useOutputStore.getState().activeTabId).toBe(PROJECT_MESSAGES_TAB);
      expect(projectMessages()).toContain('Verse');
      expect(projectMessages()).toMatch(
        /Audio[^\n]*Recording[^\n]*The recording file is missing\./,
      );
      expect(projectMessages()).toContain(remedy);
      expectQuietClipGrid(host);
      expect(requestClipPlayback).not.toHaveBeenCalled();
      expect(commitProjectHistory).not.toHaveBeenCalled();
    } finally {
      open.mockRestore();
    }
  },
);

it.each([
  { target: 'empty bin', label: 'Verse, Band / Keep, Keep Playing', shared: false },
  { target: 'stop marker', label: 'Verse, Band / Stop, Stop', shared: false },
  { target: 'shared playback scene', label: sceneActions, shared: true },
  { target: 'shared playback bin', label: leadBin, shared: true },
])('omits Check Playback from the $target menu', async ({ label, shared }) => {
  placementFixture([{ name: 'Lead', beats: 4 }]);
  const { read } = mockPendingPlaybackChecks();
  if (shared) {
    window.blueAPI.getSharedPlaybackStatus = async () => ({
      sequence: '1',
      available: true,
      fence: {
        documentId: 'band',
        sessionId: 23,
        documentRevision: 0,
        generation: '1',
        runToken: '1',
        appliedRevision: '0',
      },
      desired: 'alwaysOn',
      effective: 'alwaysOn',
      readiness: 'ready',
      transport: 'playing',
      scoreParticipating: true,
      tracks: [],
    });
  }
  await act(async () => mount());
  rightClickAt(clipGridButton(document, label));
  await expect.element(page.getByRole('menu')).toBeVisible();
  expect(playbackCheckItem(document)).toBeNull();
  expect(read).not.toHaveBeenCalled();
});

it.each(['selection', 'file path', 'revision', 'project'])(
  'cancels a pending playback check and drops the stale result when the %s changes',
  async (change) => {
    const fixture = placementFixture([{ name: 'Lead', beats: 4 }]);
    const { read, cancel, finish } = mockPendingPlaybackChecks();
    const open = vi.spyOn(useWorkbenchStore.getState(), 'openPanel').mockImplementation(() => {});
    try {
      mount();
      await runPlaybackCheck(document, leadBin);
      await vi.waitFor(() => expect(read).toHaveBeenCalledOnce());
      expectQuietClipGrid(document);

      act(() => {
        if (change === 'selection') clipGridButton(document, sceneActions).focus();
        if (change === 'file path') useProjectStore.setState({ filePath: 'saved-elsewhere.blue' });
        if (change === 'revision') fixture.publish(1);
        if (change === 'project') {
          useProjectStore.getState().setProjectInfo({
            ...createEmptyProjectEditorSnapshot(),
            sessionId: 99,
            documentId: 'other-project',
            loaded: true,
          });
        }
      });
      expect(cancel).toHaveBeenCalledExactlyOnceWith(read.mock.calls[0]![1]);
      await finish(0, 'A stale playback result');
      expect(read).toHaveBeenCalledOnce();
      expect(useOutputStore.getState().tabs[PROJECT_MESSAGES_TAB]).toBeUndefined();
      expect(open).not.toHaveBeenCalled();
      expectQuietClipGrid(document);
    } finally {
      open.mockRestore();
    }
  },
);

it('keeps only the latest explicit playback check and sends transport errors to Project Messages', async () => {
  placementFixture([{ name: 'Lead', beats: 4 }]);
  const { read, cancel, finish } = mockPendingPlaybackChecks();
  const open = vi.spyOn(useWorkbenchStore.getState(), 'openPanel').mockImplementation(() => {});
  try {
    mount(
      document,
      <>
        <ClipsPanel />
        <Toaster />
      </>,
    );
    await runPlaybackCheck(document, leadBin);
    await vi.waitFor(() => expect(read).toHaveBeenCalledOnce());
    await runPlaybackCheck(document, leadBin);
    await vi.waitFor(() => expect(read).toHaveBeenCalledTimes(2));
    expect(read.mock.calls[0]![1]).not.toBe(read.mock.calls[1]![1]);
    expect(cancel).toHaveBeenCalledExactlyOnceWith(read.mock.calls[0]![1]);

    await finish(1);
    expect(projectMessages()).toContain('No playback problems found before launch.');
    await finish(0, 'Superseded blocker');
    expect(projectMessages()).not.toContain('Superseded blocker');
    expect(open).toHaveBeenCalledExactlyOnceWith('OutputTopComponent');

    read.mockRejectedValueOnce(new Error('Could not read source media.'));
    await runPlaybackCheck(document, leadBin);
    await vi.waitFor(() => expect(projectMessages()).toContain('Could not read source media.'));
    expect(open).toHaveBeenCalledTimes(2);
    expectQuietClipGrid(document);
    expect(requestClipPlayback).not.toHaveBeenCalled();
    expect(commitProjectHistory).not.toHaveBeenCalled();
  } finally {
    open.mockRestore();
  }
});

it('cancels only the navigating or closing grid’s check when docked and detached views share an API', async () => {
  placementFixture([{ name: 'Lead', beats: 4 }]);
  const { host } = keyboardHost('detached', 'clips-independent-check-playback');
  const { read, cancel, finish } = mockPendingPlaybackChecks();
  const open = vi.spyOn(useWorkbenchStore.getState(), 'openPanel').mockImplementation(() => {});
  mount();
  const node = host.createElement('div');
  host.body.append(node);
  const detached = createRoot(node);
  try {
    act(() =>
      detached.render(
        <HostDocumentContext.Provider value={host}>
          <ClipsPanel />
        </HostDocumentContext.Provider>,
      ),
    );
    await runPlaybackCheck(document, leadBin);
    await vi.waitFor(() => expect(read).toHaveBeenCalledOnce());
    await runPlaybackCheck(host, leadBin);
    await vi.waitFor(() => expect(read).toHaveBeenCalledTimes(2));
    const dockedId = read.mock.calls[0]![1];
    const detachedId = read.mock.calls[1]![1];
    expect(dockedId).not.toBe(detachedId);

    act(() => clipGridButton(document, sceneActions).focus());
    expect(cancel.mock.calls).toEqual([[dockedId]]);
    await finish(0, 'Stale docked result');
    expect(open).not.toHaveBeenCalled();
    await finish(1, 'Current detached result');
    expect(projectMessages()).toContain('Current detached result');
    expect(projectMessages()).not.toContain('Stale docked result');

    await runPlaybackCheck(host, leadBin);
    await vi.waitFor(() => expect(read).toHaveBeenCalledTimes(3));
    const view = host.defaultView!;
    act(() => view.dispatchEvent(new view.Event('pagehide')));
    expect(cancel.mock.calls).toEqual([[dockedId], [read.mock.calls[2]![1]]]);
    await finish(2, 'Result from closing detached grid');
    expect(projectMessages()).not.toContain('Result from closing detached grid');
    expect(open).toHaveBeenCalledOnce();
    expectQuietClipGrid(document);
    expectQuietClipGrid(host);
  } finally {
    act(() => detached.unmount());
    open.mockRestore();
  }
});

it('syncs docked and detached views for same-bin retrigger, mixed/single/silent scenes, and v5-fallback without fabricating phase', async () => {
  const fixture = placementFixture([
    { name: 'Drums', beats: 4, loop: true },
    { name: 'Bass', beats: 16, loop: true },
  ]);
  const chorus = fixture.data.getClips().addScene();
  fixture.data.getClips().renameScene(chorus.id, 'Chorus');
  fixture.publish(0);
  const scenes = useProjectStore.getState().clips.scenes;
  const verseId = scenes[0]!.id;
  const chorusId = scenes[1]!.id;
  const verseCells = fixture.data.getClips().getScene(verseId)!.cells;
  const drumsCell = verseCells[0] as Extract<(typeof verseCells)[number], { kind: 'clip' }>;
  const bassCell = verseCells[1] as Extract<(typeof verseCells)[number], { kind: 'clip' }>;

  const { read, finish } = mockPendingPlaybackChecks();
  mount();
  popout = window.open('about:blank', 'clips-feedback-sync-popout', 'popup,width=850,height=700');
  expect(popout).toBeTruthy();
  for (const style of document.head.querySelectorAll('style, link[rel="stylesheet"]'))
    popout!.document.head.appendChild(style.cloneNode(true));
  const popoutNode = popout!.document.createElement('div');
  popout!.document.body.appendChild(popoutNode);
  const popoutRoot = createRoot(popoutNode);
  try {
    act(() =>
      popoutRoot.render(
        <HostDocumentContext.Provider value={popout!.document}>
          <ClipsPanel />
        </HostDocumentContext.Provider>,
      ),
    );
    expect(playbackStatusSubscribeCount).toBe(1);
    await popout!.document.fonts.ready;

    // 1. Single scene + same-bin retrigger (simultaneous active + queued)
    act(() =>
      onPlaybackStatus?.({
        documentId: 'band',
        sessionId: 23,
        performanceId: 'perf-1',
        sequence: 1,
        playingClipIds: [drumsCell.id],
        queuedClipIds: [drumsCell.id],
        timing: {
          mode: 'precise',
          sampleRate: 48000,
          observationFrame: 4800,
          observedAtMonotonicMs: performance.timeOrigin + performance.now(),
        },
        instances: [
          {
            instanceId: '1',
            sceneId: verseId,
            groupId: drumsCell.groupId,
            trackId: drumsCell.trackId,
            clipId: drumsCell.id,
            state: 'active',
            audibleRevision: '1',
            phaseFrames: 24000,
            cycleFrames: 48000,
          },
          {
            instanceId: '2',
            sceneId: verseId,
            groupId: drumsCell.groupId,
            trackId: drumsCell.trackId,
            clipId: drumsCell.id,
            state: 'queued',
          },
        ],
        sceneFeedback: { mode: 'single', contributingSceneIds: [verseId] },
        clockRunning: true,
        preparing: false,
      }),
    );

    const drumsBin = document
      .querySelector('button[aria-label="Cancel queued launch of Drums in Verse on Drums"]')
      ?.closest('[data-playing]') as HTMLElement | null;
    expect(drumsBin?.dataset.playing).toBe('true');
    expect(drumsBin?.dataset.queued).toBe('true');
    expect(drumsBin?.textContent).toContain('Playing · Queued');
    const transportBtn = drumsBin?.querySelector('button[aria-label^="Cancel queued launch"]');
    expect(transportBtn?.className).toContain('text-app-accent-foreground');
    expect(transportBtn?.className).not.toContain('text-app-accent ');
    expect(drumsBin?.querySelector('[data-clip-progress="active"]')).toBeTruthy();

    expect(document.querySelector(`[data-scene-state="playing"]`)?.textContent).toContain(
      'Playing',
    );
    expect(popout!.document.querySelector(`[data-scene-state="playing"]`)?.textContent).toContain(
      'Playing',
    );
    const views = [document, popout!.document];
    const gridTops = () =>
      views.map((view) => view.querySelector('[role="grid"]')!.getBoundingClientRect().top);
    const initialGridTops = gridTops();

    // 2. Mixed performance across two scenes
    act(() =>
      onPlaybackStatus?.({
        documentId: 'band',
        sessionId: 23,
        performanceId: 'perf-1',
        sequence: 2,
        playingClipIds: [drumsCell.id, bassCell.id],
        timing: {
          mode: 'precise',
          sampleRate: 48000,
          observationFrame: 9600,
          observedAtMonotonicMs: performance.timeOrigin + performance.now(),
        },
        instances: [
          {
            instanceId: '1',
            sceneId: verseId,
            groupId: drumsCell.groupId,
            trackId: drumsCell.trackId,
            clipId: drumsCell.id,
            state: 'active',
            audibleRevision: '1',
            phaseFrames: 28800,
            cycleFrames: 48000,
          },
          {
            instanceId: '3',
            sceneId: chorusId,
            groupId: bassCell.groupId,
            trackId: bassCell.trackId,
            clipId: bassCell.id,
            state: 'active',
            audibleRevision: '2',
            phaseFrames: 48000,
            cycleFrames: 192000,
          },
        ],
        sceneFeedback: { mode: 'mixed', contributingSceneIds: [verseId, chorusId] },
        clockRunning: true,
        preparing: false,
      }),
    );

    expect(gridTops()).toEqual(initialGridTops);
    for (const view of views) {
      const mixedScenes = view.querySelectorAll('[data-scene-state="mixed"]');
      expect(mixedScenes).toHaveLength(2);
      for (const row of mixedScenes) expect(row.textContent).toContain('Mixed');
      expect(view.querySelector('[data-clips-playback-status]')).toHaveTextContent(
        'Mixed performance (Verse, Chorus)',
      );
    }

    // 3. Silent clock: clears playing-scene markers
    act(() =>
      onPlaybackStatus?.({
        documentId: 'band',
        sessionId: 23,
        performanceId: 'perf-1',
        sequence: 3,
        playingClipIds: [],
        timing: {
          mode: 'precise',
          sampleRate: 48000,
          observationFrame: 14400,
          observedAtMonotonicMs: performance.timeOrigin + performance.now(),
        },
        instances: [],
        sceneFeedback: { mode: 'silent', contributingSceneIds: [] },
        clockRunning: true,
        preparing: false,
      }),
    );

    expect(gridTops()).toEqual(initialGridTops);
    for (const view of views)
      expect(
        view.querySelector('[data-scene-state="playing"], [data-scene-state="mixed"]'),
      ).toBeNull();

    // Older-engine feedback preserves controls without showing or inventing a position.
    act(() =>
      onPlaybackStatus?.({
        documentId: 'band',
        sessionId: 23,
        performanceId: 'perf-1',
        sequence: 4,
        playingClipIds: [drumsCell.id],
        timing: {
          mode: 'v5-fallback',
          sampleRate: 48000,
          observationFrame: 0,
          observedAtMonotonicMs: performance.timeOrigin + performance.now(),
          reason: 'Blue Engine does not advertise runtime-score-clips-feedback-v1.',
        },
        clockRunning: true,
        preparing: false,
      }),
    );

    expect(document.querySelector('[data-clip-progress]')).toBeNull();
    expect(gridTops()).toEqual(initialGridTops);
    expect(document.querySelector('[role="alert"]:not(:empty)')).toBeNull();
    expect(document.querySelector('[data-clips-playback-status]')).not.toHaveTextContent(
      'runtime-score-clips-feedback-v1',
    );
    expect(read).not.toHaveBeenCalled();
    expect(projectMessages()).toBe('');

    const body = drumsBin!.querySelector<HTMLButtonElement>('button[aria-keyshortcuts]')!;
    expect(body.getAttribute('aria-label')).toContain('Playing');
    act(() => body.focus());
    await userEvent.keyboard('{Shift>}{F10}{/Shift}');
    await vi.waitFor(() => expect(playbackCheckItem(document)).toBeVisible());
    act(() => playbackCheckItem(document)!.focus());
    await userEvent.keyboard('{Enter}');
    await vi.waitFor(() => expect(read).toHaveBeenCalledOnce());
    await finish(0);
    expect(projectMessages()).toContain('Update Blue Engine to display clip positions.');
    expect(projectMessages()).not.toContain('runtime-score-clips-feedback-v1');
  } finally {
    act(() => popoutRoot.unmount());
  }
});

it('runs at most one rAF loop per visible window, clamps at stopFrame, rejects reordered frames, and marks stale after 500 ms', async () => {
  vi.useFakeTimers();
  const fixture = placementFixture([
    { name: 'Drums', beats: 4, loop: true },
    { name: 'Bass', beats: 16, loop: true },
  ]);
  const verseId = useProjectStore.getState().clips.scenes[0]!.id;
  const verseCells = fixture.data.getClips().getScene(verseId)!.cells;
  const drumsCell = verseCells[0] as Extract<(typeof verseCells)[number], { kind: 'clip' }>;
  const bassCell = verseCells[1] as Extract<(typeof verseCells)[number], { kind: 'clip' }>;

  const mainRafSpy = vi.spyOn(window, 'requestAnimationFrame');
  const mainCancelSpy = vi.spyOn(window, 'cancelAnimationFrame');

  try {
    mount();
    const initialRafCount = mainRafSpy.mock.calls.length;
    expect(initialRafCount).toBe(0);

    // Two active clips in one window still share ONE rAF loop.
    act(() =>
      onPlaybackStatus?.({
        documentId: 'band',
        sessionId: 23,
        performanceId: 'perf-1',
        sequence: 2,
        playingClipIds: [drumsCell.id, bassCell.id],
        timing: {
          mode: 'precise',
          sampleRate: 48000,
          observationFrame: 45000,
          observedAtMonotonicMs: performance.timeOrigin + 0,
        },
        instances: [
          {
            instanceId: '1',
            sceneId: verseId,
            groupId: drumsCell.groupId,
            trackId: drumsCell.trackId,
            clipId: drumsCell.id,
            state: 'active',
            audibleRevision: '1',
            phaseFrames: 45000,
            cycleFrames: 48000,
            stopRevision: '2',
            stopFrame: 46000,
          },
          {
            instanceId: '2',
            sceneId: verseId,
            groupId: bassCell.groupId,
            trackId: bassCell.trackId,
            clipId: bassCell.id,
            state: 'active',
            audibleRevision: '1',
            phaseFrames: 45000,
            cycleFrames: 192000,
          },
        ],
        clockRunning: true,
        preparing: false,
      }),
    );

    // Only 1 pending rAF registered immediately for the whole window despite 2 active bins.
    expect(mainRafSpy).toHaveBeenCalledTimes(1);

    // Advance 100 ms (~4800 output frames): Drums clamps at stopFrame (46000 / 48000 = 95.83%), Bass advances!
    await act(async () => {
      vi.advanceTimersByTime(100);
    });
    const progressBars = [...document.querySelectorAll<HTMLElement>('[data-clip-progress]')];
    expect(progressBars).toHaveLength(2);
    expect(Number.parseFloat(progressBars[0]!.style.width)).toBeCloseTo((46000 / 48000) * 100, 1);
    expect(Number.parseFloat(progressBars[1]!.style.width)).toBeGreaterThan((45000 / 192000) * 100);

    // Reordered frame (observationFrame 44000 < 45000 on same perf-1) must be ignored.
    act(() =>
      onPlaybackStatus?.({
        documentId: 'band',
        sessionId: 23,
        performanceId: 'perf-1',
        sequence: 3,
        playingClipIds: [drumsCell.id, bassCell.id],
        timing: {
          mode: 'precise',
          sampleRate: 48000,
          observationFrame: 44000,
          observedAtMonotonicMs: performance.timeOrigin + 110,
        },
        instances: [
          {
            instanceId: '1',
            sceneId: verseId,
            groupId: drumsCell.groupId,
            trackId: drumsCell.trackId,
            clipId: drumsCell.id,
            state: 'active',
            audibleRevision: '1',
            phaseFrames: 1000,
            cycleFrames: 48000,
          },
        ],
        clockRunning: true,
        preparing: false,
      }),
    );
    expect(document.querySelectorAll('[data-clip-progress]')).toHaveLength(2);

    // Advance past 500 ms total without a fresh observation -> marks stale and stops rAF loop.
    const grid = document.querySelector('table[aria-label="Clips"]')!;
    const firstBin = progressBars[0]!.closest<HTMLElement>('[data-playing]')!;
    const geometry = () => [
      grid.getBoundingClientRect().top,
      firstBin.getBoundingClientRect().height,
    ];
    const before = geometry();
    const stop = firstBin.querySelector<HTMLButtonElement>('button[aria-label^="Stop "]')!;
    act(() => stop.focus());
    await act(async () => {
      vi.advanceTimersByTime(450);
    });
    const held = [...document.querySelectorAll<HTMLElement>('[data-clip-progress="stale"]')];
    expect(held).toHaveLength(2);
    expect(geometry()).toEqual(before);
    expect(document.activeElement).toBe(stop);
    expect(firstBin).toHaveAttribute('data-playing', 'true');
    expect(document.querySelector('[data-scene-state="mixed"]')).toBeNull();
    expect(document.querySelector('[aria-label="Clips panel"]')).not.toHaveTextContent(
      /timing stale/i,
    );
    const heldWidths = held.map((bar) => bar.style.width);
    const rafCountAtStale = mainRafSpy.mock.calls.length;
    await act(async () => {
      vi.advanceTimersByTime(100);
    });
    expect(mainRafSpy).toHaveBeenCalledTimes(rafCountAtStale);
    expect(held.map((bar) => bar.style.width)).toEqual(heldWidths);

    // Fresh observation clears stale and resumes rAF.
    act(() =>
      onPlaybackStatus?.({
        documentId: 'band',
        sessionId: 23,
        performanceId: 'perf-1',
        sequence: 4,
        playingClipIds: [drumsCell.id],
        timing: {
          mode: 'precise',
          sampleRate: 48000,
          observationFrame: 72000,
          observedAtMonotonicMs: performance.timeOrigin + 650,
        },
        instances: [
          {
            instanceId: '1',
            sceneId: verseId,
            groupId: drumsCell.groupId,
            trackId: drumsCell.trackId,
            clipId: drumsCell.id,
            state: 'active',
            audibleRevision: '1',
            phaseFrames: 24000,
            cycleFrames: 48000,
          },
        ],
        clockRunning: true,
        preparing: false,
      }),
    );
    expect(document.querySelector('[data-clip-progress="active"]')).toBeTruthy();
    const rafAfterResume = mainRafSpy.mock.calls.length;
    expect(rafAfterResume).toBeGreaterThan(rafCountAtStale);

    // Hidden window cancels rAF; becoming visible waits for a fresh anchor before animating.
    Object.defineProperty(document, 'visibilityState', { value: 'hidden', configurable: true });
    act(() => {
      document.dispatchEvent(new Event('visibilitychange'));
    });
    expect(mainCancelSpy).toHaveBeenCalled();
    const rafWhenHidden = mainRafSpy.mock.calls.length;

    Object.defineProperty(document, 'visibilityState', { value: 'visible', configurable: true });
    act(() => {
      document.dispatchEvent(new Event('visibilitychange'));
    });
    await act(async () => {
      vi.advanceTimersByTime(50);
    });
    expect(mainRafSpy).toHaveBeenCalledTimes(rafWhenHidden);

    // Unmount drops subscription cleanly.
    act(() => root?.unmount());
    root = undefined;
    expect(playbackStatusUnsubscribeCount).toBe(1);
  } finally {
    Object.defineProperty(document, 'visibilityState', { value: 'visible', configurable: true });
    mainRafSpy.mockRestore();
    mainCancelSpy.mockRestore();
    vi.useRealTimers();
  }
});

it('keeps the native timing age and phase across a delayed initial read and a later detached grid', async () => {
  vi.useFakeTimers();
  const { scene, data } = placementFixture([{ name: 'Lead', beats: 4, loop: true }]);
  const cell = data.getClips().getScene(scene.id)!.cells[0]!;
  if (cell.kind !== 'clip') throw new Error('Expected a clip');
  let now = performance.timeOrigin + 1000;
  const mainNow = vi
    .spyOn(performance, 'now')
    .mockImplementation(() => now - performance.timeOrigin);
  let dockedFrame: FrameRequestCallback | undefined;
  const dockedRaf = vi.spyOn(window, 'requestAnimationFrame').mockImplementation((callback) => {
    dockedFrame = callback;
    return 1;
  });
  const initial = Promise.withResolvers<ClipPlaybackStatus>();
  getClipPlaybackStatus.mockReturnValueOnce(initial.promise);
  const status = (
    sequence: number,
    observationFrame: number,
    observedAtMonotonicMs: number,
  ): ClipPlaybackStatus => ({
    documentId: 'band',
    sessionId: 23,
    performanceId: 'perf-1',
    sequence,
    playingClipIds: [cell.id],
    timing: { mode: 'precise', sampleRate: 48000, observationFrame, observedAtMonotonicMs },
    instances: [
      {
        sceneId: scene.id,
        groupId: cell.groupId,
        trackId: cell.trackId,
        clipId: cell.id,
        instanceId: '1',
        state: 'active',
        audibleRevision: '1',
        phaseFrames: 10000,
        cycleFrames: 96000,
      },
    ],
  });
  const progress = (host: Document, state = 'active') =>
    host.querySelector<HTMLElement>(`[data-clip-progress="${state}"]`);
  let detached: Root | undefined;
  try {
    mount();
    await act(async () => {
      initial.resolve(status(1, 10000, now - 510));
    });
    expect(progress(document, 'stale')).toBeTruthy();
    expect(dockedRaf).not.toHaveBeenCalled();

    act(() => onPlaybackStatus?.(status(2, 12000, now)));
    now += 200;
    act(() => dockedFrame?.(0));
    popout = window.open('about:blank', 'clips-timing-late-popout', 'popup,width=850,height=700');
    expect(popout).toBeTruthy();
    const detachedWindow = popout!;
    const detachedNow = vi
      .spyOn(detachedWindow.performance, 'now')
      .mockImplementation(() => now - detachedWindow.performance.timeOrigin);
    const container = detachedWindow.document.createElement('div');
    detachedWindow.document.body.append(container);
    detached = createRoot(container);
    act(() =>
      detached!.render(
        <HostDocumentContext.Provider value={detachedWindow.document}>
          <ClipsPanel />
        </HostDocumentContext.Provider>,
      ),
    );
    expect(progress(document)?.style.width).toBe('20.42%');
    expect(progress(detachedWindow.document)?.style.width).toBe(progress(document)?.style.width);
    expect(playbackStatusSubscribeCount).toBe(1);

    now += 310;
    act(() => {
      vi.advanceTimersByTime(510);
    });
    expect(progress(document, 'stale')).toBeTruthy();
    const initialRafs = dockedRaf.mock.calls.length;
    act(() => onPlaybackStatus?.({ ...status(3, 12000, now), clockRunning: true }));
    expect(progress(document, 'stale')).toBeTruthy();
    expect(progress(detachedWindow.document, 'stale')).toBeTruthy();
    expect(dockedRaf).toHaveBeenCalledTimes(initialRafs);
    detachedNow.mockRestore();
  } finally {
    act(() => detached?.unmount());
    mainNow.mockRestore();
    dockedRaf.mockRestore();
    vi.useRealTimers();
  }
});

it.each(['Keep Playing', 'Stop'])(
  'double-clicks a %s body into its usual PianoRoll editor without toggling a marker',
  async (state) => {
    const fixture = placementFixture([]);
    useCanonicalClipCommits(fixture);
    const open = vi.spyOn(useWorkbenchStore.getState(), 'openPanel').mockImplementation(() => {});
    mount();
    const trackName = state === 'Stop' ? 'Stop' : 'Keep';
    try {
      await page
        .getByRole('button', { name: 'Verse, Band / ' + trackName + ', ' + state })
        .dblClick();
      await vi.waitFor(() => expect(open).toHaveBeenCalledWith('ScoreObjectEditorTopComponent'));
      expect(commitProjectHistory).toHaveBeenCalledTimes(1);
      expect(commitProjectHistory.mock.calls[0][0].patches[0].clips).toMatchObject({
        type: 'createClip',
        objectType: 'PianoRoll',
        expected: { kind: state === 'Stop' ? 'stop' : 'keep' },
      });
      expect(useScoreSelectionStore.getState().selectedObjectTarget).toMatchObject({
        editorObjectType: 'PianoRoll',
        ownerKind: 'clips',
      });
      expect(requestClipPlayback).not.toHaveBeenCalled();
    } finally {
      open.mockRestore();
    }
  },
);

it('keeps a scene draft through an unrelated revision and a refused commit', async () => {
  const fixture = placementFixture([]);
  useCanonicalClipCommits(fixture);
  commitProjectHistory.mockResolvedValueOnce({
    status: 'failed',
    error: 'Rename could not be saved.',
  });
  mount();
  await page.getByRole('button', { name: 'Verse, scene actions' }).click();
  await page.getByRole('menuitem', { name: 'Edit scene' }).click();
  const editor = page.getByRole('dialog', { name: 'Edit scene' });
  const name = editor.getByRole('textbox', { name: 'Name' });
  const apply = editor.getByRole('button', { name: 'Apply' });
  await name.fill('New verse');

  // An optimistic edit can acknowledge its revision without publishing a renderer snapshot.
  act(() => acceptProjectDocumentRevision(23, 1));
  await expect.element(name).toHaveValue('New verse');
  await apply.click();
  await expect.element(editor.getByRole('alert')).toHaveTextContent('Rename could not be saved.');
  await expect.element(name).toHaveValue('New verse');
  expect(commitProjectHistory).toHaveBeenLastCalledWith(
    expect.objectContaining({ expectedRevision: 1 }),
  );

  await name.fill('Revised verse');
  await expect.element(editor.getByRole('alert')).not.toBeInTheDocument();
  await apply.click();
  await expect.element(editor).not.toBeInTheDocument();
  await expect
    .element(page.getByRole('button', { name: 'Revised verse, scene actions' }))
    .toBeVisible();
});

it('serializes two quick stop-marker toggles against the current bin', async () => {
  const fixture = placementFixture([]);
  useCanonicalClipCommits(fixture);
  const commit = commitProjectHistory.getMockImplementation()!;
  const pause = Promise.withResolvers<void>();
  commitProjectHistory.mockImplementationOnce(async (request) => {
    await pause.promise;
    return commit(request);
  });
  mount();
  const add = page.getByRole('button', { name: 'Add stop marker in Verse on Keep' });
  await add.click();
  await add.click();
  expect(commitProjectHistory).toHaveBeenCalledTimes(1);
  await act(async () => pause.resolve());
  await vi.waitFor(() => expect(commitProjectHistory).toHaveBeenCalledTimes(2));
  await expect.element(add).toBeVisible();
  expect(commitProjectHistory.mock.calls.map(([request]) => request.patches[0].clips)).toEqual([
    expect.objectContaining({ type: 'setStop', expected: { kind: 'keep' } }),
    expect.objectContaining({ type: 'clearCell', expected: { kind: 'stop' } }),
  ]);
});

it('keeps the opened menu stop-marker intent when someone else adds it', async () => {
  const fixture = placementFixture([]);
  useCanonicalClipCommits(fixture);
  mount();
  await page.getByRole('button', { name: 'Verse, Band / Keep, Keep Playing' }).click({
    button: 'right',
  });
  const add = page.getByRole('menuitem', { name: 'Add stop marker in Verse on Keep' });
  await expect.element(add).toBeVisible();

  act(() => {
    const group = fixture.data.getScore().find((group) => group instanceof TrackLayerGroup)!;
    fixture.data.getClips().setCell(fixture.scene.id, {
      kind: 'stop',
      groupId: group.getUniqueId(),
      trackId: group[1]!.getUniqueId(),
    });
    fixture.publish(1);
  });
  await expect.element(add).toBeVisible();
  await add.click();
  await expect
    .element(page.getByRole('button', { name: 'Remove stop marker in Verse on Keep' }))
    .toBeVisible();
  expect(commitProjectHistory).not.toHaveBeenCalled();
});

it('settles history and reports an in-flight slot failure once', async () => {
  useCanonicalClipCommits(placementFixture([]));
  const pause = Promise.withResolvers<void>();
  commitProjectHistory.mockImplementationOnce(async () => {
    await pause.promise;
    throw new Error('Cannot write marker');
  });
  const notice = vi.spyOn(toast, 'error').mockImplementation(() => '');
  try {
    mount();
    await page.getByRole('button', { name: 'Remove stop marker in Verse on Stop' }).click();
    await vi.waitFor(() => expect(commitProjectHistory).toHaveBeenCalledOnce());
    const settled = settleHistoryEditors(document);
    await act(async () => {
      pause.resolve();
      await settled;
    });
    expect(notice).toHaveBeenCalledExactlyOnceWith('Cannot write marker');
    await page.getByRole('button', { name: 'Remove stop marker in Verse on Stop' }).click();
    await expect
      .element(page.getByRole('button', { name: 'Add stop marker in Verse on Stop' }))
      .toBeVisible();
  } finally {
    notice.mockRestore();
  }
});

it('queues a stop-marker edit behind a clip creation using the new revision', async () => {
  const fixture = placementFixture([]);
  useCanonicalClipCommits(fixture);
  const commit = commitProjectHistory.getMockImplementation()!;
  const pause = Promise.withResolvers<void>();
  commitProjectHistory.mockImplementationOnce(async (request) => {
    await pause.promise;
    return commit(request);
  });
  mount();
  await page.getByRole('button', { name: 'Verse, Band / Keep, Keep Playing' }).dblClick();
  await vi.waitFor(() => expect(commitProjectHistory).toHaveBeenCalledTimes(1));
  await page.getByRole('button', { name: 'Remove stop marker in Verse on Stop' }).click();
  expect(commitProjectHistory).toHaveBeenCalledTimes(1);
  await act(async () => pause.resolve());
  await vi.waitFor(() => expect(commitProjectHistory).toHaveBeenCalledTimes(2));
  expect(
    commitProjectHistory.mock.calls.map(([request]) => [
      request.expectedRevision,
      request.patches[0].clips.type,
    ]),
  ).toEqual([
    [0, 'createClip'],
    [1, 'clearCell'],
  ]);
  await expect
    .element(page.getByRole('button', { name: 'Add stop marker in Verse on Stop' }))
    .toBeVisible();
});

it('focuses an empty bin without changing its marker and uses the rail for stop edits', async () => {
  const fixture = placementFixture([]);
  useCanonicalClipCommits(fixture);
  mount();
  const keep = page.getByRole('button', { name: 'Verse, Band / Keep, Keep Playing' });
  const rail = page.getByRole('button', { name: 'Add stop marker in Verse on Keep' });
  await keep.click();
  expect(document.activeElement).toBe(keep.element());
  expect((keep.element() as HTMLButtonElement).tabIndex).toBe(0);
  expect((rail.element() as HTMLButtonElement).tabIndex).toBe(-1);
  expect(commitProjectHistory).not.toHaveBeenCalled();

  await rail.click();
  const removeRail = page.getByRole('button', { name: 'Remove stop marker in Verse on Keep' });
  await expect.element(removeRail).toBeVisible();
  await removeRail.click();
  await expect.element(keep).toBeVisible();
  expect(commitProjectHistory.mock.calls.map(([request]) => request.patches[0].clips.type)).toEqual(
    ['setStop', 'clearCell'],
  );
  expect(requestClipPlayback).not.toHaveBeenCalled();
});

it.each(['docked', 'detached'])(
  'reaches the stop action from the focused bin context menu in the %s host',
  async (kind) => {
    const { host, press } = keyboardHost(kind, 'clips-stop-rail-keys');
    const fixture = placementFixture([]);
    useCanonicalClipCommits(fixture);
    mount(host);
    const body = host.querySelector<HTMLButtonElement>(
      'button[aria-label="Verse, Band / Keep, Keep Playing"]',
    )!;
    act(() => body.focus());
    await press('Shift+F10');
    await press('End');
    expect(host.activeElement?.textContent?.trim()).toBe('Add stop marker in Verse on Keep');
    await press('Enter');
    await vi.waitFor(() => expect(commitProjectHistory).toHaveBeenCalledTimes(1));
    expect(commitProjectHistory.mock.calls[0][0].patches[0].clips.type).toBe('setStop');
    const stopped = host.querySelector<HTMLButtonElement>(
      'button[aria-label="Verse, Band / Keep, Stop"]',
    );
    expect(stopped).toBeTruthy();
    act(() => stopped!.focus());
    await press('Space');
    await vi.waitFor(() => expect(commitProjectHistory).toHaveBeenCalledTimes(2));
    expect(commitProjectHistory.mock.calls[1][0].patches[0].clips.type).toBe('clearCell');
  },
);

it('right-clicks a neutral bin to choose a different registered SoundObject without a stop mutation', async () => {
  const fixture = placementFixture([]);
  useCanonicalClipCommits(fixture);
  const open = vi.spyOn(useWorkbenchStore.getState(), 'openPanel').mockImplementation(() => {});
  mount();
  try {
    const keep = page.getByRole('button', { name: 'Verse, Band / Keep, Keep Playing' });
    await keep.click();
    await keep.click({ button: 'right' });
    await expect.element(page.getByRole('menu', { name: 'New SoundObject' })).toBeVisible();
    expect(commitProjectHistory).not.toHaveBeenCalled();
    await page.getByRole('menuitem', { name: 'GenericScore', exact: true }).click();
    await vi.waitFor(() => expect(open).toHaveBeenCalledWith('ScoreObjectEditorTopComponent'));
    expect(commitProjectHistory.mock.calls.map(([request]) => request.patches[0].clips)).toEqual([
      expect.objectContaining({
        type: 'createClip',
        objectType: 'GenericScore',
        expected: { kind: 'keep' },
      }),
    ]);
  } finally {
    open.mockRestore();
  }
});

it.each(['scene', 'clip'])(
  'explains when a %s edit has no changes or a blank name',
  async (kind) => {
    placementFixture([{ name: 'Lead', beats: 2 }]);
    mount();
    const source =
      kind === 'scene' ? 'Verse, scene actions' : 'Verse, Band / Lead, Clip Lead, One-shot';
    await act(() =>
      page
        .getByRole('button', { name: source, exact: true })
        .click(kind === 'clip' ? { button: 'right' } : undefined),
    );
    await act(() => page.getByRole('menuitem', { name: 'Edit ' + kind }).click());
    const dialog = page.getByRole('dialog', { name: 'Edit ' + kind });
    const name = dialog.getByRole('textbox', { name: 'Name', exact: true });
    const apply = dialog.getByRole('button', { name: 'Apply', exact: true });
    const reason = dialog.getByText('Name cannot be blank.', { exact: true });
    const unchanged = 'There are no changes to apply.';
    const unchangedHint = dialog.getByText(unchanged, { exact: true });
    await expect.element(apply).toBeDisabled();
    await expect.element(apply).toHaveAccessibleDescription(unchanged);
    await expect.element(unchangedHint).toBeVisible();
    for (const invalid of ['', '   ']) {
      await act(() => name.fill(invalid));
      await expect.element(apply).toBeDisabled();
      await expect.element(reason).toBeVisible();
      await expect.element(name).toHaveAttribute('aria-invalid', 'true');
      await expect.element(name).toHaveAccessibleDescription('Name cannot be blank.');
      await expect.element(unchangedHint).not.toBeInTheDocument();
    }
    await act(() => name.fill('Renamed'));
    await expect.element(apply).toBeEnabled();
    await expect.element(reason).not.toBeInTheDocument();
    await act(() => name.fill(kind === 'scene' ? 'Verse' : 'Lead'));
    await expect.element(apply).toBeDisabled();
    await expect.element(apply).toHaveAccessibleDescription(unchanged);
    await expect.element(unchangedHint).toBeVisible();
    expect(commitProjectHistory).not.toHaveBeenCalled();
  },
);

it('lets an imported unnamed clip change color and mode without renaming', async () => {
  placementFixture([{ name: 'Lead', beats: 2, clipName: '' }]);
  mount();
  await act(() =>
    page
      .getByRole('button', { name: 'Verse, Band / Lead, Clip PianoRoll, One-shot' })
      .click({ button: 'right' }),
  );
  await act(() => page.getByRole('menuitem', { name: 'Edit clip' }).click());
  const dialog = page.getByRole('dialog', { name: 'Edit clip' });
  const name = dialog.getByRole('textbox', { name: 'Name', exact: true });
  const apply = dialog.getByRole('button', { name: 'Apply', exact: true });
  await expect.element(name).toHaveValue('');
  await expect.element(name).not.toHaveAttribute('aria-invalid', 'true');
  await expect.element(apply).toBeDisabled();
  await act(() => dialog.getByRole('button', { name: 'Color', exact: true }).click());
  const picker = dialog.getByRole('dialog', { name: 'Color picker', exact: true });
  const hex = picker.getByRole('textbox', { name: 'Hex color' });
  await expect.element(hex).toBeVisible();
  const initialColor = (hex.element() as HTMLInputElement).value;
  await hex.fill('#2468ac');
  await expect.element(apply).toBeEnabled();
  await hex.fill(initialColor);
  await expect.element(apply).toBeDisabled();
  await userEvent.keyboard('{Escape}');
  await expect.element(picker).not.toBeInTheDocument();
  const mode = dialog.getByRole('combobox', { name: 'Mode', exact: true });
  await mode.click();
  await page.getByRole('option', { name: 'Loop', exact: true }).click();
  await expect.element(apply).toBeEnabled();
  await dialog.getByRole('button', { name: 'Color', exact: true }).click();
  await hex.fill('#2468ac');
  await userEvent.keyboard('{Escape}');
  await expect.element(apply).toBeEnabled();
  await act(() => apply.click());
  const patch = commitProjectHistory.mock.calls[0]?.[0].patches[0].clips;
  expect(patch).toMatchObject({ type: 'updateClip', mode: 'loop', color: '#2468ac' });
  expect(patch).not.toHaveProperty('name');
});

it.each(['main', 'detached'])(
  'keeps the metadata pickers interactive and dismissible in a %s modal',
  async (kind) => {
    const { host, press } = keyboardHost(kind, 'clips-metadata-controls');
    placementFixture([{ name: 'Lead', beats: 2, clipName: 'Lead' }]);
    mount(host);
    act(() => rightClickAt(clipGridButton(host, leadBin)));
    const menuItem = () =>
      host.querySelector<HTMLElement>('[role="menuitem"][aria-label="Edit clip"]');
    await vi.waitFor(() => expect(menuItem()).toBeVisible());
    act(() => menuItem()!.click());
    const dialog = host.querySelector<HTMLDialogElement>('dialog[open]')!;
    expect(dialog).toBeTruthy();

    const mode = dialog.querySelector<HTMLButtonElement>('[role="combobox"]')!;
    act(() => mode.focus());
    await press('Enter');
    await vi.waitFor(() => {
      const listbox = dialog.querySelector('[role="listbox"]');
      expect(listbox).toBeVisible();
      expect(host.activeElement?.closest('[role="listbox"]')).toBe(listbox);
    });
    await press('End');
    expect(host.activeElement?.textContent).toBe('Loop');
    await press('Enter');
    expect(mode.textContent).toBe('Loop');

    const color = dialog.querySelector<HTMLButtonElement>('button[aria-label="Color"]')!;
    act(() => color.focus());
    await press('Enter');
    const hex = () => dialog.querySelector<HTMLInputElement>('[aria-label="Hex color"]');
    await vi.waitFor(() => {
      expect(hex()).toBeVisible();
      expect(host.activeElement?.getAttribute('aria-label')).toBe('Set color #ef4444');
    });
    if (kind === 'detached') expect(document.querySelector('dialog[open]')).toBeNull();
    await press('Escape');
    expect(hex()).toBeNull();
    expect(host.activeElement).toBe(color);
    act(() => color.click());
    await vi.waitFor(() => expect(hex()).toBeVisible());
    act(() => color.click());
    expect(hex()).toBeNull();
    expect(dialog.open).toBe(true);
    await press('Escape');
    expect(host.querySelector('dialog[open]')).toBeNull();
    expect(commitProjectHistory).not.toHaveBeenCalled();
  },
);

it.each(['main', 'detached'])(
  'keeps the active field focused when a %s Clips dialog rerenders',
  async (kind) => {
    const { host, press } = keyboardHost(kind, 'clips-dialog-rerenders');
    function TestDialog() {
      const [draft, setDraft] = useState('');
      return (
        <ClipsDialog
          title="Edit clip"
          action="Apply"
          onAccept={() => {}}
          onClose={() => {}}
          getFallbackFocus={() => host.body}
        >
          <input aria-label="Name" />
          <input
            aria-label="Draft"
            value={draft}
            onChange={(event) => setDraft(event.target.value)}
          />
        </ClipsDialog>
      );
    }
    mount(host, <TestDialog />);
    const draft = host.querySelector<HTMLInputElement>('[aria-label="Draft"]')!;
    act(() => draft.focus());
    await press('x');
    expect(draft.value).toBe('x');
    expect(host.activeElement).toBe(draft);
  },
);

async function openScenePreview() {
  await page.getByRole('button', { name: 'Verse, scene actions' }).click();
  await page.getByRole('menuitem', { name: 'Place in Score' }).click();
  const dialog = page.getByRole('dialog', { name: 'Place Scene in Score' });
  await expect.element(dialog).toBeVisible();
  return dialog;
}

it('shows the current placement error when a previous preview is stale', async () => {
  const fixture = placementFixture([{ name: 'Drums', beats: 4, loop: true }], 16);
  mount();
  const dialog = await openScenePreview();
  const beat = dialog.getByRole('spinbutton', { name: 'Insertion beat' });
  const refresh = dialog.getByRole('button', { name: 'Refresh Preview' });
  const place = dialog.getByRole('button', { name: 'Place in Score', exact: true });
  await expect.element(place).toBeEnabled();

  act(() => fixture.publish(1));
  const alert = dialog.getByRole('alert');
  await expect.element(alert).toHaveTextContent('The project changed. Refresh the preview.');
  await beat.fill('-5');
  await refresh.click();
  await expect.element(alert).toHaveTextContent('Enter a finite insertion beat at or after zero.');

  preview.mockResolvedValueOnce({ ok: false, reason: 'Could not calculate the new preview.' });
  await beat.fill('12');
  await refresh.click();
  await expect.element(alert).toHaveTextContent('Could not calculate the new preview.');
  await expect.element(place).toBeDisabled();
  expect(commitProjectHistory).not.toHaveBeenCalled();
});

it('explains why a changed duration needs a fresh preview before placement', async () => {
  const { tracks } = placementFixture([{ name: 'Drums', beats: 4, loop: true }], 16);
  mount();
  const dialog = await openScenePreview();
  const duration = page.getByRole('spinbutton', { name: 'Duration in beats' });
  const place = page.getByRole('button', { name: 'Place in Score', exact: true });
  const refresh = page.getByRole('button', { name: 'Refresh Preview' });
  const expectedPrompt = 'Duration changed. Refresh the preview before placing in Score.';
  const prompt = page.getByText(expectedPrompt);
  await expect.element(place).toBeEnabled();
  expect(dialog.element().textContent).toContain('Beats 16 to 20');
  for (const invalid of ['0', '-2']) {
    await duration.fill(invalid);
    await refresh.click();
    await expect
      .element(duration)
      .toHaveAccessibleDescription(
        'Enter a duration greater than zero, or leave it blank to use the scene length.',
      );
    await expect.element(duration).toHaveFocus();
    await expect.element(place).toBeDisabled();
    expect(preview).toHaveBeenCalledTimes(1);
  }
  await duration.fill('8');
  await expect.element(place).toBeDisabled();
  await expect.element(page.getByText('Previous preview · Beats 16 to 20')).toBeVisible();
  await expect.element(prompt).toBeVisible();
  await expect.element(page.getByRole('status')).toHaveTextContent(expectedPrompt);
  await expect.element(refresh).toHaveAccessibleDescription(expectedPrompt);
  expect(preview).toHaveBeenCalledTimes(1);

  act(() =>
    useProjectStore.setState((state) => ({
      transport: { ...state.transport, renderStartTime: 64 },
    })),
  );
  await expect.element(duration).toHaveFocus();
  await userEvent.keyboard('{Enter}');
  await expect.element(place).toBeEnabled();
  await expect.element(prompt).not.toBeInTheDocument();
  expect(dialog.element().textContent).toContain('Beats 16 to 24');
  expect(dialog.element().textContent).toContain('Beats 16 to 20');
  expect(dialog.element().textContent).toContain('Beats 20 to 24');
  expect(preview).toHaveBeenLastCalledWith(
    expect.objectContaining({ startBeat: 16, durationBeats: 8 }),
  );
  expect(commitProjectHistory).not.toHaveBeenCalled();
  expect(tracks[0]).toHaveLength(0);

  await userEvent.keyboard('{Enter}');
  await expect.element(dialog).not.toBeInTheDocument();
  expect(preview).toHaveBeenCalledTimes(2);
  expect(commitProjectHistory).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({
      patches: [
        {
          clips: expect.objectContaining({ type: 'place', startBeat: 16, durationBeats: 8 }),
        },
      ],
    }),
  );
});

it('holds the stopped playhead through refresh and retries the same mixed-scene proposal with one operation ID', async () => {
  const { scene } = placementFixture(
    [
      { name: 'Drums', beats: 4, loop: true },
      { name: 'Bass', beats: 16 },
      { name: 'Cymbal', beats: 1, audio: true },
    ],
    16,
  );
  mount();
  const dialog = await openScenePreview();
  const place = page.getByRole('button', { name: 'Place in Score', exact: true });
  await expect.element(place).toBeEnabled();
  expect(dialog.element().textContent).toContain('Beats 16 to 32');
  expect(dialog.element().textContent).toContain('Band / Drums · 4 items');
  expect(dialog.element().textContent).toContain('Beats 28 to 32');
  expect(dialog.element().textContent).toContain('Band / Bass · 1 item');
  expect(dialog.element().textContent).toContain('Band / Cymbal · 1 item');
  act(() =>
    useProjectStore.setState((s) => ({ transport: { ...s.transport, renderStartTime: 64 } })),
  );
  await page.getByRole('button', { name: 'Refresh Preview' }).click();
  await expect.element(place).toBeEnabled();
  expect(preview.mock.calls.map(([r]) => r.startBeat)).toEqual([16, 16]);
  commitProjectHistory.mockRejectedValueOnce(new Error('Reply lost'));
  await place.click();
  await expect.element(dialog.getByRole('alert')).toHaveTextContent('Reply lost');
  await place.click();
  await expect.element(dialog).not.toBeInTheDocument();
  const requests = commitProjectHistory.mock.calls.map(([request]) => request);
  expect(requests).toHaveLength(2);
  expect(requests[0].operationId).toBe(requests[1].operationId);
  expect(requests[1].patches).toEqual([
    {
      clips: {
        type: 'place',
        sceneId: scene.id,
        clipId: undefined,
        startBeat: 16,
        durationBeats: 16,
        previewRevision: 0,
      },
    },
  ]);
});

it('shows a true audio prefix and rejects a late proposal after another window publishes an edit', async () => {
  const { data, publish } = placementFixture([
    { name: 'Audio', beats: 3, audio: true, loop: true },
    { name: 'Bass', beats: 4 },
  ]);
  mount();
  const dialog = await openScenePreview();
  const place = page.getByRole('button', { name: 'Place in Score', exact: true });
  await expect.element(place).toBeEnabled();
  expect(dialog.element().textContent).toContain('Beats 3 to 4 · Partial');
  let complete!: () => void;
  preview.mockImplementationOnce(
    (request) =>
      new Promise((resolve) => {
        complete = () =>
          resolve({ ok: true, ...request, preview: previewClipPlacement(data, request) });
      }),
  );
  await page.getByRole('button', { name: 'Refresh Preview' }).click();
  await vi.waitFor(() => expect(complete).toBeTypeOf('function'));
  await act(async () => {
    publish(1);
    complete();
  });
  await expect.element(place).toBeDisabled();
  expect(dialog.element().textContent).toContain('The project changed. Refresh the preview.');
  expect(commitProjectHistory).not.toHaveBeenCalled();
});

it('shows an unsupported prefix until a whole boundary and blocks an overlap without blocking touching ends', async () => {
  const { data, tracks, publish } = placementFixture([
    { name: 'Drums', clipName: 'Broken rhythm', beats: 3, loop: true },
    { name: 'Bass', beats: 4 },
  ]);
  const existing = new PianoRoll();
  existing.setSubjectiveDuration(TimeDuration.beats(2));
  existing.setStartTime(TimePosition.beats(4));
  tracks[1]!.push(existing);
  mount();
  const dialog = await openScenePreview();
  const place = page.getByRole('button', { name: 'Place in Score', exact: true });
  await expect.element(page.getByRole('list', { name: 'Placement blockers' })).toBeVisible();
  await expect.element(place).toBeDisabled();
  expect(dialog.element().textContent).toMatch(/Band \/ Drums.*Broken rhythm.*beat 4.*6 beats/);
  await page.getByRole('spinbutton', { name: 'Duration in beats' }).fill('6');
  await page.getByRole('button', { name: 'Refresh Preview' }).click();
  await expect.element(place).toBeEnabled();
  expect(dialog.element().textContent).toContain('Band / Drums · 2 items');
  existing.setStartTime(TimePosition.beats(3.5));
  act(() => publish(1));
  await expect.element(place).toBeDisabled();
  await page.getByRole('button', { name: 'Refresh Preview' }).click();
  await expect.element(page.getByRole('list', { name: 'Placement blockers' })).toBeVisible();
  expect(dialog.element().textContent).toMatch(/Bass.*overlap/i);
  await expect.element(place).toBeDisabled();
  expect(commitProjectHistory).not.toHaveBeenCalled();
  existing.setStartTime(TimePosition.beats(4));
  act(() => publish(2));
  await page.getByRole('button', { name: 'Refresh Preview' }).click();
  await expect.element(place).toBeEnabled();
  commitProjectHistory.mockImplementation(async (request) => {
    expect(
      applyClipsPatch(data, request.patches[0].clips, {
        projectSessionId: 23,
        projectRevision: request.expectedRevision,
      }),
    ).toBe(true);
    return { status: 'committed' };
  });
  await place.click();
  await expect.element(dialog).not.toBeInTheDocument();
  expect(tracks[0]).toHaveLength(2);
  expect(tracks[1]).toHaveLength(2);
});

it('explains empty and Stop-only scenes when previewed from their keyboard menus', async () => {
  const { data, publish } = placementFixture([]);
  const clips = data.getClips();
  clips.renameScene(clips.addScene().id, 'Chorus');
  const original = data.saveToString();
  publish(0);
  mount();
  for (const [name, reason] of [
    ['Chorus', 'This scene is empty.'],
    ['Verse', 'This scene contains only Stop and Keep Playing slots.'],
  ]) {
    const row = page.getByRole('button', { name: name + ', scene actions' });
    act(() => (row.element() as HTMLButtonElement).focus());
    await choosePlacementWithKeyboard();
    await expect
      .element(page.getByRole('list', { name: 'Placement blockers' }))
      .toHaveTextContent(reason);
    await expect
      .element(page.getByRole('button', { name: 'Place in Score', exact: true }))
      .toBeDisabled();
    await userEvent.keyboard('{Escape}');
    await expect.element(row).toHaveFocus();
  }
  expect(commitProjectHistory).not.toHaveBeenCalled();
  expect(data.saveToString()).toBe(original);
});

async function choosePlacementWithKeyboard(clip = false) {
  await userEvent.keyboard(clip ? '{Shift>}{F10}{/Shift}' : '{Enter}');
  const action = page.getByRole('menuitem', { name: 'Place in Score' });
  await expect.element(action).toBeVisible();
  await userEvent.keyboard('p');
  await expect.element(action).toHaveFocus();
  await userEvent.keyboard('{Enter}');
}

it('names the clip length as the default for single-clip placement', async () => {
  placementFixture([{ name: 'Lead', beats: 2 }]);
  mount();
  const source = page.getByRole('button', { name: /Verse, Band \/ Lead/ });
  act(() => (source.element() as HTMLButtonElement).focus());
  await choosePlacementWithKeyboard(true);
  const dialog = page.getByRole('dialog', { name: 'Place Clip in Score' });
  const duration = dialog.getByRole('spinbutton', { name: 'Duration in beats' });
  await duration.fill('0');
  await dialog.getByRole('button', { name: 'Refresh Preview' }).click();
  await expect
    .element(duration)
    .toHaveAccessibleDescription(
      'Enter a duration greater than zero, or leave it blank to use the clip length.',
    );
});

it.each(['clip', 'scene'] as const)(
  'reports when the selected %s disappears while its preview is open',
  async (kind) => {
    const { data, scene, tracks, publish } = placementFixture([{ name: 'Lead', beats: 2 }]);
    mount();
    const source = page.getByRole('button', {
      name: kind === 'clip' ? /Verse, Band \/ Lead/ : 'Verse, scene actions',
    });
    act(() => (source.element() as HTMLButtonElement).focus());
    await choosePlacementWithKeyboard(kind === 'clip');
    const place = page.getByRole('button', { name: 'Place in Score', exact: true });
    await expect.element(place).toBeEnabled();
    const clips = data.getClips();
    act(() => {
      if (kind === 'scene') clips.removeScene(scene.id);
      else {
        const cell = scene.cells.find((entry) => entry.kind === 'clip')!;
        clips.clearCell(scene.id, cell.groupId, cell.trackId);
      }
      publish(1);
    });
    await expect.element(place).toBeDisabled();
    const refresh = page.getByRole('button', { name: 'Refresh Preview' });
    act(() => (refresh.element() as HTMLButtonElement).focus());
    await userEvent.keyboard('{Enter}');
    await expect
      .element(page.getByRole('list', { name: 'Placement blockers' }))
      .toHaveTextContent('The selected ' + kind + ' is no longer available.');
    await expect.element(place).toBeDisabled();
    await userEvent.keyboard('{Escape}');
    await expect
      .element(kind === 'clip' ? source : page.getByRole('button', { name: 'Create Scene' }))
      .toHaveFocus();
    expect(commitProjectHistory).not.toHaveBeenCalled();
    expect(tracks[0]).toHaveLength(0);
  },
);

function CopySourceScore() {
  const groups = useProjectStore((s) => s.score.layerGroups);
  const tempoMap = useProjectStore((s) => s.transport.tempoMap);
  const group = groups.find((g) => g.groupType === 'track')!;
  return (
    <TrackLayerGroupCanvas
      group={group}
      allLayerGroups={groups}
      projectSessionId={23}
      projectRevision={getProjectDocumentRevision()}
      scoreRootGroupId={group.groupId}
      scoreContainerPath={[]}
      totalBeats={16}
      pixelsPerBeat={25}
      snapEnabled={false}
      snapValue="BEAT"
      tempo={120}
      tempoMap={tempoMap}
      smpteFrameRate={30}
      meterMap={{ entries: [{ measure: 0, numBeats: 4, beatLength: 4, startBeat: 0 }] }}
    />
  );
}

function mountCopySources(host: Document) {
  const { data, tracks, publish } = placementFixture([
    { name: 'Lead', beats: 2 },
    { name: 'Bass', beats: 2 },
  ]);
  const destination = data.getClips().addScene();
  const source = new PianoRoll();
  source.setName('Score melody');
  source.setSubjectiveDuration(TimeDuration.beats(4));
  tracks[0]!.push(source);
  const melody = source.deepCopy();
  melody.setName('Later melody');
  melody.setStartTime(TimePosition.beats(8));
  tracks[0]!.push(melody);
  const live = data.getLiveData();
  const member = new LiveObject();
  member.setEnabled(true);
  member.setSoundObject(source.deepCopy());
  const other = new LiveObject();
  const bass = new PianoRoll();
  bass.setName('Live bass');
  other.setSoundObject(bass);
  const bins = new LiveObjectBins(2, 1);
  bins.setLiveObject(0, 0, member);
  bins.setLiveObject(1, 0, other);
  live.setLiveObjectBins(bins);
  const set = new LiveObjectSet();
  set.setName('Both');
  set.setLiveObjectIds([member.getUniqueId(), other.getUniqueId()]);
  live.getLiveObjectSets().add(set);
  const originalLive = live.saveAsXML().toXml();
  publish(0);
  const { score } = useProjectStore.getState();
  const group = score.layerGroups.find((g) => g.groupType === 'track')!;
  if (group.groupType !== 'track') throw new Error('Missing Track group');
  const melodyId = group.layers[0]!.items.find((item) => item.name === 'Later melody')!.objectId;
  const clipboard = useScoreSelectionStore.getState().clipboard;
  commitProjectHistory.mockImplementation(async (request) => {
    const context = { projectSessionId: 23, projectRevision: request.expectedRevision };
    expect(applyClipsPatch(data, request.patches[0].clips, context)).toBe(true);
    publish(request.expectedRevision + 1);
    return { status: 'committed' };
  });
  mount(
    host,
    <>
      <CopySourceScore />
      <div className="h-96">
        <LiveSpaceTab />
      </div>
    </>,
  );
  return {
    data,
    destination,
    live,
    member,
    other,
    source,
    melodyId,
    originalLive,
    clipboard,
    tracks,
    publish,
  };
}

function readClipboardFrom(data: BlueData) {
  window.blueAPI.readScoreObjectXml = vi.fn(
    async (target) =>
      resolveEditorTarget(data, createScoreObjectPropertiesTarget(target))
        ?.sObj.saveAsXML()
        .toXml() ?? null,
  );
}

function rightClickAt(target: HTMLElement, x = 5, y = 5) {
  const bounds = target.getBoundingClientRect();
  const host = target.ownerDocument.defaultView!;
  act(() =>
    target.dispatchEvent(
      new host.MouseEvent('contextmenu', {
        button: 2,
        bubbles: true,
        cancelable: true,
        clientX: bounds.left + x,
        clientY: bounds.top + y,
      }),
    ),
  );
}

it('keeps the source and shared clipboard when a cut cannot read the SoundObject', async () => {
  placementFixture([{ name: 'Lead', beats: 2 }]);
  const previous = [
    {
      objectId: 'prior',
      objectType: 'PianoRoll',
      name: 'Prior',
      startBeats: 0,
      durationBeats: 2,
      backgroundColor: 0,
      isContainer: false,
      groupId: 'clips',
      layerIndex: 0,
    },
  ];
  useScoreSelectionStore.getState().copySelected(previous);
  window.blueAPI.readScoreObjectXml = vi.fn().mockResolvedValue(null);
  mount();
  const toastError = vi.spyOn(toast, 'error').mockImplementation(() => '');
  try {
    const body = page.getByRole('button', { name: 'Verse, Band / Lead, Clip Lead, One-shot' });
    await body.click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Cut', exact: true }).click();
    await vi.waitFor(() =>
      expect(toastError).toHaveBeenCalledWith('Could not read this SoundObject.'),
    );
    expect(document.querySelector('[role="alert"]:not(:empty)')).toBeNull();
    await expect.element(body).toBeVisible();
    expect(commitProjectHistory).not.toHaveBeenCalled();
    expect(useScoreSelectionStore.getState().clipboard).toBe(previous);
  } finally {
    toastError.mockRestore();
  }
});

it('uses the Score and Clips popup menus to cut and paste a SoundObject both ways', async () => {
  const fixture = placementFixture([{ name: 'Lead', beats: 2 }]);
  const { data, tracks, scene, publish } = fixture;
  const phrase = new PianoRoll();
  phrase.setName('Timeline melody');
  phrase.setStartTime(TimePosition.beats(0));
  phrase.setSubjectiveDuration(TimeDuration.beats(2));
  tracks[0]!.push(phrase);
  publish(0);
  const apply = vi
    .spyOn(useProjectStore.getState(), 'applyProjectDocumentPatch')
    .mockImplementation(async (patch) => {
      const revision = getProjectDocumentRevision();
      expect(
        applyProjectDocumentPatch(data, patch, { projectSessionId: 23, projectRevision: revision }),
      ).toBe(true);
      publish(revision + 1);
    });
  const library = vi
    .spyOn(useLibraryStore.getState(), 'captureScoreSoundObject')
    .mockResolvedValue(true);
  readClipboardFrom(data);
  useCanonicalClipCommits(fixture);
  try {
    mount(
      document,
      <>
        <div style={{ height: 190 }}>
          <ClipsPanel />
        </div>
        <div style={{ height: 220 }}>
          <CopySourceScore />
        </div>
      </>,
    );
    const track = document.querySelector<HTMLElement>('[data-track-layer-group="true"]')!;
    rightClickAt(track, 12, 10);
    await page.getByRole('menuitem', { name: /^Cut/ }).click();
    await vi.waitFor(() => expect(tracks[0]).toHaveLength(0));
    expect(useScoreSelectionStore.getState().clipboard[0]?.serializedXml).toContain(
      'Timeline melody',
    );
    const empty = page.getByRole('button', { name: 'Verse, Band / Keep, Keep Playing' });
    await empty.click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Paste', exact: true }).click();
    const clip = page.getByRole('button', {
      name: 'Verse, Band / Keep, Clip Timeline melody, One-shot',
    });
    await expect.element(clip).toBeVisible();
    await clip.click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Cut', exact: true }).click();
    await expect.element(empty).toBeVisible();
    expect(scene.cells.filter((c) => c.kind === 'clip')).toHaveLength(1);
    rightClickAt(track, 125, 10);
    await page.getByRole('menuitem', { name: 'Paste', exact: true }).click();
    await vi.waitFor(() => expect(tracks[0]).toHaveLength(1));
    expect(tracks[0]![0]).toBeInstanceOf(PianoRoll);
    expect(tracks[0]![0]!.getName()).toBe('Timeline melody');
    expect(tracks[0]![0]!.getStartTime().toBeats(data.getScore().getTimeContext())).toBe(5);
    expect(commitProjectHistory.mock.calls.map(([request]) => request.label)).toEqual([
      'Paste clip',
      'Cut clip',
    ]);
  } finally {
    apply.mockRestore();
    library.mockRestore();
  }
});

it.each(['docked', 'detached'])(
  'pastes directly over a Stop marker or clip in a %s Clips panel',
  async (kind) => {
    const { host, press } = keyboardHost(kind, 'clips-clipboard-test');
    const fixture = placementFixture([{ name: 'Lead', beats: 3, loop: true }]);
    readClipboardFrom(fixture.data);
    useCanonicalClipCommits(fixture);
    mount(host);
    const body = (name: string) =>
      host.querySelector<HTMLButtonElement>(`button[aria-label="${name}"]`)!;
    const source = body('Verse, Band / Lead, Clip Lead, Loop');
    const marker = body('Verse, Band / Stop, Stop');
    act(() => source.focus());
    await press('Shift+F10');
    const copy = host.querySelector<HTMLElement>('[role="menuitem"][aria-label="Copy"]')!;
    expect(copy).toBeTruthy();
    act(() => copy.click());
    await vi.waitFor(() =>
      expect(useScoreSelectionStore.getState().clipboard[0]).toMatchObject({
        name: 'Lead',
        clipMode: 'loop',
      }),
    );
    expect(commitProjectHistory).not.toHaveBeenCalled();
    const paste = (bin: HTMLElement) =>
      act(() => {
        bin.focus();
        bin.dispatchEvent(
          new host.defaultView!.KeyboardEvent('keydown', {
            key: 'v',
            ctrlKey: true,
            bubbles: true,
            cancelable: true,
          }),
        );
      });
    paste(marker);
    const copied = () => body('Verse, Band / Stop, Clip Lead, Loop');
    await vi.waitFor(() => expect(copied()).toBeTruthy());
    expect(host.querySelector('dialog[open]')).toBeNull();
    expect(commitProjectHistory).toHaveBeenCalledTimes(1);
    const firstPaste = commitProjectHistory.mock.calls[0]![0].patches[0].clips;
    expect(firstPaste.expected).toEqual({ kind: 'stop' });
    paste(copied());
    await vi.waitFor(() => expect(commitProjectHistory).toHaveBeenCalledTimes(2));
    expect(host.querySelector('dialog[open]')).toBeNull();
    expect(commitProjectHistory.mock.calls[1]![0].patches[0].clips.expected).toEqual({
      kind: 'clip',
      clipId: firstPaste.clipId,
    });
  },
);

it('copies from the actual Score and Blue Live menus through the destination picker', async () => {
  const { data, destination, live, source, originalLive, clipboard, tracks } =
    mountCopySources(document);
  async function copyMenu(target: HTMLElement) {
    const bounds = target.getBoundingClientRect();
    act(() =>
      target.dispatchEvent(
        new MouseEvent('contextmenu', {
          button: 2,
          bubbles: true,
          cancelable: true,
          clientX: bounds.left + 12,
          clientY: bounds.top + 10,
        }),
      ),
    );
    await page.getByRole('menuitem', { name: 'Copy to Clips…' }).click();
    const picker = page.getByRole('dialog', { name: 'Copy to Clips' });
    await expect.element(picker).toBeVisible();
    await page.getByRole('combobox', { name: 'Scene' }).click();
    await page.getByRole('option', { name: destination.name, exact: true }).click();
  }
  await copyMenu(document.querySelector<HTMLElement>('[data-track-layer-group="true"]')!);
  const track = page.getByRole('combobox', { name: 'Track' });
  await expect.element(track).toBeDisabled();
  const fixedTrack = 'Score copies stay on the source Track to keep its routing.';
  await expect.element(track).toHaveAccessibleDescription(fixedTrack);
  await expect.element(page.getByText(fixedTrack)).toBeVisible();
  expect(commitProjectHistory).not.toHaveBeenCalled();
  await page.getByRole('button', { name: 'Copy', exact: true }).click();
  await expect.element(page.getByRole('dialog')).not.toBeInTheDocument();
  await copyMenu(
    document.querySelector<HTMLElement>('[data-blue-live-cell][data-column="0"][data-row="0"]')!,
  );
  await expect.element(track).toBeEnabled();
  await expect.element(page.getByText(fixedTrack)).not.toBeInTheDocument();
  const copy = page.getByRole('button', { name: 'Copy', exact: true });
  await expect.element(copy).toBeDisabled();
  await track.click();
  await page.getByRole('option', { name: 'Band / Bass', exact: true }).click();
  await copy.click();
  await expect.element(page.getByRole('dialog')).not.toBeInTheDocument();
  expect(commitProjectHistory.mock.calls.map(([r]) => r.patches[0].clips.type)).toEqual([
    'copyScore',
    'copyLive',
  ]);
  expect(
    data
      .getClips()
      .getScene(destination.id)
      ?.cells.map((c) => c.trackId),
  ).toEqual(tracks.map((t) => t.getUniqueId()));
  expect(source.getName()).toBe('Score melody');
  expect(live.saveAsXML().toXml()).toBe(originalLive);
  expect(useScoreSelectionStore.getState().clipboard).toBe(clipboard);
});

it('reports a stale detached picker without replacing the bin or opening an editor', async () => {
  const { host, press } = keyboardHost('detached', 'clips-stale-picker');
  const fixture = placementFixture([{ name: 'Lead', beats: 2 }]);
  const open = vi.spyOn(useWorkbenchStore.getState(), 'openPanel').mockImplementation(() => {});
  const submit = mockAudioImport(host.defaultView!, fixture);
  submit.mockResolvedValueOnce({
    status: 'stale',
    message: 'The destination changed. Import again.',
  });
  mount(host);
  const bin = host.querySelector<HTMLButtonElement>(
    'button[aria-label="Verse, Band / Lead, Clip Lead, One-shot"]',
  )!;
  try {
    act(() => bin.focus());
    await press('Shift+F10');
    await vi.waitFor(() =>
      expect(
        host.querySelector('[role="menuitem"][aria-label="Replace with audio file…"]'),
      ).toBeTruthy(),
    );
    await press('r');
    await vi.waitFor(() =>
      expect(host.activeElement?.getAttribute('aria-label')).toBe('Replace with audio file…'),
    );
    const toastError = vi.spyOn(toast, 'error').mockImplementation(() => '');
    try {
      await press('Enter');
      await vi.waitFor(() =>
        expect(host.querySelector('[role="alert"]')).toHaveTextContent(
          'The destination changed. Import again.',
        ),
      );
      expect(toastError).not.toHaveBeenCalled();
    } finally {
      toastError.mockRestore();
    }
    expect(submit).toHaveBeenCalledWith(
      expect.objectContaining({ expected: { kind: 'clip', clipId: 'clip-0' } }),
    );
    expect(bin.isConnected).toBe(true);
    expect(open).not.toHaveBeenCalled();
  } finally {
    open.mockRestore();
  }
});

function keyboardHost(hostKind: string, windowName: string) {
  if (hostKind === 'detached') {
    popout = window.open('about:blank', windowName, 'popup,width=850,height=700');
    expect(popout).toBeTruthy();
  }
  const host = popout?.document ?? document;
  if (popout) {
    for (const style of document.head.querySelectorAll('style, link[rel="stylesheet"]'))
      host.head.appendChild(style.cloneNode(true));
  }
  const press = async (key: string) => {
    await act(async () => {
      if (popout) await vi.waitFor(() => commands.pressPopoutKey(windowName, key));
      else if (key === 'Shift+F10') await userEvent.keyboard('{Shift>}{F10}{/Shift}');
      else await userEvent.keyboard(key === 'Space' ? '[Space]' : `{${key}}`);
    });
  };
  const tabTo = async (target: HTMLElement) => {
    expect(target).toBeTruthy();
    for (let i = 0; i < 40 && host.activeElement !== target; i++) {
      const group = target.closest('[data-track-layer-group]');
      const active = host.activeElement;
      if (
        group &&
        target.hasAttribute('data-track-item-actions') &&
        active?.hasAttribute('data-track-item-actions') &&
        group.contains(active)
      ) {
        const bars = [...group.querySelectorAll('[data-track-item-actions]')];
        await press(bars.indexOf(active) < bars.indexOf(target) ? 'ArrowRight' : 'ArrowLeft');
      } else await press('Tab');
    }
    expect(host.activeElement).toBe(target);
  };
  return { host, press, tabTo };
}

function mockAudioImport(window: Window, fixture: ReturnType<typeof placementFixture>) {
  const submit = vi.fn<(intent: AudioClipImportIntent) => Promise<AudioClipImportResult>>(
    async (intent) => {
      const item = new AudioClip();
      item.setName('Imported take');
      item.setAudioFile('recordings/take.wav');
      item.setAudioDuration(1);
      item.setSubjectiveDuration(TimeDuration.seconds(1));
      const clipId = `imported-${intent.track.projectRevision}`;
      applyClipsPatch(
        fixture.data,
        {
          type: 'pasteClip',
          sceneId: intent.sceneId,
          track: intent.track,
          expected: intent.expected,
          mode: 'oneShot',
          clipId,
          serializedXml: item.saveAsXML().toXml(),
        },
        {
          projectSessionId: intent.track.projectSessionId,
          projectRevision: intent.track.projectRevision,
        },
      );
      const revision = intent.track.projectRevision + 1;
      fixture.publish(revision);
      return { status: 'created', clipId, receipt: { changed: true, revision, sessionId: 23 } };
    },
  );
  window.blueAPI = { ...globalThis.window.blueAPI, importAudioClip: submit };
  return submit;
}

it.each(['docked', 'detached'])(
  'settles focused AudioClip names in the %s Properties host before native saves',
  async (kind) => {
    const { host, press } = keyboardHost(kind, 'audio-clip-name-properties');
    const { data, publish, tracks } = placementFixture([
      { name: 'First bin', beats: 4, audio: true },
      { name: 'Second bin', beats: 4, audio: true },
    ]);
    const timeline = new AudioClip();
    timeline.setName('Score recording');
    timeline.setAudioFile('media/score.wav');
    timeline.setAudioDuration(4);
    timeline.setSubjectiveDuration(TimeDuration.seconds(4));
    tracks[0]!.push(timeline);
    publish(0);
    const snapshot = createProjectEditorSnapshot(data, null, 23, 'band');
    const cells = snapshot.clips?.scenes[0]?.cells;
    const first = cells?.[0];
    const second = cells?.[1];
    if (first?.kind !== 'clip' || second?.kind !== 'clip') throw new Error('Missing bin targets');
    const target =
      kind === 'detached'
        ? first.editorTarget
        : snapshot.score?.layerGroups.find((group) => group.groupType === 'track')?.layers[0]
            ?.items[0]?.editorTarget;
    if (!target) throw new Error('Missing AudioClip properties target');
    const getScoreObjectEditorDocument = vi.fn<typeof window.blueAPI.getScoreObjectEditorDocument>(
      async (request) => createScoreObjectEditorDocument(data, request),
    );
    const commit = vi.fn<typeof window.blueAPI.commitProjectDocumentPatches>(
      async (patches, options) => {
        const revision = options?.expectedRevision ?? getProjectDocumentRevision();
        expect(
          applyProjectDocumentPatch(data, patches[0]!, {
            projectSessionId: 23,
            projectRevision: revision,
          }),
        ).toBe(true);
        publish(revision + 1);
        return { documentId: 'band', revision: revision + 1, sessionId: 23, changed: true };
      },
    );
    const view = host.defaultView!;
    Object.assign(window.blueAPI, {
      commitProjectDocumentPatches: commit,
      getScoreObjectEditorDocument,
    });
    view.blueAPI = window.blueAPI;
    useScoreSelectionStore.getState().select(target.selectionId, false, target);
    await act(async () => mount(host, <ScoreObjectPropertiesPanel />));

    const field = () => host.querySelector<HTMLInputElement>('input[aria-label="Name"]')!;
    const type = (name: string) =>
      act(() => {
        const input = field();
        input.focus();
        Object.getOwnPropertyDescriptor(view.HTMLInputElement.prototype, 'value')!.set!.call(
          input,
          name,
        );
        input.dispatchEvent(new view.Event('input', { bubbles: true }));
      });
    const save = async (barrierId: string) => {
      await act(async () => {
        await handleProjectHistoryBoundary({ barrierId, reason: 'save' }, () =>
          settleHistoryEditors(host),
        );
        handleProjectHistoryRelease({ barrierId });
      });
      expect(acknowledgeHistoryBoundary).toHaveBeenLastCalledWith(
        expect.objectContaining({ barrierId, outstandingPrefixCount: 0 }),
      );
      return BlueData.loadFromString(data.saveToString());
    };

    await vi.waitFor(() => expect(field()).toBeTruthy());
    type('Saved while the field has focus');
    expect(host.activeElement).toBe(field());
    expect(resolveEditorTarget(await save('save-name'), target)?.sObj.getName()).toBe(
      'Saved while the field has focus',
    );
    type('Discard this name');
    await press('Escape');
    await press('Tab');
    expect(commit).toHaveBeenCalledTimes(1);
    expect(field().value).toBe('Saved while the field has focus');
    type('Saved by Save As');
    expect(resolveEditorTarget(await save('save-as-name'), target)?.sObj.getName()).toBe(
      'Saved by Save As',
    );

    // Main can publish the replay while the renderer queue is still paused.
    const replay = async (reason: 'undo' | 'redo', name: string, revision: number) => {
      const barrierId = `replay-name-${reason}`;
      try {
        await act(async () => {
          await handleProjectHistoryBoundary({ barrierId, reason }, () =>
            settleHistoryEditors(host, reason),
          );
          resolveEditorTarget(data, target)!.sObj.setName(name);
          setProjectHistoryProjection({
            canUndo: reason === 'redo',
            canRedo: reason === 'undo',
            undoLabel: reason === 'redo' ? 'Rename Audio Clip' : null,
            redoLabel: reason === 'undo' ? 'Rename Audio Clip' : null,
            cursor: reason === 'redo' ? 2 : 1,
            length: 2,
            retainedBytes: 1,
            savedStateId: 'saved',
            stateId: reason === 'redo' ? 'saved' : 'previous',
            revision,
          });
        });
        await vi.waitFor(() => expect(field()?.value).toBe(name));
      } finally {
        act(() => handleProjectHistoryRelease({ barrierId }));
      }
    };
    try {
      await replay('undo', 'Saved while the field has focus', 3);
      await replay('redo', 'Saved by Save As', 4);
    } finally {
      act(() => setProjectHistoryProjection(null));
    }

    type('Discard after target switch');
    act(() => useScoreSelectionStore.getState().select(second.clipId, false, second.editorTarget));
    await vi.waitFor(() => expect(field()?.value).toBe('Second bin'));
    expect(resolveEditorTarget(await save('save-after-selection'), target)?.sObj.getName()).toBe(
      'Saved by Save As',
    );
    expect(commit.mock.calls.map(([, options]) => options?.label)).toEqual([
      'Rename Audio Clip',
      'Rename Audio Clip',
    ]);
  },
);

it.each(['docked', 'detached'])(
  'commits each AudioClip color edit once and cancels superseded drafts in the %s Properties host',
  async (kind) => {
    const { host, press } = keyboardHost(kind, 'audio-clip-color-properties');
    const { data, publish, tracks } = placementFixture([
      { name: 'Color bin', beats: 4, audio: true },
    ]);
    const timeline = new AudioClip();
    timeline.setName('Color on Score');
    timeline.setAudioFile('media/color.wav');
    timeline.setAudioDuration(4);
    timeline.setSubjectiveDuration(TimeDuration.seconds(4));
    tracks[0]!.push(timeline);
    publish(0);
    const snapshot = createProjectEditorSnapshot(data, null, 23, 'band');
    const cell = snapshot.clips?.scenes[0]?.cells[0];
    if (cell?.kind !== 'clip') throw new Error('Missing color bin');
    const scoreTarget = snapshot.score?.layerGroups.find((group) => group.groupType === 'track')
      ?.layers[0]?.items[0]?.editorTarget;
    if (!scoreTarget) throw new Error('Missing Score color target');
    const target = kind === 'docked' ? scoreTarget : cell.editorTarget;
    const otherTarget = kind === 'docked' ? cell.editorTarget : scoreTarget;
    const currentColor = (project = data) =>
      resolveEditorTarget(project, target)?.sObj.getBackgroundColor();
    const commit = vi.fn<typeof window.blueAPI.commitProjectDocumentPatches>(
      async (patches, options) => {
        const revision = options?.expectedRevision ?? getProjectDocumentRevision();
        expect(
          applyProjectDocumentPatch(data, patches[0]!, {
            projectSessionId: 23,
            projectRevision: revision,
          }),
        ).toBe(true);
        publish(revision + 1);
        return { documentId: 'band', revision: revision + 1, sessionId: 23, changed: true };
      },
    );
    Object.assign(window.blueAPI, {
      commitProjectDocumentPatches: commit,
      getScoreObjectEditorDocument: async (
        request: Parameters<typeof window.blueAPI.getScoreObjectEditorDocument>[0],
      ) => createScoreObjectEditorDocument(data, request),
    });
    const view = host.defaultView!;
    view.blueAPI = window.blueAPI;
    useScoreSelectionStore.getState().select(target.selectionId, false, target);
    await act(async () => mount(host, <ScoreObjectPropertiesPanel />));

    const picker = () => host.querySelector('[aria-label="Color picker"]');
    const open = async () => {
      const trigger = () =>
        host.querySelector<HTMLButtonElement>('[aria-label="Score object color"]');
      await vi.waitFor(() => expect(trigger()).toBeTruthy());
      act(() => trigger()!.click());
      await vi.waitFor(() => {
        expect(picker()).toBeTruthy();
        expect(picker()!.getAttribute('style')).not.toContain('visibility: hidden');
      });
    };
    const input = (label: string) =>
      host.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`)!;
    const hex = () => input('Hex color');
    const hue = () => input('Hue');
    const update = (field: HTMLInputElement, value: string) =>
      act(() => {
        Object.getOwnPropertyDescriptor(view.HTMLInputElement.prototype, 'value')!.set!.call(
          field,
          value,
        );
        field.dispatchEvent(new view.Event('input', { bubbles: true }));
      });
    const pointer = (target: EventTarget, type: 'pointerdown' | 'pointerup' | 'pointercancel') =>
      act(() => {
        target.dispatchEvent(
          new view.PointerEvent(type, { bubbles: true, pointerId: 1, isPrimary: true, button: 0 }),
        );
      });
    const flush = () => act(async () => useProjectStore.getState().flushPendingPatches());
    const settle = async (reason: 'save' | 'undo', barrierId: string) => {
      await act(async () => {
        await handleProjectHistoryBoundary({ barrierId, reason }, () =>
          settleHistoryEditors(host, reason),
        );
        handleProjectHistoryRelease({ barrierId });
      });
      expect(acknowledgeHistoryBoundary).toHaveBeenLastCalledWith(
        expect.objectContaining({
          barrierId,
          outstandingPrefixCount: 0,
        }),
      );
    };

    await open();
    act(() =>
      picker()!.querySelector<HTMLButtonElement>('[aria-label="Set color #ef4444"]')!.click(),
    );
    await flush();
    expect(currentColor()).toBe(0xffef4444 | 0);

    pointer(hue(), 'pointerdown');
    for (const value of ['45', '90', '180']) update(hue(), value);
    expect(commit).toHaveBeenCalledTimes(1);
    expect(currentColor()).toBe(0xffef4444 | 0);
    pointer(host.body, 'pointerup');
    await flush();
    expect(commit).toHaveBeenCalledTimes(2);
    expect(currentColor()).toBe(0xff43efef | 0);

    act(() => hue().focus());
    await press('ArrowRight');
    await flush();
    expect(commit).toHaveBeenCalledTimes(3);
    const fromKeyboard = currentColor();

    act(() => hex().focus());
    update(hex(), '#123456');
    await press('Escape');
    await flush();
    expect(picker()).toBeNull();
    expect(currentColor()).toBe(fromKeyboard);
    expect(commit).toHaveBeenCalledTimes(3);

    await open();
    pointer(hue(), 'pointerdown');
    update(hue(), '45');
    const oldSlider = hue();
    await settle('undo', 'undo-before-color-release');
    pointer(oldSlider, 'pointerup');
    await flush();
    expect(picker()).toBeNull();
    expect(currentColor()).toBe(fromKeyboard);
    expect(commit).toHaveBeenCalledTimes(3);

    await open();
    act(() => hex().focus());
    expect(host.activeElement).toBe(hex());
    update(hex(), '#123456');
    await press('Enter');
    await flush();
    expect(currentColor()).toBe(0xff123456 | 0);

    act(() => hex().focus());
    update(hex(), '#654321');
    await settle('save', 'native-save-color');
    expect(currentColor(BlueData.loadFromString(data.saveToString()))).toBe(0xff654321 | 0);
    expect(commit).toHaveBeenCalledTimes(5);

    await open();
    act(() => hex().focus());
    update(hex(), '#765432');
    await settle('save', 'native-save-as-color');
    expect(currentColor(BlueData.loadFromString(data.saveToString()))).toBe(0xff765432 | 0);

    await open();
    pointer(hue(), 'pointerdown');
    update(hue(), '300');
    pointer(host.body, 'pointercancel');
    expect(picker()).toBeNull();
    expect(currentColor()).toBe(0xff765432 | 0);

    await open();
    pointer(hue(), 'pointerdown');
    update(hue(), '300');
    const unmountedSlider = hue();
    act(() =>
      useScoreSelectionStore.getState().select(otherTarget.selectionId, false, otherTarget),
    );
    await vi.waitFor(() => expect(picker()).toBeNull());
    pointer(unmountedSlider, 'pointerup');
    await settle('save', 'save-after-color-target-switch');
    expect(currentColor()).toBe(0xff765432 | 0);
    expect(commit.mock.calls.map(([, options]) => [options?.label, options?.phase])).toEqual(
      Array.from({ length: 6 }, () => ['Change Audio Clip Color', 'single']),
    );
  },
);

it('settles focused drafts and cancels a superseded relink from a detached AudioClip editor', async () => {
  const { host } = keyboardHost('detached', 'detached-audio-clip-editor');
  const fixture = placementFixture([{ name: 'Audio', beats: 4, audio: true }]);
  const { data, scene, publish, tracks } = fixture;
  const trackId = tracks[0]!.getUniqueId();
  const cell = scene.cells.find((candidate) => candidate.trackId === trackId);
  if (cell?.kind !== 'clip' || !(cell.item instanceof AudioClip)) throw new Error('Missing clip');
  const target = {
    ownerKind: 'clips',
    displayContext: 'clips',
    selectionId: cell.id,
    selectedObjectType: 'AudioClip',
    editorObjectType: 'AudioClip',
    supportsTimeBehavior: false,
    supportsRepeatPoint: false,
    supportsNoteProcessorChain: false,
    clips: { sceneId: scene.id, trackId, groupId: cell.groupId, clipId: cell.id },
  } as const;
  window.blueAPI.getScoreObjectEditorDocument = async (request) =>
    createScoreObjectEditorDocument(data, request);
  const reply =
    Promise.withResolvers<Awaited<ReturnType<typeof window.blueAPI.editAudioClipMedia>>>();
  const editAudioClipMedia = vi.fn<typeof window.blueAPI.editAudioClipMedia>(async ({ kind }) =>
    kind === 'cancel' ? { status: 'cancelled' } : reply.promise,
  );
  const commitDraft = vi.fn<typeof window.blueAPI.commitProjectDocumentPatches>(
    async (patches, options) => {
      const revision = options?.expectedRevision ?? getProjectDocumentRevision();
      expect(
        applyProjectDocumentPatch(data, patches[0]!, {
          projectSessionId: 23,
          projectRevision: revision,
        }),
      ).toBe(true);
      publish(revision + 1);
      return { documentId: 'band', revision: revision + 1, sessionId: 23, changed: true };
    },
  );
  window.blueAPI.commitProjectDocumentPatches = commitDraft;
  window.blueAPI.getProjectDocument = async () =>
    createProjectEditorSnapshot(data, null, 23, 'band');
  const view = host.defaultView!;
  view.blueAPI = { ...window.blueAPI, editAudioClipMedia };
  useScoreSelectionStore.getState().select(cell.id, false, target);
  await act(async () => mount(host, <ScoreObjectEditorPanel />));

  async function settleDraft(label: string, value: string) {
    const input = host.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`)!;
    expect(input).toBeTruthy();
    act(() => {
      input.focus();
      Object.getOwnPropertyDescriptor(view.HTMLInputElement.prototype, 'value')!.set!.call(
        input,
        value,
      );
      input.dispatchEvent(new view.Event('input', { bubbles: true }));
    });
    expect(host.activeElement).toBe(input);
    expect(input.value).toBe(value);
    const barrierId = `save-${label}`;
    await act(async () => {
      await handleProjectHistoryBoundary({ barrierId, reason: 'save' }, () =>
        settleHistoryEditors(host),
      );
      handleProjectHistoryRelease({ barrierId });
    });
    expect(acknowledgeHistoryBoundary).toHaveBeenCalledWith(
      expect.objectContaining({ barrierId, outstandingPrefixCount: 0 }),
    );
  }

  await vi.waitFor(() => expect(host.querySelector('[aria-label="Source BPM"]')).toBeTruthy());
  await settleDraft('Source BPM', '129');
  expect(cell.item.getExcerpt()?.sourceBpm).toBe(129);
  await settleDraft('Gain (dB)', '-4');
  expect(cell.item.getGainDb()).toBe(-4);
  expect(commitDraft.mock.calls.map(([, options]) => options?.label)).toEqual([
    'Fit Audio Clip to Beats',
    'Edit Audio Clip Gain',
  ]);

  act(() =>
    host.querySelector<HTMLButtonElement>('button[aria-label="Replace Audio File"]')!.click(),
  );
  await vi.waitFor(() => expect(editAudioClipMedia).toHaveBeenCalledOnce());
  expect(editAudioClipMedia.mock.calls[0]![0]).toMatchObject({
    kind: 'relink',
    clips: target.clips,
  });
  const { requestId } = editAudioClipMedia.mock.calls[0]![0];
  act(() => useScoreSelectionStore.getState().clearSelection());
  expect(editAudioClipMedia).toHaveBeenLastCalledWith({ kind: 'cancel', requestId });
  await act(async () => reply.resolve({ status: 'error', message: 'Superseded file' }));
  expect(host.body.textContent).not.toContain('Superseded file');
  expect(commitDraft).toHaveBeenCalledTimes(2);
});

it.each(['docked', 'detached'])(
  'uses the %s window picker from the keyboard and opens the bin-owned AudioClip editor',
  async (kind) => {
    const { host, tabTo, press } = keyboardHost(kind, 'clips-native-picker');
    const fixture = placementFixture([]);
    const open = vi.spyOn(useWorkbenchStore.getState(), 'openPanel').mockImplementation(() => {});
    const submit = mockAudioImport(host.defaultView!, fixture);
    submit.mockResolvedValueOnce({ status: 'cancelled' });
    submit.mockResolvedValueOnce({ status: 'rejected', message: 'Could not read missing.wav.' });
    const toastError = vi.spyOn(toast, 'error').mockImplementation(() => '');
    mount(host);
    const bin = () =>
      host.querySelector<HTMLButtonElement>('button[aria-label="Verse, Band / Stop, Stop"]')!;
    async function keyboardImport() {
      await tabTo(bin());
      await press('Shift+F10');
      await vi.waitFor(() =>
        expect(
          host.querySelector('[role="menuitem"][aria-label="Import audio file…"]'),
        ).toBeTruthy(),
      );
      if (popout) expect(document.querySelector('[role="menu"]')).toBeNull();
      await press('i');
      await vi.waitFor(() =>
        expect(host.activeElement?.getAttribute('aria-label')).toBe('Import audio file…'),
      );
      await press('Enter');
    }
    try {
      await tabTo(host.querySelector<HTMLElement>('button[aria-label="Launch scene Verse"]')!);
      await press('ArrowRight');
      expect(host.activeElement?.getAttribute('aria-label')).toBe('Verse, scene actions');
      await press('ArrowRight');
      expect(host.activeElement).toBe(bin());
      await keyboardImport();
      await vi.waitFor(() => expect(submit).toHaveBeenCalledTimes(1));
      expect(bin()).toBeTruthy();
      expect(open).not.toHaveBeenCalled();
      await keyboardImport();
      await vi.waitFor(() =>
        expect(host.querySelector('[role="alert"]')?.textContent).toBe(
          'Could not read missing.wav.',
        ),
      );
      expect(host.activeElement).toBe(bin());
      expect(toastError).not.toHaveBeenCalled();
      if (popout) expect(document.body.textContent).not.toContain('Could not read missing.wav.');
      const dismiss = host.querySelector<HTMLElement>('[aria-label="Dismiss import error"]')!;
      act(() => dismiss.focus());
      await press('Enter');
      expect(host.querySelector('[role="alert"]')).toBeNull();
      expect(host.activeElement).toBe(bin());
      expect(open).not.toHaveBeenCalled();
      await keyboardImport();
      await vi.waitFor(() => expect(open).toHaveBeenCalledWith('ScoreObjectEditorTopComponent'));
      expect(host.querySelector('[role="alert"]')).toBeNull();
      expect(submit).toHaveBeenLastCalledWith(
        expect.objectContaining({
          documentId: 'band',
          sceneId: fixture.scene.id,
          expected: { kind: 'stop' },
          source: { kind: 'picker' },
        }),
      );
      const target = useScoreSelectionStore.getState().selectedObjectTarget;
      expect(target).toMatchObject({
        ownerKind: 'clips',
        editorObjectType: 'AudioClip',
        clips: { sceneId: fixture.scene.id, clipId: 'imported-0' },
      });
      expect(
        useProjectStore
          .getState()
          .score.layerGroups.filter((group) => group.groupType === 'track')
          .flatMap((group) => group.layers.flatMap((layer) => layer.items)),
      ).toEqual([]);
      expect(host.querySelector('button[aria-label*="Imported take"]')).toBeTruthy();
    } finally {
      toastError.mockRestore();
      open.mockRestore();
    }
  },
);

it.each(['docked', 'detached'])(
  'imports a protected File Manager drop and one OS file in the %s window',
  async (kind) => {
    const { host } = keyboardHost(kind, 'clips-file-drop');
    const fixture = placementFixture([]);
    const view = host.defaultView!;
    const submit = mockAudioImport(view, fixture);
    submit.mockResolvedValueOnce({
      status: 'rejected',
      message: 'Could not read the dropped file.',
    });
    const open = vi.spyOn(useWorkbenchStore.getState(), 'openPanel').mockImplementation(() => {});
    mount(host);
    const marker = host
      .querySelector('button[aria-label="Verse, Band / Stop, Stop"]')!
      .closest('td')!;
    const emit = (type: string, dataTransfer: DataTransfer) =>
      act(async () =>
        marker.dispatchEvent(
          new view.DragEvent(type, { dataTransfer, bubbles: true, cancelable: true }),
        ),
      );
    const fileManagerPayload = {
      kind: 'file',
      version: 1,
      path: '/recordings/take.wav',
      name: 'take.wav',
    } as const;
    const startProtectedDrag = () => {
      const transfer = new view.DataTransfer();
      writeFileManagerDragPayload(transfer, fileManagerPayload);
      transfer.setData(BLUE_FILE_MANAGER_DRAG_MIME, '');
      return transfer;
    };
    const rejectDrop = async (transfer: DataTransfer) => {
      const callsBeforeDrop = submit.mock.calls.length;
      await emit('drop', transfer);
      expect(host.querySelector('[role="alert"]')?.textContent).toBe(
        'Choose one audio file for this bin.',
      );
      expect(submit).toHaveBeenCalledTimes(callsBeforeDrop);
    };
    try {
      const toastError = vi.spyOn(toast, 'error').mockImplementation(() => '');
      try {
        const invalid = new view.DataTransfer();
        invalid.items.add(new view.File(['wav'], 'one.wav'));
        invalid.items.add(new view.File(['aif'], 'two.aif'));
        await emit('dragover', invalid);
        const table = marker.closest('table')!;
        const notice = Array.from(host.querySelectorAll('[role="status"]')).find(
          (node) => node.textContent === 'Choose one audio file for this bin.',
        )!;
        expect(notice).toBeVisible();
        expect(notice.getBoundingClientRect().top).toBeGreaterThanOrEqual(
          table.parentElement!.getBoundingClientRect().bottom,
        );
        await rejectDrop(invalid);
        expect(toastError).not.toHaveBeenCalled();
      } finally {
        toastError.mockRestore();
      }
      expect(submit).not.toHaveBeenCalled();
      const internal = new view.DataTransfer();
      internal.setData(
        BLUE_FILE_MANAGER_DRAG_MIME,
        serializeFileManagerDragPayload(fileManagerPayload),
      );
      internal.setData('text/plain', '/recordings/take.wav');
      await emit('dragover', internal);
      expect(marker).toHaveAttribute('data-audio-drop', 'true');
      await emit('drop', internal);
      await vi.waitFor(() =>
        expect(host.querySelector('[role="alert"]')?.textContent).toBe(
          'Could not read the dropped file.',
        ),
      );
      expect(marker.querySelector('button[aria-label$="Stop"]')).toBeTruthy();
      expect(open).not.toHaveBeenCalled();

      const malformed = startProtectedDrag();
      malformed.setData(BLUE_FILE_MANAGER_DRAG_MIME, '{');
      await rejectDrop(malformed);

      const mixed = startProtectedDrag();
      mixed.items.add(new view.File(['wav'], 'mixed.wav'));
      await emit('dragover', mixed);
      expect(mixed.dropEffect).toBe('none');
      await rejectDrop(mixed);

      const cancelled = startProtectedDrag();
      window.dispatchEvent(new DragEvent('dragend', { dataTransfer: cancelled }));
      await rejectDrop(cancelled);

      const protectedDrag = startProtectedDrag();
      expect(protectedDrag.types).toContain(BLUE_FILE_MANAGER_DRAG_MIME);
      expect(protectedDrag.getData(BLUE_FILE_MANAGER_DRAG_MIME)).toBe('');
      await emit('dragover', protectedDrag);
      expect(marker).toHaveAttribute('data-audio-drop', 'true');
      await emit('drop', protectedDrag);
      await vi.waitFor(() => expect(open).toHaveBeenCalledTimes(1));
      expect(submit).toHaveBeenLastCalledWith(
        expect.objectContaining({
          expected: { kind: 'stop' },
          source: { kind: 'file-manager', path: '/recordings/take.wav' },
        }),
      );
      expect(marker).not.toHaveAttribute('data-audio-drop');
      const transfersBeforeDuplicate = submit.mock.calls.length;
      await emit('drop', protectedDrag);
      expect(submit).toHaveBeenCalledTimes(transfersBeforeDuplicate);

      const external = new view.DataTransfer();
      const file = new view.File(['wav'], 'replacement.wav');
      external.items.add(file);
      await emit('dragover', external);
      await emit('drop', external);
      await vi.waitFor(() => expect(open).toHaveBeenCalledTimes(2));
      expect(submit).toHaveBeenLastCalledWith(
        expect.objectContaining({
          expected: { kind: 'clip', clipId: 'imported-0' },
          source: { kind: 'external-os', file },
        }),
      );
      expect(
        useProjectStore
          .getState()
          .score.layerGroups.filter((group) => group.groupType === 'track')
          .flatMap((group) => group.layers.flatMap((layer) => layer.items)),
      ).toEqual([]);
    } finally {
      clearActiveFileManagerDragPayload();
      open.mockRestore();
    }
  },
);

async function openKeyboardCopy(
  { host, press, tabTo }: ReturnType<typeof keyboardHost>,
  source: HTMLElement,
) {
  await tabTo(source);
  await press('Shift+F10');
  const menu = host.querySelector<HTMLElement>('[role="menu"]')!;
  expect(menu).toBeTruthy();
  const copy = [...menu.querySelectorAll<HTMLElement>('[role="menuitem"]')].find(
    (item) => item.textContent === 'Copy to Clips…',
  )!;
  expect(copy).toBeTruthy();
  for (const key of ['c', 'o', 'p', 'y', 'Space', 't']) await press(key);
  await vi.waitFor(() => expect(host.activeElement).toBe(copy));
  await press('Enter');
  const picker = host.querySelector<HTMLDialogElement>('dialog[open]')!;
  expect(picker.querySelector('h2')?.textContent).toBe('Copy to Clips');
  if (popout) expect(document.querySelector('dialog')).toBeNull();
  return picker;
}

async function checkDisabledMenuItem(
  { host, press }: ReturnType<typeof keyboardHost>,
  label: string,
  reason: string,
) {
  const items = [...host.querySelectorAll<HTMLElement>('[role="menuitem"]')];
  const item = items.find((el) => el.textContent?.startsWith(label))!;
  expect(item).toHaveAccessibleName(label);
  expect(item).toHaveAttribute('aria-disabled', 'true');
  expect(item).toHaveAccessibleDescription(reason);
  const description = host.getElementById(item.getAttribute('aria-describedby')!);
  expect(description).toBeVisible();
  await press('Home');
  for (let i = 0; i < items.length && host.activeElement !== item; i++) await press('ArrowDown');
  expect(host.activeElement).toBe(item);
  await press('Enter');
  expect(host.activeElement).toBe(item);
  await press('Escape');
}

it('explains Copy to Clips for both null and saved empty Blue Live cells', async () => {
  const keys = keyboardHost('main', 'clips-empty-live');
  const { data, publish } = placementFixture([{ name: 'Lead', beats: 2 }]);
  const live = data.getLiveData();
  const bins = new LiveObjectBins(3, 1);
  const populated = new LiveObject();
  const roll = new PianoRoll();
  roll.setName('Selected Live melody');
  populated.setSoundObject(roll);
  populated.setEnabled(true);
  const empty = new LiveObject();
  bins.setLiveObject(0, 0, populated);
  bins.setLiveObject(2, 0, empty);
  live.setLiveObjectBins(bins);
  const set = new LiveObjectSet();
  set.setLiveObjectIds([populated.getUniqueId(), empty.getUniqueId()]);
  live.getLiveObjectSets().add(set);
  data.setLiveData(BlueData.loadFromString(data.saveToString()).getLiveData());
  const savedLive = data.getLiveData().saveAsXML().toXml();
  publish(0);
  mount(keys.host, <LiveSpaceTab />);

  const cell = (column: number) =>
    keys.host.querySelector<HTMLElement>(`[data-blue-live-cell][data-column="${column}"]`)!;
  const selected = cell(0);
  await keys.tabTo(selected);
  await keys.press('Enter');
  for (const column of [1, 2]) {
    act(() => cell(column).focus());
    await keys.press('Shift+F10');
    await checkDisabledMenuItem(
      keys,
      'Copy to Clips…',
      'This Live cell has no SoundObject to copy.',
    );
    expect(keys.host.querySelector('dialog[open]')).toBeNull();
  }
  expect(selected).toHaveAttribute('aria-current', 'true');
  expect(data.getLiveData().saveAsXML().toXml()).toBe(savedLive);
  expect(useProjectStore.getState().blueLive?.bins.cells[1]?.[0]).toBeNull();
  expect(useProjectStore.getState().blueLive?.bins.cells[2]?.[0]).toMatchObject({
    uniqueId: empty.getUniqueId(),
    hasSoundObject: false,
  });
  expect(commitProjectHistory).not.toHaveBeenCalled();
});

it.each(['main', 'detached'])('explains scene order boundaries in the %s host', async (kind) => {
  const keys = keyboardHost(kind, 'clips-scene-boundaries');
  load([group('synth', 'Synths')]);
  mount(keys.host);
  const launch = keys.host.querySelector<HTMLElement>('[aria-label="Launch scene Verse"]')!;
  const first = keys.host.querySelector<HTMLElement>('[aria-label="Verse, scene actions"]')!;
  await keys.tabTo(launch);
  await keys.press('ArrowRight');
  expect(keys.host.activeElement).toBe(first);
  await keys.press('Shift+F10');
  await checkDisabledMenuItem(keys, 'Move up', 'This is the first scene.');
  await keys.press('ArrowDown');
  const last = keys.host.querySelector<HTMLElement>('[aria-label="Chorus, scene actions"]')!;
  expect(keys.host.activeElement).toBe(last);
  await keys.press('Shift+F10');
  await checkDisabledMenuItem(keys, 'Move down', 'This is the last scene.');
  await keys.press('ArrowDown');
  expect(keys.host.activeElement).toBe(last);
  expect(keys.host.querySelector('[role="menu"]')).toBeNull();
  expect(useProjectStore.getState().clips.scenes.map((scene) => scene.name)).toEqual([
    'Verse',
    'Chorus',
  ]);
  expect(commitProjectHistory).not.toHaveBeenCalled();
});

it.each(['main', 'detached'])(
  'explains Copy to Clips for a compound Score selection in the %s host',
  async (kind) => {
    const keys = keyboardHost(kind, 'clips-compound-selection');
    mountCopySources(keys.host);
    const items = [...keys.host.querySelectorAll<HTMLElement>('[data-track-item-actions]')];
    const ids = items.map((item) => item.dataset.trackItemActions!);
    expect(ids).toHaveLength(2);
    expect(items.map((item) => item.tabIndex)).toEqual([0, -1]);
    act(() => useScoreSelectionStore.getState().setSelection(ids));
    try {
      await keys.tabTo(items[1]!);
      await keys.press('Shift+F10');
      await checkDisabledMenuItem(keys, 'Copy to Clips…', 'Select one Score item to copy.');
      expect([...useScoreSelectionStore.getState().selectedObjectIds]).toEqual(ids);
      expect(keys.host.querySelector('dialog[open]')).toBeNull();
      expect(commitProjectHistory).not.toHaveBeenCalled();
    } finally {
      act(() => useScoreSelectionStore.getState().clearSelection());
    }
  },
);

it.each(['main', 'detached'])(
  'restores Score focus after the picker source disappears in the %s host',
  async (kind) => {
    const keys = keyboardHost(kind, 'clips-removed-score-source');
    const { tracks, publish } = mountCopySources(keys.host);
    const source = keys.host.querySelector<HTMLElement>(
      '[aria-label="Later melody, Track item actions"]',
    )!;
    const canvas = source.closest<HTMLElement>('[data-track-layer-group]')!;
    const picker = await openKeyboardCopy(keys, source);
    act(() => {
      tracks[0]!.splice(1, 1);
      publish(1);
    });
    expect(source.isConnected).toBe(false);
    expect(picker.querySelector('[role="alert"]')).toHaveTextContent(
      'The source or project changed. Cancel and choose the source again.',
    );
    expect(picker.querySelector('button[type="submit"]')).toBeDisabled();
    await keys.press('Escape');
    expect(keys.host.querySelector('dialog[open]')).toBeNull();
    expect(keys.host.activeElement).toBe(canvas);
    expect(canvas).toHaveAccessibleName('Band');
    await keys.press('Tab');
    expect(keys.host.activeElement?.getAttribute('aria-label')).toBe(
      'Score melody, Track item actions',
    );
    expect(commitProjectHistory).not.toHaveBeenCalled();
  },
);

it.each([
  ['main', false],
  ['detached', false],
  ['main', true],
] as const)(
  'handles Score picker focus when its group disappears in the %s host (outside focus: %s)',
  async (kind, focusOutside) => {
    const keys = keyboardHost(kind, 'clips-removed-score-group');
    const { data, tracks, publish } = placementFixture([{ name: 'Lead', beats: 2 }]);
    const first = data.getScore().find((group) => group instanceof TrackLayerGroup)!;
    const second = new TrackLayerGroup();
    second.setName('Strings');
    const secondTrack = second.newLayerAt(0);
    const roll = new PianoRoll();
    roll.setSubjectiveDuration(TimeDuration.beats(2));
    roll.setName('First melody');
    tracks[0]!.push(roll);
    const survivor = roll.deepCopy();
    survivor.setName('Second melody');
    secondTrack.push(survivor);
    data.getScore().push(second);
    publish(0);
    mount(
      keys.host,
      <>
        <ScorePanel />
        <input aria-label="Other panel input" />
      </>,
    );

    const firstAction = keys.host.querySelector<HTMLElement>(
      '[aria-label="First melody, Track item actions"]',
    )!;
    const secondAction = keys.host.querySelector<HTMLElement>(
      '[aria-label="Second melody, Track item actions"]',
    )!;
    const removeGroup = (group: TrackLayerGroup, revision: number) =>
      act(() => {
        data.getClips().removeTrackCells(group.getUniqueId());
        data.getScore().splice(data.getScore().indexOf(group), 1);
        publish(revision);
      });
    act(() => firstAction.focus());
    await openKeyboardCopy(keys, firstAction);
    removeGroup(first, 1);
    expect(firstAction.isConnected).toBe(false);
    expect(keys.host.querySelector('dialog[open]')).toBeNull();
    if (focusOutside) {
      const outside = keys.host.querySelector<HTMLInputElement>(
        '[aria-label="Other panel input"]',
      )!;
      outside.focus();
      await keys.press('x');
      expect(keys.host.activeElement).toBe(outside);
      expect(outside.value).toBe('x');
      expect(commitProjectHistory).not.toHaveBeenCalled();
      return;
    }
    await vi.waitFor(() => expect(keys.host.activeElement).toBe(secondAction));

    await openKeyboardCopy(keys, secondAction);
    removeGroup(second, 2);
    expect(secondAction.isConnected).toBe(false);
    expect(keys.host.querySelector('dialog[open]')).toBeNull();
    const scoreLayers = keys.host.querySelector('[data-layer-headers-list]')!;
    await vi.waitFor(() => expect(keys.host.activeElement).toBe(scoreLayers));
    expect(commitProjectHistory).not.toHaveBeenCalled();
  },
);

it.each(['main', 'detached'])(
  'restores focus within Live Space after the picker source column disappears in the %s host',
  async (kind) => {
    const keys = keyboardHost(kind, 'clips-removed-live-column');
    const { live, publish } = mountCopySources(keys.host);
    const surviving = keys.host.querySelector<HTMLElement>(
      '[data-blue-live-cell][data-column="0"]',
    )!;
    const source = keys.host.querySelector<HTMLElement>('[data-blue-live-cell][data-column="1"]')!;
    await keys.tabTo(surviving);
    await keys.press('Enter');
    const picker = await openKeyboardCopy(keys, source);
    act(() => {
      expect(live.getLiveObjectBins().removeColumn(1)).toBe(true);
      publish(1);
    });
    expect(source.isConnected).toBe(false);
    expect(picker.querySelector('[role="alert"]')).toHaveTextContent(
      'The source or project changed. Cancel and choose the source again.',
    );
    expect(picker.querySelector('button[type="submit"]')).toBeDisabled();
    await keys.press('Escape');
    expect(keys.host.querySelector('dialog[open]')).toBeNull();
    await vi.waitFor(() => expect(keys.host.activeElement).toBe(surviving));
    expect(surviving).toHaveAttribute('aria-current', 'true');
    expect(commitProjectHistory).not.toHaveBeenCalled();
  },
);

it.each(['main', 'detached'])(
  'uses only keys to copy individual Score and Blue Live items in the %s host',
  async (hostKind) => {
    const keys = keyboardHost(hostKind, 'clip-source-keys');
    const { host, press, tabTo } = keys;
    const { data, destination, member, other, melodyId, tracks } = mountCopySources(host);
    const choose = async (target: HTMLElement, label: string) => {
      await tabTo(target);
      await press('Enter');
      const options = () => [...host.querySelectorAll<HTMLElement>('[role="option"]')];
      await vi.waitFor(() =>
        expect(options().some((option) => option.textContent === label)).toBe(true),
      );
      await vi.waitFor(() => expect(host.activeElement?.closest('[role="listbox"]')).toBeTruthy());
      const desired = options().find((option) => option.textContent === label)!;
      await press('Home');
      for (let i = 0; i < options().length && host.activeElement !== desired; i++) {
        await press('ArrowDown');
      }
      expect(host.activeElement).toBe(desired);
      await press('Enter');
      expect(target.textContent).toBe(label);
    };
    const score = host.querySelector<HTMLElement>(
      '[aria-label="Later melody, Track item actions"]',
    )!;
    await openKeyboardCopy(keys, score);
    await press('Escape');
    expect(host.activeElement).toBe(score);
    expect(commitProjectHistory).not.toHaveBeenCalled();
    const scorePicker = await openKeyboardCopy(keys, score);
    const scoreScene = scorePicker.querySelector<HTMLElement>('[aria-label="Scene"]')!;
    await choose(scoreScene, destination.name);
    await tabTo(scorePicker.querySelector<HTMLButtonElement>('button[type="submit"]')!);
    await press('Enter');
    await vi.waitFor(() => expect(host.activeElement).toBe(score));
    expect(commitProjectHistory.mock.calls[0]?.[0].patches[0].clips).toMatchObject({
      type: 'copyScore',
      source: { objectId: melodyId },
    });

    const selected = host.querySelector<HTMLElement>('[data-blue-live-cell][data-column="0"]')!;
    const source = host.querySelector<HTMLElement>('[data-blue-live-cell][data-column="1"]')!;
    const trigger = vi.fn().mockResolvedValue({
      ok: true,
      status: 'submitted',
      targetCount: 1,
      noteCount: 1,
      documentRevision: 1,
      blueLiveSessionId: 1,
    });
    window.blueAPI.triggerBlueLiveObjects = trigger;
    const { useBlueLiveStore } = await import('../stores/blue-live-store');
    act(() => useBlueLiveStore.setState({ running: true, status: 'running' }));
    try {
      await tabTo(selected);
      await press('Enter');
      await openKeyboardCopy(keys, source);
      await press('Escape');
      expect(host.activeElement).toBe(source);
      expect(commitProjectHistory).toHaveBeenCalledTimes(1);
      const livePicker = await openKeyboardCopy(keys, source);
      const [scene, track] = [...livePicker.querySelectorAll<HTMLElement>('[role="combobox"]')];
      await choose(scene!, destination.name);
      await choose(track!, 'Band / Bass');
      await tabTo(livePicker.querySelector<HTMLButtonElement>('button[type="submit"]')!);
      await press('Enter');
      await vi.waitFor(() => expect(host.activeElement).toBe(source));
      expect(commitProjectHistory.mock.calls[1]?.[0].patches[0].clips).toMatchObject({
        type: 'copyLive',
        liveObjectId: other.getUniqueId(),
      });
      expect(
        data
          .getClips()
          .getScene(destination.id)
          ?.cells.map((cell) => cell.trackId),
      ).toEqual(tracks.map((track) => track.getUniqueId()));
      const triggerSelected = [...host.querySelectorAll('button')].find(
        (button) => button.textContent === 'Trigger Selected',
      )!;
      await tabTo(triggerSelected);
      await press('Enter');
      await vi.waitFor(() =>
        expect(trigger).toHaveBeenCalledWith({
          mode: 'selected',
          liveObjectId: member.getUniqueId(),
        }),
      );
    } finally {
      act(() => useBlueLiveStore.getState().reset());
    }
  },
);

it('reopens a saved sparse grid, counts authored placements, and switches projects without editing', async () => {
  const data = new BlueData();
  const columns = Array.from({ length: 4 }, (_, g) => {
    const group = new TrackLayerGroup();
    group.setName(['Synths', 'Rhythm', 'Strings', 'Voices'][g]!);
    data.getScore().push(group);
    return Array.from({ length: 5 }, (_, t) => {
      const track = group.newLayerAt(t);
      track.setName(['Lead', 'Bass', 'Pulse', 'Accent', 'Drone'][t]!);
      return { groupId: group.getUniqueId(), trackId: track.getUniqueId() };
    });
  }).flat();
  const clips = data.getClips();
  for (let row = 0; row < 24; row++) {
    const scene = clips.addScene();
    const item = new PianoRoll();
    item.setName('Phrase ' + (row + 1));
    item.setSubjectiveDuration(TimeDuration.beats(2));
    clips.setCell(scene.id, {
      ...columns[row % columns.length]!,
      kind: 'clip',
      id: 'phrase-' + row,
      mode: 'loop',
      item,
    });
    clips.setCell(scene.id, { ...columns[(row + 1) % columns.length]!, kind: 'stop' });
  }
  const reopened = BlueData.loadFromString(data.saveToString());
  const snapshot = createProjectEditorSnapshot(reopened, null, 24, 'sparse');
  expect(snapshot.clips!.scenes.flatMap((s) => s.cells)).toHaveLength(48);
  useProjectStore.getState().setProjectInfo(snapshot);
  preview.mockImplementation(async (request) => ({
    ok: true,
    ...request,
    preview: previewClipPlacement(reopened, request),
  }));
  mount();
  const grid = page.getByRole('grid', { name: 'Clips' });
  await expect.element(grid).toBeVisible();
  expect(grid.element().querySelectorAll('tbody tr')).toHaveLength(24);
  expect(grid.element().querySelectorAll('[scope="col"]')).toHaveLength(21);
  expect(grid.element().querySelectorAll('tbody td')).toHaveLength(480);
  expect(grid.element().querySelectorAll('[aria-label$=", Keep Playing"]')).toHaveLength(432);
  expect(grid.element().querySelectorAll('[aria-label$=", Stop"]')).toHaveLength(24);
  await page.getByRole('button', { name: 'Scene 24, scene actions', exact: true }).click();
  await page.getByRole('menuitem', { name: 'Place in Score' }).click();
  await page.getByRole('spinbutton', { name: 'Duration in beats' }).fill('8');
  await page.getByRole('button', { name: 'Refresh Preview' }).click();
  const place = page.getByRole('button', { name: 'Place in Score', exact: true });
  await expect.element(place).toBeEnabled();
  const dialog = page.getByRole('dialog');
  expect(dialog.element().textContent).toContain('Synths / Accent · 4 items');
  expect(dialog.element().textContent).toContain('Beats 6 to 8');
  act(() =>
    useProjectStore.getState().setProjectInfo({
      ...createEmptyProjectEditorSnapshot(),
      sessionId: 25,
      documentId: 'empty',
      loaded: true,
    }),
  );
  await expect.element(dialog).not.toBeInTheDocument();
  expect(grid.element().querySelectorAll('tbody tr')).toHaveLength(0);
  await expect
    .element(
      page.getByText('Projects saved with scenes require Blue 3.0 or later for editing.', {
        exact: false,
      }),
    )
    .toBeVisible();
  expect(useProjectStore.getState().isDirty).toBe(false);
  expect(commitProjectHistory).not.toHaveBeenCalled();
});
