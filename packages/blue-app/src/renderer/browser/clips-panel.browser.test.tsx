import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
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
  createProjectEditorSnapshot,
  type ClipPlacementPreviewRequest,
  type TrackLayerGroupSnapshot,
} from '../../shared/project-editor';
import ClipsPanel from '../components/workbench/panels/ClipsPanel';
import LiveSpaceTab from '../components/workbench/panels/blue-live/LiveSpaceTab';
import TrackLayerGroupCanvas from '../components/workbench/panels/score/layer-groups/TrackLayerGroupCanvas';
import { applyClipsPatch } from '../../shared/project-editor/patch-clips';
import { useScoreSelectionStore } from '../stores/score-selection-store';
import { HostDocumentContext } from '../hooks/use-host-document';
import {
  acceptProjectDocumentRevision,
  getProjectDocumentRevision,
  useProjectStore,
} from '../stores/project-store';
import { usePlaybackStore } from '../stores/playback-store';
import '../styles/index.css';

let root: Root | undefined;
let popout: Window | null = null;
const commitProjectHistory = vi.fn();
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
  commitProjectHistory.mockReset();
  preview.mockReset();
  usePlaybackStore.getState().reset();
  commitProjectHistory.mockResolvedValue({ status: 'committed' });
  vi.stubGlobal('blueAPI', { commitProjectHistory, previewClipPlacement: preview });
});
afterEach(() => {
  act(() => root?.unmount());
  root = undefined;
  popout?.close();
  popout = null;
  document.body.replaceChildren();
  vi.unstubAllGlobals();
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

it('navigates same-named Tracks by keyboard, defaults destructive actions to Cancel, and abandons a replaced project', async () => {
  load([group('synth', 'Synths'), group('bass', 'Basses')]);
  mount();
  const grid = page.getByRole('grid', { name: 'Clips' });
  await expect.element(grid).toBeVisible();
  expect(grid.element().getBoundingClientRect().width).toBeLessThanOrEqual(1280);
  const row = page.getByRole('button', { name: 'Verse, scene actions' });
  (row.element() as HTMLElement).focus();
  await userEvent.keyboard('{ArrowRight}');
  expect(document.activeElement?.getAttribute('aria-label')).toBe(
    'Verse, Synths / Lead, Keep Playing',
  );
  await userEvent.keyboard('{ArrowRight}');
  const stop = page.getByRole('button', { name: 'Verse, Basses / Lead, Stop' });
  expect(document.activeElement).toBe(stop.element());
  await userEvent.keyboard('{Enter}');
  await page.getByRole('menuitem', { name: 'Clear slot' }).click();
  await expect.element(page.getByRole('dialog', { name: 'Clear slot?' })).toBeVisible();
  expect(document.activeElement?.textContent).toBe('Cancel');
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
    const dialog = host.querySelector<HTMLDialogElement>('dialog[open]')!;
    expect(dialog.contains(host.activeElement)).toBe(true);
    replaceProject(23);
    expect(host.querySelector('dialog')).toBeNull();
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
      if (popout) await commands.pressPopoutKey(windowName, key);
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

it('duplicates only to the source Track and confirms a named replacement before writing history', async () => {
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
    await page.getByRole('button', { name: 'Verse, Synths / Lead, Clip Solo, One-shot' }).click();
    await page.getByRole('menuitem', { name: 'Duplicate clip' }).click();
    const scene = page.getByRole('combobox', { name: 'Scene' });
    await expect.element(scene).toBeVisible();
    expect(scene.element().textContent).not.toContain('Verse');
    await expect.element(page.getByRole('combobox', { name: 'Track' })).toBeDisabled();
    await scene.click();
    await page.getByRole('option', { name: 'Chorus', exact: true }).click();
    await page.getByRole('button', { name: 'Duplicate', exact: true }).click();
    const replacement = page.getByRole('dialog', { name: 'Replace clip slot?' });
    await expect.element(replacement).toBeVisible();
    expect(replacement.element().textContent).toContain('Replace Stop in Chorus on Synths / Lead?');
    expect(document.activeElement?.textContent).toBe('Cancel');
  }
  await chooseDestination();
  await page.getByRole('button', { name: 'Cancel', exact: true }).click();
  expect(commitProjectHistory).not.toHaveBeenCalled();
  await chooseDestination();
  const original = useProjectStore.getState().clips;
  act(() =>
    useProjectStore.setState({
      clips: {
        scenes: original.scenes.map((scene) =>
          scene.id === 'chorus' ? { ...scene, cells: [] } : scene,
        ),
      },
    }),
  );
  await expect.element(page.getByRole('alert')).toBeVisible();
  expect(page.getByRole('alert').element().textContent).toContain('The destination changed.');
  expect(commitProjectHistory).not.toHaveBeenCalled();
  await page.getByRole('button', { name: 'Cancel', exact: true }).click();
  act(() => useProjectStore.setState({ clips: original }));
  await chooseDestination();
  await page.getByRole('button', { name: 'Replace', exact: true }).click();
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
    lead.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
  });
  await vi.waitFor(() => expect(host.querySelector('[role="menu"]')).toBeTruthy());
  const place = Array.from(host.querySelectorAll<HTMLElement>('[role="menuitem"]')).find(
    (item) => item.textContent === 'Place in Score',
  )!;
  act(() => place.click());
  await vi.waitFor(() =>
    expect(host.querySelector('dialog[open]')?.textContent).toContain('Beats [8, 10)'),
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

it.each(['scene', 'clip'])('explains a blank %s rename at the Name field', async (kind) => {
  placementFixture([{ name: 'Lead', beats: 2 }]);
  mount();
  const source =
    kind === 'scene' ? 'Verse, scene actions' : 'Verse, Band / Lead, Clip Lead, One-shot';
  await act(() => page.getByRole('button', { name: source, exact: true }).click());
  await act(() => page.getByRole('menuitem', { name: 'Edit ' + kind }).click());
  const dialog = page.getByRole('dialog', { name: 'Edit ' + kind });
  const name = dialog.getByRole('textbox', { name: 'Name', exact: true });
  const apply = dialog.getByRole('button', { name: 'Apply', exact: true });
  const reason = dialog.getByText('Name cannot be blank.', { exact: true });
  for (const invalid of ['', '   ']) {
    await act(() => name.fill(invalid));
    await expect.element(apply).toBeDisabled();
    await expect.element(reason).toBeVisible();
    await expect.element(name).toHaveAttribute('aria-invalid', 'true');
    await expect.element(name).toHaveAccessibleDescription('Name cannot be blank.');
  }
  await act(() => name.fill('Renamed'));
  await expect.element(apply).toBeEnabled();
  await expect.element(reason).not.toBeInTheDocument();
  expect(commitProjectHistory).not.toHaveBeenCalled();
});

it('lets an imported unnamed clip change color and mode without renaming', async () => {
  placementFixture([{ name: 'Lead', beats: 2, clipName: '' }]);
  mount();
  await act(() =>
    page.getByRole('button', { name: 'Verse, Band / Lead, Clip PianoRoll, One-shot' }).click(),
  );
  await act(() => page.getByRole('menuitem', { name: 'Edit clip' }).click());
  const dialog = page.getByRole('dialog', { name: 'Edit clip' });
  const name = dialog.getByRole('textbox', { name: 'Name', exact: true });
  const apply = dialog.getByRole('button', { name: 'Apply', exact: true });
  await expect.element(name).toHaveValue('');
  await expect.element(name).not.toHaveAttribute('aria-invalid', 'true');
  await expect.element(apply).toBeDisabled();
  const color = dialog.getByLabelText('Color', { exact: true });
  const initialColor = (color.element() as HTMLInputElement).value;
  await act(() => color.fill('#2468ac'));
  await expect.element(apply).toBeEnabled();
  await act(() => color.fill(initialColor));
  await expect.element(apply).toBeDisabled();
  const mode = dialog.getByRole('combobox', { name: 'Mode', exact: true });
  await act(() => mode.selectOptions('loop'));
  await expect.element(apply).toBeEnabled();
  await act(() => color.fill('#2468ac'));
  await expect.element(apply).toBeEnabled();
  await act(() => apply.click());
  const patch = commitProjectHistory.mock.calls[0]?.[0].patches[0].clips;
  expect(patch).toMatchObject({ type: 'updateClip', mode: 'loop', color: '#2468ac' });
  expect(patch).not.toHaveProperty('name');
});

async function openScenePreview() {
  await page.getByRole('button', { name: 'Verse, scene actions' }).click();
  await page.getByRole('menuitem', { name: 'Place in Score' }).click();
  const dialog = page.getByRole('dialog', { name: 'Place Scene in Score' });
  await expect.element(dialog).toBeVisible();
  return dialog;
}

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
  expect(dialog.element().textContent).toContain('Beats [16, 32)');
  expect(dialog.element().textContent).toContain('Band / Drums · 4 items');
  expect(dialog.element().textContent).toContain('[28, 32)');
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
  await expect.element(page.getByRole('alert')).toBeVisible();
  expect(page.getByRole('alert').element().textContent).toBe('Reply lost');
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
  expect(dialog.element().textContent).toContain('[3, 4) · Partial');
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

async function choosePlacementWithKeyboard() {
  await userEvent.keyboard('{Enter}');
  const action = page.getByRole('menuitem', { name: 'Place in Score' });
  await expect.element(action).toBeVisible();
  await userEvent.keyboard('p');
  await expect.element(action).toHaveFocus();
  await userEvent.keyboard('{Enter}');
}

it.each(['clip', 'scene'] as const)(
  'reports when the selected %s disappears while its preview is open',
  async (kind) => {
    const { data, scene, tracks, publish } = placementFixture([{ name: 'Lead', beats: 2 }]);
    mount();
    const source = page.getByRole('button', {
      name: kind === 'clip' ? /Verse, Band \/ Lead/ : 'Verse, scene actions',
    });
    act(() => (source.element() as HTMLButtonElement).focus());
    await choosePlacementWithKeyboard();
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
  await page.getByRole('button', { name: 'Copy', exact: true }).click();
  await expect.element(page.getByRole('dialog')).not.toBeInTheDocument();
  await copyMenu(
    document.querySelector<HTMLElement>('[data-blue-live-cell][data-column="0"][data-row="0"]')!,
  );
  await expect.element(track).toBeEnabled();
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
    for (let i = 0; i < 40 && host.activeElement !== target; i++) await press('Tab');
    expect(host.activeElement).toBe(target);
  };
  return { host, press, tabTo };
}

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

it.each(['main', 'detached'])('explains scene order boundaries in the %s host', async (kind) => {
  const keys = keyboardHost(kind, 'clips-scene-boundaries');
  load([group('synth', 'Synths')]);
  mount(keys.host);
  const first = keys.host.querySelector<HTMLElement>('[aria-label="Verse, scene actions"]')!;
  await keys.tabTo(first);
  await keys.press('Shift+F10');
  await checkDisabledMenuItem(keys, 'Move up', 'This is the first scene.');
  await keys.press('ArrowDown');
  const last = keys.host.querySelector<HTMLElement>('[aria-label="Chorus, scene actions"]')!;
  expect(keys.host.activeElement).toBe(last);
  await keys.press('Shift+F10');
  await checkDisabledMenuItem(keys, 'Move down', 'This is the last scene.');
  expect(keys.host.activeElement).toBe(last);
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
  expect(grid.element().querySelectorAll('td button')).toHaveLength(480);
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
  expect(dialog.element().textContent).toContain('[6, 8)');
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
      page.getByText('Projects saved with scenes require Blue 3.1 or later for editing.', {
        exact: false,
      }),
    )
    .toBeVisible();
  expect(useProjectStore.getState().isDirty).toBe(false);
  expect(commitProjectHistory).not.toHaveBeenCalled();
});
