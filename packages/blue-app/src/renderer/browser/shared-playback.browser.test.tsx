import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { toast } from 'sonner';
import { expect, it, vi } from 'vite-plus/test';
import { commands, page, userEvent } from 'vite-plus/test/browser';
import type { ClipPlaybackStatus, SharedPlaybackStatus } from '../../shared/clip-playback';
import {
  createEmptyProjectEditorSnapshot,
  type ProjectLoadedPayload,
} from '../../shared/project-editor';
import ClipsPanel from '../components/workbench/panels/ClipsPanel';
import { HostDocumentContext } from '../hooks/use-host-document';
import { useProjectStore } from '../stores/project-store';
import { useOutputStore } from '../stores/output-store';
import { PROJECT_MESSAGES_TAB } from '../../shared/xml-diagnostics';
import '../styles/index.css';

it('uses the same confirmed and pending Track source in docked and detached Clips', async () => {
  const previousApi = window.blueAPI;
  const base = createEmptyProjectEditorSnapshot();
  const project: ProjectLoadedPayload = {
    ...base,
    sessionId: 5,
    documentId: 'shared-project',
    loaded: true,
    clips: {
      ...base.clips,
      launchQuantization: 'None',
      scenes: [
        {
          id: 'fill-scene',
          name: 'Fill',
          color: '#536e91',
          cells: [
            {
              kind: 'clip',
              groupId: 'band',
              trackId: 'bass',
              clipId: 'fill',
              name: 'Bass Fill',
              color: '#536e91',
              durationBeats: 4,
              itemType: 'PianoRoll',
              mode: 'oneShot',
              editorTarget: {
                selectionId: 'fill',
                selectedObjectType: 'PianoRoll',
                editorObjectType: 'PianoRoll',
                ownerKind: 'clips',
                displayContext: 'clips',
                clips: { sceneId: 'fill-scene', groupId: 'band', trackId: 'bass', clipId: 'fill' },
                supportsTimeBehavior: true,
                supportsRepeatPoint: true,
                supportsNoteProcessorChain: true,
              },
            },
          ],
        },
      ],
    },
    score: {
      ...base.score,
      layerGroups: [
        {
          groupType: 'track',
          groupId: 'band',
          name: 'Band',
          defaultHeightIndex: 0,
          isOpenableContainer: false,
          layerCount: 2,
          layers: [
            {
              layerId: 'bass',
              name: 'Bass',
              layerKind: 'track',
              height: 48,
              items: [],
              backgroundColor: 0,
              instrument: null,
            },
            {
              layerId: 'drums',
              name: 'Drums',
              layerKind: 'track',
              height: 48,
              items: [],
              backgroundColor: 0,
              instrument: null,
            },
          ],
        },
      ],
    },
  };
  useProjectStore.getState().setProjectInfo(project);
  const fence = {
    documentId: 'shared-project',
    sessionId: 5,
    documentRevision: 0,
    generation: '9223372036854775819',
    runToken: '17',
    appliedRevision: '22',
  };
  const status: SharedPlaybackStatus = {
    fence,
    sequence: '1',
    available: true,
    saved: true,
    override: null,
    desired: 'alwaysOn',
    effective: 'alwaysOn',
    readiness: 'ready',
    transport: 'playing',
    scoreParticipating: true,
    tracks: [
      { trackId: 'bass', source: 'clip', clipId: 'fill', sceneId: 'fill-scene' },
      { trackId: 'drums', source: 'score' },
    ],
  };
  const request = vi.fn(async () => ({ ok: true as const }));
  const cleanup = vi.fn();
  let publish: ((value: SharedPlaybackStatus) => void) | undefined;
  let publishStandalone: ((value: ClipPlaybackStatus) => void) | undefined;
  let resolveRead: ((value: SharedPlaybackStatus) => void) | undefined;
  window.blueAPI = {
    ...previousApi,
    requestSharedPlayback: request,
    readClipEligibility: async (input) => ({
      ...input,
      mediaAnchor: null,
      status: 'passed',
      reasons: [],
      deferredChecks: [],
    }),
    onClipPlaybackStatus: (listener) => {
      publishStandalone = listener;
      return () => {};
    },
    getSharedPlaybackStatus: () =>
      new Promise((resolve) => {
        resolveRead = resolve;
      }),
    onSharedPlaybackStatus: (listener) => {
      publish = listener;
      return cleanup;
    },
  };
  const host = window.open('about:blank', 'shared-playback-pending', 'popup,width=850,height=700');
  expect(host).toBeTruthy();
  for (const style of document.head.querySelectorAll('style, link[rel="stylesheet"]'))
    host!.document.head.appendChild(style.cloneNode(true));
  const mainNode = document.createElement('div');
  const detachedNode = host!.document.createElement('div');
  document.body.append(mainNode);
  host!.document.body.append(detachedNode);
  const docked = createRoot(mainNode);
  const detached = createRoot(detachedNode);
  const toastError = vi.spyOn(toast, 'error').mockImplementation(() => '');
  try {
    act(() => {
      docked.render(
        <HostDocumentContext.Provider value={document}>
          <ClipsPanel />
        </HostDocumentContext.Provider>,
      );
      detached.render(
        <HostDocumentContext.Provider value={host!.document}>
          <ClipsPanel />
        </HostDocumentContext.Provider>,
      );
    });
    act(() =>
      publishStandalone?.({
        documentId: fence.documentId,
        sessionId: fence.sessionId,
        sequence: 1,
        performanceId: 'previous-standalone-run',
        playingClipIds: ['fill'],
        pendingStops: [
          {
            groupId: 'band',
            trackId: 'bass',
            clipId: 'fill',
            instanceId: '10',
            stopRevision: '1',
            quantizationLabel: 'the next bar',
          },
        ],
      }),
    );
    expect(mainNode.querySelector('[data-stopping="true"]')).not.toBeNull();
    expect(detachedNode.querySelector('[data-stopping="true"]')).not.toBeNull();
    act(() => publish?.(status));
    function headerGeometry(panel: HTMLElement) {
      const table = panel.querySelector<HTMLTableElement>('[role="grid"]')!;
      return [
        table.getBoundingClientRect().width,
        table.tHead!.getBoundingClientRect().height,
        ...Array.from(table.tHead!.rows[0]!.cells, (cell) => cell.getBoundingClientRect().width),
      ];
    }
    const mainHeader = headerGeometry(mainNode);
    const detachedHeader = headerGeometry(detachedNode);
    for (const node of [mainNode, detachedNode]) {
      const view = node.ownerDocument.defaultView!;
      const header = node.querySelector('thead')!;
      const column = header.querySelector('th')!;
      const row = node.querySelector('th[scope="row"]')!;
      expect(Number(view.getComputedStyle(header).zIndex)).toBeGreaterThan(
        Number(view.getComputedStyle(row).zIndex),
      );
      expect(Number(view.getComputedStyle(column).zIndex)).toBeGreaterThan(0);
    }
    expect(mainNode.querySelector('[data-stopping="true"]')).toBeNull();
    expect(detachedNode.querySelector('[data-stopping="true"]')).toBeNull();
    expect(mainNode.querySelector('[data-scene-state="playing"]')?.textContent).toContain('Fill');
    expect(detachedNode.querySelector('[data-scene-state="playing"]')?.textContent).toContain(
      'Fill',
    );
    expect(detachedNode.querySelector('[aria-label="Launch Quantization"]')?.textContent).toBe(
      'None',
    );
    expect(
      detachedNode.querySelector('[aria-label="Fill, Band / Drums, Keep Playing"]'),
    ).toBeTruthy();
    const trackActions = page.getByRole('button', { name: 'Bass actions', exact: true });
    const scoreActions = page.getByRole('button', { name: 'Score actions', exact: true });
    trackActions.element().focus();
    await userEvent.keyboard('{Enter}');
    const returnToScore = page.getByRole('menuitem', { name: 'Return to Score', exact: true });
    await expect.element(returnToScore).toBeVisible();
    await userEvent.keyboard('{Escape}');
    await expect.element(returnToScore).not.toBeInTheDocument();
    await expect.element(trackActions).toHaveFocus();
    await trackActions.click();
    await returnToScore.click();
    expect(request).toHaveBeenCalledWith({ ...fence, type: 'return-track', trackId: 'bass' });

    act(() =>
      publish?.({
        ...status,
        sequence: '2',
        tracks: [
          {
            ...status.tracks[0]!,
            pending: {
              commandId: '18',
              source: 'score',
              beat: 24,
              pass: '1',
              frame: '18446744073709551614',
            },
            issue: {
              commandId: '17',
              reason: 'A long reason for a rejected Track change. '.repeat(4),
            },
          },
          status.tracks[1]!,
        ],
      }),
    );
    await act(async () => {
      resolveRead?.(status);
    });
    expect(mainNode.textContent).toContain('Return queued');
    expect(detachedNode.textContent).toContain('Return queued');
    expect(mainNode.textContent).toContain('Beat 24 · pass 2');
    expect(detachedNode.textContent).toContain('Beat 24 · pass 2');
    expect(headerGeometry(mainNode)).toEqual(mainHeader);
    expect(headerGeometry(detachedNode)).toEqual(detachedHeader);
    for (const node of [mainNode, detachedNode]) {
      const trackHeader = node.querySelector('th[aria-label="Bass"]')!;
      const bounds = trackHeader.getBoundingClientRect();
      const button = trackHeader.querySelector('button[aria-label="Bass actions"]')!;
      const buttonBounds = button.getBoundingClientRect();
      expect(buttonBounds.left).toBeGreaterThanOrEqual(bounds.left);
      expect(buttonBounds.right).toBeLessThanOrEqual(bounds.right);
      expect(buttonBounds.bottom).toBeLessThanOrEqual(bounds.bottom);
    }

    const popoutDocument = host!.document;
    const detachedTrackActions = popoutDocument.querySelector<HTMLButtonElement>(
      'button[aria-label="Bass actions"]',
    )!;
    const detachedScoreActions = popoutDocument.querySelector<HTMLButtonElement>(
      'button[aria-label="Score actions"]',
    )!;
    const detachedMenu = () => popoutDocument.querySelector('[role="menu"]');
    const pressPopoutKey = (key: string) => commands.pressPopoutKey('shared-playback-pending', key);
    for (const trigger of [detachedTrackActions, detachedScoreActions]) {
      trigger.focus();
      await pressPopoutKey('Enter');
      await vi.waitFor(() => expect(detachedMenu()).toBeVisible());
      expect(document.querySelector('[role="menu"]')).toBeNull();
      await pressPopoutKey('Escape');
      await vi.waitFor(() => expect(detachedMenu()).toBeNull());
      expect(popoutDocument.activeElement).toBe(trigger);
    }
    detachedScoreActions.focus();
    await pressPopoutKey('Enter');
    await vi.waitFor(() => expect(detachedMenu()).toBeVisible());
    act(() => {
      mainNode.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
    });
    expect(detachedMenu()).toBeVisible();
    act(() => {
      detachedNode.dispatchEvent(
        new host!.document.defaultView!.PointerEvent('pointerdown', { bubbles: true }),
      );
    });
    await vi.waitFor(() => expect(detachedMenu()).toBeNull());
    detachedTrackActions.focus();
    await pressPopoutKey('Enter');
    const cancel = Array.from(
      popoutDocument.querySelectorAll<HTMLElement>('[role="menuitem"]'),
    ).find((item) => item.textContent === 'Cancel queued change');
    expect(cancel).toBeVisible();
    cancel!.focus();
    await pressPopoutKey('Enter');
    expect(request).toHaveBeenCalledWith({
      ...fence,
      type: 'cancel-track',
      trackId: 'bass',
      commandId: '18',
    });
    act(() => publish?.({ ...status, sequence: '3' }));
    expect(detachedNode.textContent).not.toContain('Return queued');

    await trackActions.click();
    await page.getByRole('menuitem', { name: 'Return to Score Now', exact: true }).click();
    expect(request).toHaveBeenCalledWith({ ...fence, type: 'return-now', trackId: 'bass' });
    act(() =>
      publish?.({
        ...status,
        sequence: '4',
        tracks: [{ trackId: 'bass', source: 'score' }, status.tracks[1]!],
      }),
    );
    expect(mainNode.textContent).toContain('Follow Score');
    expect(detachedNode.textContent).toContain('Follow Score');
    expect(headerGeometry(mainNode)).toEqual(mainHeader);
    expect(headerGeometry(detachedNode)).toEqual(detachedHeader);
    expect(mainNode.querySelector('[data-scene-state="playing"]')).toBeNull();
    await scoreActions.click();
    const returnAll = page.getByRole('menuitem', { name: 'Return All to Score', exact: true });
    await expect.element(returnAll).toHaveAttribute('aria-disabled', 'true');
    await page.getByRole('columnheader', { name: 'Scene', exact: true }).click();
    await expect.element(returnAll).not.toBeInTheDocument();
    await page.getByRole('button', { name: 'Launch scene Fill', exact: true }).click();
    expect(request).toHaveBeenCalledWith({ ...fence, type: 'launch', sceneId: 'fill-scene' });
    act(() =>
      publish?.({
        ...status,
        sequence: '5',
        tracks: [
          {
            trackId: 'bass',
            source: 'score',
            pending: {
              commandId: '19',
              source: 'clip',
              clipId: 'fill',
              sceneId: 'fill-scene',
              beat: 28,
              pass: '0',
            },
          },
          status.tracks[1]!,
        ],
      }),
    );
    expect(mainNode.textContent).toContain('Beat 28 · Bass Fill');
    expect(detachedNode.textContent).toContain('Beat 28 · Bass Fill');
    request.mockRejectedValueOnce(new Error('The prepared scene missed its crossing.'));
    await page.getByRole('button', { name: 'Launch scene Fill', exact: true }).click();
    expect(toastError).toHaveBeenCalledWith(
      'Playback failed',
      expect.objectContaining({ description: 'The prepared scene missed its crossing.' }),
    );
    expect(detachedNode.textContent).toContain('Follow Score');
    act(() =>
      publish?.({
        ...status,
        sequence: '6',
        tracks: [
          {
            trackId: 'bass',
            source: 'stopped',
            issue: {
              commandId: '19',
              reason:
                'The original Bass Fill recording is missing. Relink the asset and launch again.',
            },
          },
          status.tracks[1]!,
        ],
      }),
    );
    expect(mainNode.textContent).toContain('Relink the asset and launch again.');
    expect(detachedNode.textContent).toContain('Relink the asset and launch again.');
    await scoreActions.click();
    await returnAll.click();
    expect(request).toHaveBeenCalledWith({ ...fence, type: 'return-all' });

    act(() => publish?.({ ...status, sequence: '7', scoreParticipating: false }));
    await scoreActions.click();
    await page.getByRole('menuitem', { name: 'Join Score', exact: true }).click();
    expect(request).toHaveBeenCalledWith({ ...fence, type: 'join-score' });
    await page.getByRole('button', { name: 'Stop Bass', exact: true }).click();
    expect(request).toHaveBeenCalledWith({ ...fence, type: 'stop-track', trackId: 'bass' });
    await page.getByRole('button', { name: 'Stop All Clips', exact: true }).click();
    expect(request).toHaveBeenCalledWith({ ...fence, type: 'stop-all-clips' });
    act(() =>
      publish?.({
        ...status,
        sequence: '8',
        tracks: [{ trackId: 'bass', source: 'stopped' }, status.tracks[1]!],
      }),
    );
    expect(mainNode.querySelector('[data-scene-state="playing"]')).toBeNull();
    expect(detachedNode.querySelector('[data-scene-state="playing"]')).toBeNull();

    act(() =>
      publish?.({
        ...status,
        sequence: '9',
        transport: 'stopped',
        scoreParticipating: false,
        tracks: [{ trackId: 'bass', source: 'score' }, status.tracks[1]!],
      }),
    );
    toastError.mockClear();
    await page.getByRole('button', { name: 'Stop Bass', exact: true }).click();
    expect(request).toHaveBeenLastCalledWith({ ...fence, type: 'stop-track', trackId: 'bass' });
    const detachedStop = host!.document.querySelector<HTMLButtonElement>(
      'button[aria-label="Stop Bass"]',
    );
    expect(detachedStop).toBeTruthy();
    detachedStop!.focus();
    const requestsBeforeDetachedStop = request.mock.calls.length;
    await act(() => commands.pressPopoutKey('shared-playback-pending', 'Enter'));
    expect(request).toHaveBeenCalledTimes(requestsBeforeDetachedStop + 1);
    expect(request).toHaveBeenLastCalledWith({ ...fence, type: 'stop-track', trackId: 'bass' });
    expect(toastError).not.toHaveBeenCalled();
    expect(mainNode.textContent).toContain('Follow Score');
    expect(detachedNode.textContent).toContain('Follow Score');

    act(() =>
      publish?.({
        ...status,
        sequence: '10',
        tracks: [{ trackId: 'bass', source: 'stopped' }, status.tracks[1]!],
      }),
    );
    let rejectDetachedLaunch: (reason: Error) => void = () => {};
    request.mockImplementationOnce(
      () => new Promise((_resolve, reject) => (rejectDetachedLaunch = reject)),
    );
    const detachedLaunch = host!.document.querySelector<HTMLButtonElement>(
      'button[aria-label="Launch scene Fill"]',
    );
    expect(detachedLaunch).toBeTruthy();
    detachedLaunch!.focus();
    await commands.pressPopoutKey('shared-playback-pending', 'Enter');
    expect(request).toHaveBeenLastCalledWith({ ...fence, type: 'launch', sceneId: 'fill-scene' });
    toastError.mockClear();
    await act(async () => {
      useProjectStore
        .getState()
        .setProjectInfo({ ...project, documentId: 'replacement', sessionId: 6 });
      publish?.({
        ...status,
        sequence: '11',
        fence: { ...fence, documentId: 'replacement', sessionId: 6 },
        tracks: [{ trackId: 'bass', source: 'score' }, status.tracks[1]!],
      });
      rejectDetachedLaunch(new Error('The detached launch belongs to the previous project.'));
    });
    expect(mainNode.textContent).not.toContain('Playing Clip');
    expect(detachedNode.textContent).not.toContain('Playing Clip');
    expect(toastError).not.toHaveBeenCalled();
    act(() =>
      publish?.({
        ...status,
        sequence: '12',
        fence: { ...fence, documentId: 'replacement', sessionId: 6 },
        transport: 'stopped',
        readiness: 'failed',
        tracks: [],
        reason: 'The shared audio device became unavailable.',
      }),
    );
    expect(toastError).not.toHaveBeenCalled();
    expect(useOutputStore.getState().tabs[PROJECT_MESSAGES_TAB]).toBeUndefined();
    await page.getByRole('button', { name: 'Fill, scene actions' }).click();
    await page.getByRole('menuitem', { name: 'Check Playback' }).click();
    await expect
      .poll(() => JSON.stringify(useOutputStore.getState().tabs[PROJECT_MESSAGES_TAB]))
      .toContain('The shared audio device became unavailable.');
  } finally {
    act(() => {
      docked.unmount();
      detached.unmount();
    });
    host!.close();
    mainNode.remove();
    toastError.mockRestore();
    window.blueAPI = previousApi;
    useProjectStore.getState().clearProject();
  }
  expect(cleanup).toHaveBeenCalledOnce();
});
