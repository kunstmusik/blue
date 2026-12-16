import '../styles/index.css';
import { EditorView } from '@codemirror/view';
import React, { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { userEvent } from 'vite-plus/test/browser';
import { PanelToasts } from '../components/workbench/PanelToasts';
import SelectedCodeEditor from '../components/workbench/panels/editors/SelectedCodeEditor';
import { SHARED_EVALUATION_GUIDANCE, type SharedPlaybackStatus } from '../../shared/clip-playback';
import MainToolbar from '../components/menu-bar/MainToolbar';
import LiveSpaceTab from '../components/workbench/panels/blue-live/LiveSpaceTab';
import { BlueData, Machine, PianoNote, PianoRoll, PolyObject, SoundLayer } from '@blue/data';
import type {
  PianoRollAuditionRequest,
  ProjectAudioMachineApplyRequest,
  ProjectAudioRequestResult,
  ProjectInputOutcome,
} from '../../shared/project-performance';
import {
  createProjectEditorSnapshot,
  createScoreObjectEditorDocument,
  type ScoreObjectEditorTargetSnapshot,
} from '../../shared/project-editor';
import { HostDocumentContext } from '../hooks/use-host-document';
import { useIPCListeners } from '../hooks/use-ipc-listeners';
import MachineEditor from '../components/workbench/panels/score-object/editors/MachineEditor';
import PianoRollEditor from '../components/workbench/panels/score-object/editors/PianoRollEditor';
import { acceptProjectDocumentRevision, useProjectStore } from '../stores/project-store';
import { useBlueLiveStore } from '../stores/blue-live-store';
import { usePlaybackStore } from '../stores/playback-store';
import { MidiNoteRouter } from '../services/midi-note-router';

// The production App subscribes once. A detached workbench panel reads
// from the same stores as the main window.
function ProjectAudioSubscription() {
  useIPCListeners();
  return null;
}

const subscribe = () => () => {};
const unrelatedIpc = {
  onProjectLoaded: subscribe,
  onProjectClosed: subscribe,
  onPlaybackStatus: subscribe,
  onPlaybackClock: subscribe,
  onPlaybackError: subscribe,
  onNativeMenuCommand: subscribe,
  onSaveComplete: subscribe,
  onSaveError: subscribe,
  onEngineOutput: subscribe,
  onEngineOutputSelect: subscribe,
  onEngineOutputReset: subscribe,
  onRenderOperationStatus: subscribe,
  onGeneratedCsd: subscribe,
  onGeneratedCsdError: subscribe,
};

const target: ScoreObjectEditorTargetSnapshot = {
  selectionId: 'pitch-preview',
  selectedObjectType: 'PianoRoll',
  editorObjectType: 'PianoRoll',
  ownerKind: 'timeline',
  displayContext: 'timeline',
  location: { rootGroupIndex: 0, containerPath: [], layerIndex: 0, objectIndex: 0 },
  supportsTimeBehavior: true,
  supportsRepeatPoint: true,
  supportsNoteProcessorChain: true,
};

describe('Piano Roll audition in a workbench window', () => {
  let root: Root | undefined;
  let host: HTMLDivElement;
  let frame: HTMLIFrameElement | undefined;
  let hostDoc: Document;
  let hostWin: Window & typeof globalThis;
  const audition = vi.fn(
    async (_request: PianoRollAuditionRequest): Promise<ProjectInputOutcome> => ({ ok: true }),
  );
  const onPatch = vi.fn();
  const requests = () => audition.mock.calls.map(([request]) => request);
  const actions = () => requests().map(({ type }) => type);

  beforeEach(() => {
    audition.mockClear();
    onPatch.mockClear();
    useBlueLiveStore.getState().reset();
    useBlueLiveStore.setState({ sessionId: 5, running: true, status: 'running', inputEpoch: '1' });
    vi.stubGlobal('blueAPI', { auditionPianoRoll: audition });
  });

  afterEach(() => {
    act(() => root?.unmount());
    root = undefined;
    frame?.remove();
    frame = undefined;
    host?.remove();
    useProjectStore.getState().clearProject();
    useBlueLiveStore.getState().reset();
    usePlaybackStore.getState().reset();
    vi.unstubAllGlobals();
  });

  function render(
    detached = false,
    initialAudio?: SharedPlaybackStatus,
    extraNotes: readonly { start: number; duration: number; scaleDegree: number }[] = [],
  ) {
    if (detached) {
      frame = document.createElement('iframe');
      frame.style.width = '800px';
      frame.style.height = '600px';
      document.body.appendChild(frame);
    }
    hostDoc = frame?.contentDocument ?? document;
    hostWin = (frame?.contentWindow ?? window) as Window & typeof globalThis;
    host = hostDoc.createElement('div');
    host.style.cssText = 'height:500px;width:760px';
    hostDoc.body.appendChild(host);
    root = createRoot(host);

    const data = new BlueData();
    const roll = new PianoRoll();
    roll.setPchGenerationMethod(2);
    roll.setSnapEnabled(false);
    const note = new PianoNote();
    note.start = 1;
    note.duration = 1;
    note.octave = 8;
    note.scaleDegree = 0;
    note.initFields(roll.getFieldDefinitions());
    roll.addNote(note);
    for (const properties of extraNotes) {
      const extra = new PianoNote(note);
      Object.assign(extra, properties);
      roll.addNote(extra);
    }
    const layer = new SoundLayer();
    layer.push(roll);
    const group = new PolyObject();
    group.push(layer);
    data.getScore().length = 0;
    data.getScore().push(group);

    useProjectStore.getState().setProjectInfo({
      ...createProjectEditorSnapshot(data, null, 12, 'piano-roll-preview'),
      loaded: true,
    });
    if (initialAudio?.fence) {
      acceptProjectDocumentRevision(12, initialAudio.fence.documentRevision);
      vi.stubGlobal('blueAPI', {
        ...unrelatedIpc,
        auditionPianoRoll: audition,
        getSharedPlaybackStatus: async () => initialAudio,
      });
    }
    const doc = createScoreObjectEditorDocument(data, { target });
    if (!doc) throw new Error('Expected a Piano Roll editor');
    act(() =>
      root!.render(
        <HostDocumentContext.Provider value={hostDoc}>
          {initialAudio && (
            <>
              <ProjectAudioSubscription />
              <MainToolbar />
            </>
          )}
          <PianoRollEditor document={doc} onPatch={onPatch} />
        </HostDocumentContext.Provider>,
      ),
    );

    const header = host.querySelector<HTMLButtonElement>('[aria-label="Audition pitch C 8"]')!;
    const noteCanvas = host.querySelector<HTMLElement>('[title^="Note:"]')!.parentElement!;
    const rect = new hostWin.DOMRect(0, 0, 800, 1920);
    vi.spyOn(noteCanvas, 'getBoundingClientRect').mockReturnValue(rect);
    return { header, noteCanvas };
  }

  function pointer(target: EventTarget, type: string, overrides: PointerEventInit = {}) {
    act(() => {
      target.dispatchEvent(
        new hostWin.PointerEvent(type, {
          bubbles: true,
          cancelable: true,
          isPrimary: true,
          button: 0,
          pointerId: 19,
          clientX: 80,
          clientY: 469,
          ...overrides,
        }),
      );
    });
  }

  function pressKey(target: EventTarget, type: string, key: string, flags: KeyboardEventInit = {}) {
    act(() => {
      target.dispatchEvent(
        new hostWin.KeyboardEvent(type, { bubbles: true, cancelable: true, key, ...flags }),
      );
    });
  }

  it('keeps the lowest MIDI pitch visible at the bottom of the scroll range', async () => {
    const { noteCanvas } = render();
    const viewport = noteCanvas.parentElement!;
    const lowestPitch = host.querySelector<HTMLButtonElement>('[aria-label="Audition pitch C 0"]')!;
    const pitchViewport = lowestPitch.closest('[aria-label="Piano Roll pitch keys"]')!
      .parentElement!.parentElement!;
    expect(viewport.clientHeight).toBeGreaterThan(0);
    expect(viewport.clientHeight).toBeLessThan(noteCanvas.offsetHeight);

    await act(async () => {
      await new Promise((resolve) => hostWin.requestAnimationFrame(resolve));
    });
    // Scroll again after rendering the rows near the bottom, where octave
    // backgrounds used to increase scrollHeight beyond the MIDI range.
    for (let step = 0; step < 2; step++) {
      await act(async () => {
        viewport.scrollTop = viewport.scrollHeight;
        viewport.dispatchEvent(new hostWin.Event('scroll'));
        await new Promise((resolve) => hostWin.requestAnimationFrame(resolve));
      });
    }
    expect(viewport.scrollTop).toBe(noteCanvas.offsetHeight - viewport.clientHeight);
    const pitchBounds = lowestPitch.getBoundingClientRect();
    const viewportBounds = pitchViewport.getBoundingClientRect();
    expect(pitchBounds.top).toBeGreaterThanOrEqual(viewportBounds.top);
    expect(pitchBounds.bottom).toBeLessThanOrEqual(viewportBounds.bottom);
  });

  it('plays header keys by pointer and keyboard with no history entries', () => {
    const { header } = render();
    pointer(header, 'pointerdown');
    pointer(hostWin, 'pointerup');
    expect(actions()).toEqual(['begin', 'end']);
    expect(requests()[0]).toMatchObject({ sessionId: 5, octave: 8, scaleDegree: 0 });
    expect(requests()[1]?.gestureId).toBe(requests()[0]?.gestureId);
    expect(hostDoc.activeElement).toBe(header);

    pressKey(header, 'keydown', 'Enter', { isComposing: true });
    pressKey(header, 'keydown', ' ');
    pressKey(header, 'keydown', ' ', { repeat: true });
    pressKey(header, 'keyup', ' ');
    pressKey(header, 'keydown', 'Enter');
    pressKey(hostWin, 'keydown', 'Escape');
    pressKey(header, 'keyup', 'Enter');
    pressKey(header, 'keydown', 'ArrowUp');
    expect(hostDoc.activeElement?.getAttribute('aria-label')).toBe('Audition pitch C#/Db 8');
    expect(actions()).toEqual(['begin', 'end', 'begin', 'end', 'begin', 'end']);
    expect(new Set(requests().map(({ gestureId }) => gestureId)).size).toBe(3);
    expect(onPatch).not.toHaveBeenCalled();
  });

  it('hydrates a detached editor from the Project Audio snapshot and submits its exact fence', async () => {
    useBlueLiveStore.getState().reset();
    useBlueLiveStore.setState({ sequence: undefined });
    const initialAudio: SharedPlaybackStatus = {
      sequence: '41',
      available: true,
      fence: {
        documentId: 'piano-roll-preview',
        sessionId: 12,
        documentRevision: 27,
        generation: '6',
        runToken: '14',
        appliedRevision: '9',
      },
      desired: 'alwaysOn',
      effective: 'alwaysOn',
      readiness: 'ready',
      transport: 'playing',
      scoreParticipating: true,
      tracks: [],
      inputReady: true,
      inputEpoch: '8',
    };
    const { header } = render(true, initialAudio);
    await act(async () => {
      await Promise.resolve();
    });
    expect(useBlueLiveStore.getState()).toMatchObject({
      running: true,
      sessionId: 6,
      inputEpoch: '8',
    });
    expect(
      host.querySelector('button[aria-label="Project Audio"]')?.getAttribute('aria-pressed'),
    ).toBe('true');
    pointer(header, 'pointerdown');
    pointer(hostWin, 'pointerup');
    expect(actions()).toEqual(['begin', 'end']);
    expect(requests()[0]).toEqual({
      type: 'begin',
      gestureId: expect.any(String),
      sessionId: 6,
      inputEpoch: '8',
      documentRevision: 27,
      sequence: 1,
      target,
      octave: 8,
      scaleDegree: 0,
      noteIndex: undefined,
      libraryEditorSessionId: undefined,
    });
  });

  it('releases only the audition on Escape, lost capture and owning-window blur', () => {
    const { noteCanvas } = render(true);
    const other = vi.fn();
    act(() => {
      window.addEventListener('keydown', other);
    });
    try {
      pointer(noteCanvas, 'pointerdown');
      pressKey(window, 'keydown', 'Escape');
      expect(actions()).toEqual(['begin']);
      expect(other).toHaveBeenCalledOnce();
      pressKey(hostWin, 'keydown', 'Escape');
      pointer(hostWin, 'pointerup');
      pointer(noteCanvas, 'pointerdown');
      pointer(noteCanvas, 'lostpointercapture', { pointerId: 20 });
      expect(actions()).toEqual(['begin', 'end', 'begin']);
      pointer(noteCanvas, 'lostpointercapture');
      pointer(noteCanvas, 'pointerdown');
      act(() => {
        hostWin.dispatchEvent(new hostWin.FocusEvent('blur'));
      });
      expect(actions()).toEqual(['begin', 'end', 'begin', 'end', 'begin', 'end']);
      expect(requests().every(({ noteIndex }) => noteIndex === 0)).toBe(true);
      expect(onPatch).not.toHaveBeenCalled();
    } finally {
      window.removeEventListener('keydown', other);
    }
  });

  it('follows actual pitch motion and releases on project audio teardown or editor unmount', () => {
    const { noteCanvas } = render();
    pointer(noteCanvas, 'pointerdown');
    for (let x = 81; x <= 90; x++) pointer(hostWin, 'pointermove', { clientX: x });
    pointer(hostWin, 'pointermove', { clientY: 454 });
    expect(actions()).toEqual(['begin', 'replace']);
    expect(requests()[1]).toMatchObject({ octave: 8, scaleDegree: 1, noteIndex: 0 });
    act(() => {
      useBlueLiveStore.setState({ running: false, inputEpoch: '2' });
    });
    act(() => {
      useBlueLiveStore.setState({ running: true, sessionId: 6 });
    });
    pointer(hostWin, 'pointermove', { clientY: 439 });
    pointer(hostWin, 'pointerup');
    expect(actions()).toEqual(['begin', 'replace', 'end']);
    expect(onPatch).toHaveBeenCalledExactlyOnceWith(expect.any(Object), {
      label: 'Edit notes',
      phase: 'single',
    });
    pointer(noteCanvas, 'pointerdown');
    act(() => root?.unmount());
    root = undefined;
    pointer(hostWin, 'pointerup');
    expect(actions()).toEqual(['begin', 'replace', 'end', 'begin', 'end']);
  });

  it('sends one selected chord per actual pitch and releases it outside the canvas', () => {
    const { noteCanvas } = render(false, undefined, [
      { start: 1, duration: 1, scaleDegree: 1 },
      { start: 2, duration: 1, scaleDegree: 2 },
    ]);
    for (const [clientX, clientY] of [
      [80, 469],
      [80, 454],
      [145, 439],
    ] as const) {
      pointer(noteCanvas, 'pointerdown', { clientX, clientY, shiftKey: true });
      pointer(hostWin, 'pointerup', { clientX, clientY, shiftKey: true });
    }
    expect(noteCanvas.querySelectorAll('[title^="Note:"].bg-white')).toHaveLength(3);
    expect(actions()).toEqual([]);
    pointer(noteCanvas, 'pointerdown');
    for (let clientX = 81; clientX <= 90; clientX++) pointer(hostWin, 'pointermove', { clientX });
    pointer(hostWin, 'pointermove', { clientY: 454 });
    pointer(hostWin, 'pointerup', { clientX: 1100, clientY: 600 });
    expect(actions()).toEqual(['begin', 'replace', 'end']);
    expect(requests()[0]).toMatchObject({ noteIndex: 0, companionIndices: [1], scaleDegree: 0 });
    expect(requests()[1]).toMatchObject({ noteIndex: 0, companionIndices: [1], scaleDegree: 1 });
    expect(requests()[2]?.gestureId).toBe(requests()[0]?.gestureId);
    expect(onPatch).toHaveBeenCalledExactlyOnceWith(expect.any(Object), {
      label: 'Edit notes',
      phase: 'single',
    });
  });

  it('keeps a held MIDI note independent from preview cancellation at the same pitch', async () => {
    const { header } = render();
    const midiOutput = vi.fn(async (_request: unknown) => ({ ok: true }));
    const midi = new MidiNoteRouter({ trigger: midiOutput, isLiveActive: () => true });
    const hardware = {
      type: 'noteOn',
      sourceKind: 'hardware',
      deviceId: 'keyboard',
      sourceId: 'midi:keyboard',
      channel: 0,
      midiNote: 96,
      velocity: 100,
      timestamp: 0,
    } as const;
    await midi.routeNote(hardware);
    pointer(header, 'pointerdown');
    pointer(hostWin, 'pointercancel');
    expect(actions()).toEqual(['begin', 'end']);
    expect(requests()[0]).toMatchObject({ octave: 8, scaleDegree: 0 });
    expect(midi.heldCount).toBe(1);
    expect(midiOutput).toHaveBeenCalledOnce();
    await midi.routeNote({ ...hardware, type: 'noteOff', velocity: 0 });
    expect(midi.heldCount).toBe(0);
    expect(midiOutput.mock.calls[1]?.[0]).toMatchObject({ type: 'noteOff', midiNote: 96 });
  });

  it('reports one ready-session target failure, then keeps the remaining draw usable', async () => {
    const { noteCanvas } = render();
    audition.mockResolvedValueOnce({ ok: false, message: 'The Piano Roll target is disabled.' });
    await act(async () => {
      pointer(noteCanvas, 'pointerdown', { clientX: 8, shiftKey: true });
    });
    expect(host.querySelectorAll('[role="status"]')).toHaveLength(1);
    expect(host.querySelector('[role="status"]')?.textContent).toBe(
      'The Piano Roll target is disabled.',
    );
    pointer(hostWin, 'pointermove', { clientX: 24, clientY: 454, shiftKey: true });
    pointer(hostWin, 'pointermove', { clientX: 28, clientY: 439, shiftKey: true });
    pointer(hostWin, 'pointerup');
    expect(actions()).toEqual(['begin', 'end']);
    expect(onPatch).toHaveBeenCalledOnce();
  });

  it('keeps all cold gestures silent through Power on and releases audible sweeps', () => {
    const { header, noteCanvas } = render();
    act(() => {
      useBlueLiveStore.setState({ running: false });
    });
    pointer(header, 'pointerdown');
    pointer(hostWin, 'pointerup');
    pressKey(header, 'keydown', ' ');
    pressKey(header, 'keyup', ' ');
    pointer(noteCanvas, 'pointerdown');
    pointer(hostWin, 'pointermove', { clientY: 454 });
    pointer(hostWin, 'pointercancel');
    pointer(noteCanvas, 'pointerdown', { clientX: 8, shiftKey: true });
    act(() => {
      useBlueLiveStore.setState({ running: true });
    });
    pointer(hostWin, 'pointermove', { clientX: 16, clientY: 454, shiftKey: true });
    pointer(hostWin, 'pointerup');
    expect(actions()).toEqual([]);
    expect(onPatch).toHaveBeenCalledOnce();
    pointer(noteCanvas, 'pointerdown', { clientX: 8, shiftKey: true });
    pointer(hostWin, 'pointermove', { clientY: 454, shiftKey: true });
    pointer(hostWin, 'pointercancel');
    expect(actions()).toEqual(['begin', 'replace', 'end']);
    expect(onPatch).toHaveBeenCalledOnce();
  });
});

it.each(['attached', 'detached'] as const)(
  'fences Machine Apply and restores canonical feedback in the %s editor (T050)',
  async (placement) => {
    const data = new BlueData();
    const container = new PolyObject();
    container.newLayerAt(0).push(new Machine());
    data.getScore().length = 0;
    data.getScore().push(container);
    const documentId = 'machine-apply-browser';
    const sessionId = 39;
    const info = createProjectEditorSnapshot(data, null, sessionId, documentId);
    const machineTarget = info.score!.layerGroups[0]!.layers[0]!.items[0]!.editorTarget;
    const editor = createScoreObjectEditorDocument(data, { target: machineTarget });
    if (!editor) throw new Error('Expected a Machine editor');

    const subscriptionHost = document.createElement('div');
    const frame = placement === 'detached' ? document.createElement('iframe') : undefined;
    document.body.appendChild(subscriptionHost);
    if (frame) {
      frame.style.cssText = 'width: 900px; height: 580px';
      document.body.appendChild(frame);
    }
    const hostDocument = frame?.contentDocument ?? document;
    if (frame) {
      for (const sheet of document.head.querySelectorAll('style, link[rel="stylesheet"]'))
        hostDocument.head.appendChild(sheet.cloneNode(true));
    }
    const host = hostDocument.createElement('div');
    host.style.cssText = 'width: 880px; height: 540px';
    hostDocument.body.appendChild(host);
    const subscription = createRoot(subscriptionHost);
    const panel = createRoot(host);
    const flush = Promise.withResolvers<void>();
    const reply = Promise.withResolvers<ProjectAudioRequestResult>();
    const apply = vi.fn(
      (_request: ProjectAudioMachineApplyRequest): Promise<ProjectAudioRequestResult> =>
        reply.promise,
    );
    const originalFlush = useProjectStore.getState().flushPendingPatches;
    const flushPatches = vi.fn().mockReturnValueOnce(flush.promise).mockResolvedValue(undefined);
    const listeners = new Set<(status: SharedPlaybackStatus) => void>();
    const fence = {
      documentId,
      sessionId,
      documentRevision: 4,
      generation: '2',
      runToken: '1',
      appliedRevision: '1',
    };
    let status: SharedPlaybackStatus = {
      sequence: '1',
      available: true,
      fence,
      desired: 'alwaysOn',
      effective: 'alwaysOn',
      readiness: 'ready',
      transport: 'playing',
      scoreParticipating: true,
      tracks: [],
      machineApplications: {
        [machineTarget.selectionId]: { state: 'pending', authoredRevision: 4, acceptedRevision: 3 },
      },
    };
    function publish(next: SharedPlaybackStatus) {
      status = next;
      for (const listener of listeners) listener(next);
    }
    vi.stubGlobal('blueAPI', {
      ...unrelatedIpc,
      applyMachineToAudio: apply,
      getSharedPlaybackStatus: async () => status,
      onSharedPlaybackStatus: (listener: (value: SharedPlaybackStatus) => void) => {
        listeners.add(listener);
        return () => listeners.delete(listener);
      },
    });
    useProjectStore.getState().setProjectInfo({ ...info, loaded: true });
    useProjectStore.setState({ flushPendingPatches: flushPatches });
    const onPatch = vi.fn();
    const renderEditor = () =>
      panel.render(
        <HostDocumentContext.Provider value={hostDocument}>
          <MachineEditor document={editor} onPatch={onPatch} />
        </HostDocumentContext.Provider>,
      );
    const applyButton = () =>
      [...host.querySelectorAll('button')].find(
        (button) => button.textContent === 'Apply to Audio',
      )!;
    const feedback = () => host.querySelector('[role="status"]')?.textContent;

    try {
      await act(async () => {
        subscription.render(<ProjectAudioSubscription />);
        renderEditor();
      });
      expect(feedback()).toContain('Instrument changes pending');
      await act(async () => applyButton().click());
      expect(feedback()).toContain('Applying instrument');
      expect(applyButton().disabled).toBe(true);
      expect(apply).not.toHaveBeenCalled();

      await act(async () => {
        acceptProjectDocumentRevision(sessionId, 5);
        flush.resolve();
      });
      expect(apply).toHaveBeenCalledExactlyOnceWith(
        expect.objectContaining({
          documentId,
          sessionId,
          target: editor.target,
          expectedSourceRevision: 5,
        }),
      );
      const attemptId = apply.mock.calls[0]![0].attemptId;

      await act(async () => panel.render(null));
      expect(host.textContent).toBe('');
      await act(async () => {
        reply.resolve({
          attemptId,
          requestId: null,
          disposition: 'rejected',
          reason: 'Stale reply from the dismissed editor.',
        });
        publish({
          ...status,
          sequence: '2',
          fence: { ...fence, documentRevision: 5 },
          machineApplications: {
            [machineTarget.selectionId]: {
              state: 'failed',
              authoredRevision: 5,
              acceptedRevision: 3,
              reason: 'Instrument compilation failed.',
            },
          },
        });
        renderEditor();
      });
      expect(feedback()).toContain('Instrument compilation failed.');
      expect(feedback()).toContain('Correct the instrument and apply again.');
      expect(feedback()).not.toContain('Stale reply');
      expect(applyButton().disabled).toBe(false);

      const retry = Promise.withResolvers<ProjectAudioRequestResult>();
      apply.mockReturnValueOnce(retry.promise);
      await act(async () => applyButton().click());
      expect(feedback()).toContain('Applying instrument');
      expect(feedback()).not.toContain('Instrument applied');
      await act(async () => {
        retry.resolve({
          attemptId: apply.mock.calls[1]![0].attemptId,
          requestId: null,
          disposition: 'accepted',
        });
        publish({
          ...status,
          sequence: '3',
          machineApplications: {
            [machineTarget.selectionId]: {
              state: 'applied',
              authoredRevision: 5,
              acceptedRevision: 5,
            },
          },
        });
      });
      expect(feedback()).toContain('Instrument applied');

      const restart = 'Reopen Project Audio to load the updated tables for Machine “partikkel”.';
      apply.mockResolvedValueOnce({
        attemptId,
        requestId: null,
        disposition: 'rejected',
        reason: restart,
      });
      await act(async () => applyButton().click());
      expect(feedback()).toBe(restart);
      const message = host.querySelector('[role="status"]')!;
      const bounds = message.getBoundingClientRect();
      expect(bounds.top).toBeGreaterThanOrEqual(applyButton().getBoundingClientRect().bottom);
      expect(bounds.width).toBeGreaterThan(host.clientWidth * 0.8);
      const top = applyButton().getBoundingClientRect().top;
      await act(async () =>
        host.querySelector<HTMLButtonElement>('[aria-label="Dismiss audio message"]')!.click(),
      );
      expect(feedback()).toBeUndefined();
      expect(applyButton().getBoundingClientRect().top).toBe(top);
      await act(async () =>
        host.querySelector<HTMLButtonElement>('[aria-label="Show audio message"]')!.click(),
      );
      expect(feedback()).toBe(restart);
      const previousSession = Promise.withResolvers<ProjectAudioRequestResult>();
      apply.mockReturnValueOnce(previousSession.promise);
      await act(async () => applyButton().click());
      expect(apply).toHaveBeenCalledTimes(4);
      await act(async () =>
        publish({
          ...status,
          sequence: '4',
          fence: { ...fence, generation: '3' },
          machineApplications: undefined,
        }),
      );
      await act(async () =>
        previousSession.reject(new Error('Stale reply from the previous Project Audio session.')),
      );
      expect(feedback()).toContain('compatible Blue Engine');
      expect(feedback()).not.toContain('Stale reply');
      expect(applyButton().disabled).toBe(true);
      expect(onPatch).not.toHaveBeenCalled();
    } finally {
      await act(async () => {
        panel.unmount();
        subscription.unmount();
      });
      host.remove();
      frame?.remove();
      subscriptionHost.remove();
      useProjectStore.setState({ flushPendingPatches: originalFlush });
      useProjectStore.getState().clearProject();
      usePlaybackStore.getState().reset();
      useBlueLiveStore.getState().reset();
      vi.unstubAllGlobals();
    }
  },
);

it('announces Project Audio and lets detached Live Space arm saved Repeat by keyboard', async () => {
  const frame = document.createElement('iframe');
  const toolbar = document.createElement('div');
  document.body.append(toolbar, frame);
  const liveDoc = frame.contentDocument!;
  const liveHost = liveDoc.createElement('div');
  liveDoc.body.appendChild(liveHost);
  const toolbarRoot = createRoot(toolbar);
  const liveRoot = createRoot(liveHost);
  const docSession = 38;
  const audioFence = {
    documentId: 'project-performance-browser',
    sessionId: docSession,
    documentRevision: 0,
    generation: '5',
    runToken: '0',
    appliedRevision: '0',
  };
  const initialStatus: SharedPlaybackStatus = {
    sequence: '11',
    available: true,
    fence: audioFence,
    desired: 'renderOnPlay',
    effective: 'renderOnPlay',
    readiness: 'off',
    transport: 'stopped',
    inputReady: false,
    scoreParticipating: false,
    tracks: [],
  };
  type StatusListener = (status: SharedPlaybackStatus) => void;
  const listeners = new Set<StatusListener>();
  const publish = (status: SharedPlaybackStatus) => {
    for (const listener of listeners) listener(status);
  };
  const togglePower = vi.fn(async () => ({ ok: true }));
  const setRepeat = vi
    .fn()
    .mockResolvedValueOnce({ ok: false, message: 'Repeat could not start' })
    .mockResolvedValue({ ok: true });
  vi.stubGlobal('blueAPI', {
    ...unrelatedIpc,
    getSharedPlaybackStatus: async () => initialStatus,
    onSharedPlaybackStatus: (listener: StatusListener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    requestSharedPlayback: togglePower,
    setBlueLiveRepeat: setRepeat,
  });
  const data = new BlueData();
  data.getLiveData().setRepeatEnabled(true);
  useProjectStore.getState().setProjectInfo({
    ...createProjectEditorSnapshot(data, null, docSession, audioFence.documentId),
    loaded: true,
  });
  useBlueLiveStore.getState().reset();
  useBlueLiveStore.setState({ sequence: undefined });
  try {
    await act(async () => {
      toolbarRoot.render(
        <>
          <ProjectAudioSubscription />
          <MainToolbar />
        </>,
      );
      liveRoot.render(
        <HostDocumentContext.Provider value={liveDoc}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });
    const power = toolbar.querySelector<HTMLButtonElement>('button[aria-label="Project Audio"]')!;
    const repeat = liveHost.querySelector<HTMLButtonElement>('button[aria-label="Repeat"]')!;
    const trigger = Array.from(liveHost.querySelectorAll('button')).find(
      ({ textContent }) => textContent === 'Trigger',
    );
    expect(power.getAttribute('aria-pressed')).toBe('false');
    expect(trigger?.disabled).toBe(true);
    expect(setRepeat).not.toHaveBeenCalled();

    act(() => power.focus());
    await act(async () => await userEvent.keyboard('{Enter}'));
    expect(togglePower).toHaveBeenCalledExactlyOnceWith({ ...audioFence, type: 'audio-on' });
    const ready = {
      ...initialStatus,
      sequence: '12',
      readiness: 'ready',
      inputReady: true,
      powerHeld: true,
    } as const;
    act(() => publish(ready));
    expect(toolbar.querySelector('[role="status"]')?.textContent).toContain('Power held');
    expect(repeat.getAttribute('aria-pressed')).toBe('false');
    expect(setRepeat).not.toHaveBeenCalled();
    act(() => repeat.focus());
    await act(async () => await userEvent.keyboard('{Enter}'));
    expect(setRepeat).toHaveBeenCalledExactlyOnceWith(true, {
      sessionId: 5,
      documentRevision: 0,
      inputEpoch: '1',
    });
    const failure = Array.from(liveHost.querySelectorAll('[role="status"]')).filter(
      ({ textContent }) => textContent?.includes('Repeat could not start'),
    );
    expect(failure).toHaveLength(1);
    expect(liveDoc.activeElement).toBe(repeat);
    await act(async () => await userEvent.keyboard('{Enter}'));
    expect(setRepeat).toHaveBeenCalledTimes(2);
    act(() => publish({ ...ready, sequence: '13', repeatArmed: true }));
    expect(repeat.getAttribute('aria-pressed')).toBe('true');
    expect(liveDoc.activeElement).toBe(repeat);
  } finally {
    act(() => {
      liveRoot.unmount();
      toolbarRoot.unmount();
    });
    frame.remove();
    toolbar.remove();
    useProjectStore.getState().clearProject();
    useBlueLiveStore.getState().reset();
    usePlaybackStore.getState().reset();
    vi.unstubAllGlobals();
  }
});

it.each(['Ctrl', 'Cmd'])(
  'explains a cold %s+Enter once and preserves the detached editor during IME and blank-line evaluation',
  checkDetachedEvaluate,
);

async function checkDetachedEvaluate(modifier: string) {
  const frame = document.createElement('iframe');
  document.body.appendChild(frame);
  const doc = frame.contentDocument!;
  const root = createRoot(doc.body.appendChild(doc.createElement('div')));
  const submit = vi.fn();
  const scoreLine = 'i 1 0 2';
  const text = scoreLine + '\n   \ni 2 0 1';
  const change = vi.fn();
  const render = (enabled: boolean) =>
    act(async () => {
      root.render(
        <HostDocumentContext.Provider value={doc}>
          <PanelToasts>
            <SelectedCodeEditor
              mode="sco"
              value={text}
              ariaLabel="Global Score"
              onChange={change}
              onEvaluateCode={submit}
              evaluateCodeEnabled={enabled}
            />
          </PanelToasts>
        </HostDocumentContext.Provider>,
      );
    });
  try {
    await render(false);
    const editor = doc.querySelector<HTMLElement>('.cm-content')!;
    const view = EditorView.findFromDOM(editor)!;
    const shortcut = () =>
      editor.dispatchEvent(
        new KeyboardEvent('keydown', {
          key: 'Enter',
          code: 'Enter',
          ctrlKey: modifier === 'Ctrl',
          metaKey: modifier === 'Cmd',
          bubbles: true,
          cancelable: true,
        }),
      );
    await act(async () => {
      editor.focus();
      shortcut();
    });
    const errors = () => doc.querySelectorAll('[data-sonner-toast]');
    await vi.waitFor(() => expect(errors()).toHaveLength(1));
    expect(errors()[0]!.textContent).toContain(SHARED_EVALUATION_GUIDANCE);
    expect(doc.activeElement).toBe(editor);
    expect(doc.querySelector('.cm-blue-code-eval-flash')).toBeNull();
    await render(true);
    await act(async () => {
      editor.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }));
      shortcut();
      editor.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true }));
    });
    expect(submit).not.toHaveBeenCalled();
    expect(view.state.doc.toString()).toBe(text);
    expect(errors()).toHaveLength(1);
    await act(async () => {
      shortcut();
    });
    expect(submit).toHaveBeenCalledExactlyOnceWith(scoreLine);
    expect(doc.activeElement).toBe(editor);

    const blankPosition = view.state.doc.line(2).from + 1;
    await act(async () => {
      view.dispatch({ selection: { anchor: blankPosition } });
      shortcut();
    });
    expect(view.state.doc.toString()).toBe(text);
    expect(view.state.selection.main.head).toBe(blankPosition);
    expect(change).not.toHaveBeenCalled();
    expect(submit).toHaveBeenCalledTimes(1);
    expect(errors()).toHaveLength(1);
    expect(doc.activeElement).toBe(editor);
  } finally {
    await act(async () => root.unmount());
    frame.remove();
  }
}
