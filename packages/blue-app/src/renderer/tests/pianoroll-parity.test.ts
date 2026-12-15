import { describe, expect, it, vi } from 'vite-plus/test';
import type {
  PianoRollAuditionRequest,
  ProjectInputOutcome,
} from '../../shared/project-performance';
import { PianoRollAudition } from '../components/workbench/panels/score-object/editors/pianoroll/PianoRollAudition';
import {
  applyPianoRollPatchToPayload,
  CENTER_OCTAVE,
  type FieldDefSnapshot,
  GENERATE_FREQUENCY,
  GENERATE_MIDI,
  GENERATE_PCH,
  type PianoRollPayload,
  formatPianoRollPitch,
} from '../components/workbench/panels/score-object/editors/pianoroll/types';
import {
  NoteCanvasMouseListener,
  type NoteCanvasListenerCallbacks,
} from '../components/workbench/panels/score-object/editors/pianoroll/NoteCanvasMouseListener';

function createFieldDefinition(overrides: Partial<FieldDefSnapshot> = {}): FieldDefSnapshot {
  return {
    fieldName: 'AMP',
    fieldType: 'CONTINUOUS',
    minValue: 0,
    maxValue: 1,
    defaultValue: 0.5,
    ...overrides,
  };
}

function createPayload(overrides: Partial<PianoRollPayload> = {}): PianoRollPayload {
  return {
    instrumentId: '1',
    noteTemplate: 'i <INSTR_ID> <START> <DUR> <FREQ> <AMP>',
    pchGenerationMethod: GENERATE_MIDI,
    transposition: 0,
    pixelSecond: 40,
    noteHeight: 10,
    snapEnabled: false,
    snapValue: 'SIXTEENTH',
    useGlobalRuler: false,
    primaryTimeDisplay: 'BEATS',
    secondaryTimeDisplay: 'TIME',
    secondaryRulerEnabled: false,
    scale: {
      scaleName: '12TET',
      baseFrequency: 261.625565,
      octave: 2,
      ratios: Array.from({ length: 12 }, (_, index) => Math.pow(Math.pow(2, 1 / 12), index)),
    },
    fieldDefinitions: [createFieldDefinition()],
    notes: [
      {
        octave: CENTER_OCTAVE,
        scaleDegree: 0,
        start: 1,
        duration: 1,
        fieldValues: [0.5],
        noteTemplate: null,
      },
    ],
    capabilities: {
      fieldEditor: true,
      clipboard: true,
      undo: true,
      noteTemplateOverride: true,
    },
    deferredCapabilities: [],
    ...overrides,
  };
}

function createMouseEvent(
  overrides: Partial<
    MouseEventInit & {
      button: number;
      shiftKey: boolean;
      ctrlKey: boolean;
      metaKey: boolean;
      clientX: number;
      clientY: number;
    }
  > = {},
) {
  return {
    button: 0,
    shiftKey: false,
    ctrlKey: false,
    metaKey: false,
    altKey: false,
    clientX: 0,
    clientY: 0,
    preventDefault() {},
    stopPropagation() {},
    ...overrides,
  } as unknown as React.MouseEvent;
}

function createRect() {
  return {
    x: 0,
    y: 0,
    left: 0,
    top: 0,
    right: 800,
    bottom: 600,
    width: 800,
    height: 600,
    toJSON() {
      return this;
    },
  } as unknown as DOMRect;
}

function getMidiNoteY(octave: number, scaleDegree: number, noteHeight: number): number {
  return (127 - (octave * 12 + scaleDegree)) * noteHeight;
}

function createListenerHarness(
  overrides: {
    notes?: PianoRollPayload['notes'];
    selectedIndices?: Set<number>;
    selectedFieldDef?: FieldDefSnapshot | null;
    snapEnabled?: boolean;
    audition?: NoteCanvasListenerCallbacks['audition'];
    scrollForReplay?: boolean;
  } = {},
) {
  const payload = createPayload({
    notes: overrides.notes ?? createPayload().notes,
    snapEnabled: overrides.snapEnabled ?? false,
  });
  const calls = {
    addNote: [] as Array<[number, number, number, number | undefined]>,
    commitNoteTimeEdit: [] as Array<Parameters<NoteCanvasListenerCallbacks['commitNoteTimeEdit']>>,
    commitFieldEdit: [] as Array<Parameters<NoteCanvasListenerCallbacks['commitFieldEdit']>>,
    setSelection: [] as Array<number[]>,
  };

  let selectedIndices = overrides.selectedIndices ?? new Set<number>();
  let canvasTop = 0;
  let pasteTarget: { startBeat: number; octave: number; scaleDegree: number } | null = null;

  const callbacks: NoteCanvasListenerCallbacks = {
    get notes() {
      return payload.notes;
    },
    get scale() {
      return payload.scale;
    },
    get fieldDefinitions() {
      return payload.fieldDefinitions;
    },
    get selectedIndices() {
      return selectedIndices;
    },
    get pixelSecond() {
      return payload.pixelSecond;
    },
    get noteHeight() {
      return payload.noteHeight;
    },
    get snapEnabled() {
      return payload.snapEnabled;
    },
    get snapBeats() {
      return 0;
    },
    get durationBeats() {
      return 8;
    },
    get selectedFieldDef() {
      return overrides.selectedFieldDef ?? payload.fieldDefinitions[0] ?? null;
    },
    get pchGenerationMethod() {
      return payload.pchGenerationMethod;
    },
    audition: overrides.audition,
    addNote: (...args) => {
      calls.addNote.push(args);
    },
    commitNoteTimeEdit: (...args) => {
      calls.commitNoteTimeEdit.push(args);
    },
    commitFieldEdit: (...args) => {
      calls.commitFieldEdit.push(args);
    },
    removeSelectedNotes() {},
    copySelectedNotes() {},
    cutSelectedNotes() {},
    pasteNotesAt() {},
    setPasteTarget(target) {
      pasteTarget = target;
    },
    setSelection(indices) {
      selectedIndices = new Set(indices);
      calls.setSelection.push([...indices]);
    },
    addToSelection(index) {
      selectedIndices = new Set([...selectedIndices, index]);
    },
    removeFromSelection(index) {
      selectedIndices = new Set([...selectedIndices].filter((value) => value !== index));
    },
    clearSelection() {
      selectedIndices = new Set();
    },
    requestRedraw() {},
    getCanvasRect() {
      return { ...createRect(), top: canvasTop };
    },
    getViewportRect() {
      return { ...createRect(), top: overrides.scrollForReplay ? 465 : 0 };
    },
    getScrollPosition() {
      return { scrollLeft: 0, scrollTop: 0 };
    },
    getViewportSize() {
      return { width: 800, height: 600 };
    },
    setScrollPosition(_left, top) {
      canvasTop = -top;
    },
  };

  return {
    listener: new NoteCanvasMouseListener(callbacks),
    calls,
    payload,
    getPasteTarget: () => pasteTarget,
  };
}

describe('PianoRoll editor parity helpers', () => {
  it('formats note tooltip pitch text like Java PianoRollCanvas', () => {
    expect(formatPianoRollPitch(7, 7, GENERATE_FREQUENCY, 12)).toBe('7.07');
    expect(formatPianoRollPitch(7, 7, GENERATE_PCH, 12)).toBe('7.7');
    expect(formatPianoRollPitch(7, 7, GENERATE_MIDI, 12)).toBe('91');
  });

  it('applies note-template and field-definition patches to the renderer payload', () => {
    const payload = createPayload();

    const updated = applyPianoRollPatchToPayload(payload, {
      addFieldDef: createFieldDefinition({
        fieldName: 'PAN',
        fieldType: 'DISCRETE',
        minValue: 0,
        maxValue: 8,
        defaultValue: 5,
      }),
      pianoRollNoteBatch: {
        operations: [
          {
            kind: 'update',
            noteIndex: 0,
            note: {
              ...payload.notes[0]!,
              noteTemplate: 'i2 <START> <DUR> <FREQ> <AMP> <PAN>',
            },
          },
        ],
      },
    });

    expect(updated.notes[0]!.noteTemplate).toBe('i2 <START> <DUR> <FREQ> <AMP> <PAN>');
    expect(updated.fieldDefinitions).toHaveLength(2);
    expect(updated.notes[0]!.fieldValues).toEqual([0.5, 5]);
  });
});

describe('NoteCanvasMouseListener', () => {
  it('commits a created note from shift-drag on empty canvas', () => {
    const harness = createListenerHarness({ notes: [] });
    const y = getMidiNoteY(CENTER_OCTAVE, 0, harness.payload.noteHeight) + 5;

    harness.listener.mousePressed(createMouseEvent({ clientX: 80, clientY: y, shiftKey: true }));
    harness.listener.mouseDragged(createMouseEvent({ clientX: 120, clientY: y, shiftKey: true }));
    harness.listener.mouseReleased(createMouseEvent({ clientX: 120, clientY: y, shiftKey: true }));

    expect(harness.calls.addNote).toHaveLength(1);
    expect(harness.calls.addNote[0]![0]).toBeCloseTo(2);
    expect(harness.calls.addNote[0]![1]).toBe(0);
    expect(harness.calls.addNote[0]![2]).toBe(CENTER_OCTAVE);
    expect(harness.calls.addNote[0]![3]).toBeCloseTo(1.125);
    expect(harness.getPasteTarget()).toEqual({
      startBeat: 2,
      octave: CENTER_OCTAVE,
      scaleDegree: 0,
    });
  });

  it('commits moved note timing and pitch from drag gestures', () => {
    const note = createPayload().notes[0]!;
    const harness = createListenerHarness({ notes: [note], selectedIndices: new Set([0]) });
    const startX = note.start * harness.payload.pixelSecond + 10;
    const startY = getMidiNoteY(note.octave, note.scaleDegree, harness.payload.noteHeight) + 5;

    harness.listener.mousePressed(createMouseEvent({ clientX: startX, clientY: startY }));
    harness.listener.mouseDragged(createMouseEvent({ clientX: startX + 40, clientY: startY - 20 }));
    harness.listener.mouseReleased(
      createMouseEvent({ clientX: startX + 40, clientY: startY - 20 }),
    );

    expect(harness.calls.commitNoteTimeEdit).toHaveLength(1);
    expect(harness.calls.commitNoteTimeEdit[0]![1][0]).toMatchObject({
      noteIndex: 0,
      originStart: 2,
      originDuration: 1,
      octave: CENTER_OCTAVE,
      scaleDegree: 2,
    });
  });

  it('commits field edits for the selected note set', () => {
    const note = createPayload().notes[0]!;
    const harness = createListenerHarness({ notes: [note], selectedIndices: new Set([0]) });
    const startX = note.start * harness.payload.pixelSecond + 10;
    const startY = getMidiNoteY(note.octave, note.scaleDegree, harness.payload.noteHeight) + 5;

    harness.listener.mousePressed(
      createMouseEvent({ clientX: startX, clientY: startY, ctrlKey: true }),
    );
    harness.listener.mouseDragged(
      createMouseEvent({ clientX: startX, clientY: startY - 50, ctrlKey: true }),
    );
    harness.listener.mouseReleased(
      createMouseEvent({ clientX: startX, clientY: startY - 50, ctrlKey: true }),
    );

    expect(harness.calls.commitFieldEdit).toHaveLength(1);
    expect(harness.calls.commitFieldEdit[0]![0]).toEqual([0]);
    expect(harness.calls.commitFieldEdit[0]![1]).toBe(0);
    expect(harness.calls.commitFieldEdit[0]![3][0]).toBeGreaterThan(0.5);
  });

  it('selects notes covered by a marquee drag', () => {
    const payload = createPayload({
      notes: [
        createPayload().notes[0]!,
        {
          octave: CENTER_OCTAVE,
          scaleDegree: 4,
          start: 5,
          duration: 1,
          fieldValues: [0.25],
          noteTemplate: null,
        },
      ],
    });
    const harness = createListenerHarness({ notes: payload.notes });
    const note = payload.notes[0]!;
    const noteX = note.start * payload.pixelSecond;
    const noteY = getMidiNoteY(note.octave, note.scaleDegree, payload.noteHeight);

    harness.listener.mousePressed(createMouseEvent({ clientX: noteX - 20, clientY: noteY - 20 }));
    harness.listener.mouseDragged(createMouseEvent({ clientX: noteX + 60, clientY: noteY + 20 }));
    harness.listener.mouseReleased(createMouseEvent({ clientX: noteX + 60, clientY: noteY + 20 }));

    expect(harness.calls.setSelection.at(-1)).toEqual([0]);
  });

  it('previews only the moved note and does not commit until release', () => {
    const note = createPayload().notes[0]!;
    const untouched = { ...note, start: 5 };
    const harness = createListenerHarness({
      notes: [note, untouched],
      selectedIndices: new Set([0]),
    });
    const startX = note.start * harness.payload.pixelSecond + 10;
    const startY = getMidiNoteY(note.octave, note.scaleDegree, harness.payload.noteHeight) + 5;

    harness.listener.mousePressed(createMouseEvent({ clientX: startX, clientY: startY }));
    harness.listener.mouseDragged(createMouseEvent({ clientX: startX + 40, clientY: startY - 20 }));

    expect(harness.calls.commitNoteTimeEdit).toHaveLength(0);
    const preview = harness.listener.getPreviewNotes()!;
    expect([...preview.keys()]).toEqual([0]);
    expect(preview.get(0)!.start).toBeCloseTo(2);
    expect(note.start).toBe(1);
    expect(untouched.start).toBe(5);

    harness.listener.mouseReleased(
      createMouseEvent({ clientX: startX + 40, clientY: startY - 20 }),
    );

    expect(harness.calls.commitNoteTimeEdit).toHaveLength(1);
    expect(harness.listener.getPreviewNotes()).toBeNull();
  });

  it('discards previewNotes and does not commit on cancel() during note move', () => {
    const note = createPayload().notes[0]!;
    const harness = createListenerHarness({ notes: [note], selectedIndices: new Set([0]) });
    const startX = note.start * harness.payload.pixelSecond + 10;
    const startY = getMidiNoteY(note.octave, note.scaleDegree, harness.payload.noteHeight) + 5;

    harness.listener.mousePressed(createMouseEvent({ clientX: startX, clientY: startY }));
    harness.listener.mouseDragged(createMouseEvent({ clientX: startX + 40, clientY: startY - 20 }));

    expect(harness.listener.getPreviewNotes()).not.toBeNull();

    harness.listener.cancel();

    expect(harness.listener.getPreviewNotes()).toBeNull();
    expect(harness.listener.getDragMode()).toBe('NONE');
    expect(harness.calls.commitNoteTimeEdit).toHaveLength(0);

    harness.listener.mouseReleased(
      createMouseEvent({ clientX: startX + 40, clientY: startY - 20 }),
    );
    expect(harness.calls.commitNoteTimeEdit).toHaveLength(0);
  });

  it('does not commit when note is dragged back to original position (net zero)', () => {
    const note = createPayload().notes[0]!;
    const harness = createListenerHarness({ notes: [note], selectedIndices: new Set([0]) });
    const startX = note.start * harness.payload.pixelSecond + 10;
    const startY = getMidiNoteY(note.octave, note.scaleDegree, harness.payload.noteHeight) + 5;

    harness.listener.mousePressed(createMouseEvent({ clientX: startX, clientY: startY }));
    harness.listener.mouseDragged(createMouseEvent({ clientX: startX + 40, clientY: startY - 20 }));
    harness.listener.mouseDragged(createMouseEvent({ clientX: startX, clientY: startY }));
    harness.listener.mouseReleased(createMouseEvent({ clientX: startX, clientY: startY }));

    expect(harness.calls.commitNoteTimeEdit).toHaveLength(0);
    expect(harness.listener.getPreviewNotes()).toBeNull();
  });

  it('keeps local preview during resize and cancel() discards without commit', () => {
    const note = createPayload().notes[0]!;
    const harness = createListenerHarness({ notes: [note], selectedIndices: new Set([0]) });
    const noteX = note.start * harness.payload.pixelSecond;
    const noteW = note.duration * harness.payload.pixelSecond;
    const rightEdgeX = noteX + noteW - 2;
    const startY = getMidiNoteY(note.octave, note.scaleDegree, harness.payload.noteHeight) + 5;

    harness.listener.mousePressed(createMouseEvent({ clientX: rightEdgeX, clientY: startY }));
    expect(harness.listener.getDragMode()).toBe('RESIZE_RIGHT');

    harness.listener.mouseDragged(createMouseEvent({ clientX: rightEdgeX + 40, clientY: startY }));
    expect(harness.calls.commitNoteTimeEdit).toHaveLength(0);
    expect(harness.listener.getPreviewNotes()).not.toBeNull();
    expect(harness.listener.getPreviewNotes()!.get(0)!.duration).toBeGreaterThan(note.duration);

    harness.listener.cancel();
    expect(harness.listener.getPreviewNotes()).toBeNull();
    expect(harness.calls.commitNoteTimeEdit).toHaveLength(0);
  });

  it('keeps local field editing preview and cancel() discards without commit', () => {
    const note = createPayload().notes[0]!;
    const harness = createListenerHarness({ notes: [note], selectedIndices: new Set([0]) });
    const startX = note.start * harness.payload.pixelSecond + 10;
    const startY = getMidiNoteY(note.octave, note.scaleDegree, harness.payload.noteHeight) + 5;

    harness.listener.mousePressed(
      createMouseEvent({ clientX: startX, clientY: startY, ctrlKey: true }),
    );
    expect(harness.listener.getDragMode()).toBe('FIELD_EDIT');

    harness.listener.mouseDragged(
      createMouseEvent({ clientX: startX, clientY: startY - 50, ctrlKey: true }),
    );
    expect(harness.calls.commitFieldEdit).toHaveLength(0);

    harness.listener.cancel();
    expect(harness.listener.getDragMode()).toBe('NONE');
    expect(harness.calls.commitFieldEdit).toHaveLength(0);
  });

  it('does not commit field edits when dragged back to original value (net zero)', () => {
    const note = createPayload().notes[0]!;
    const harness = createListenerHarness({ notes: [note], selectedIndices: new Set([0]) });
    const startX = note.start * harness.payload.pixelSecond + 10;
    const startY = getMidiNoteY(note.octave, note.scaleDegree, harness.payload.noteHeight) + 5;

    harness.listener.mousePressed(
      createMouseEvent({ clientX: startX, clientY: startY, ctrlKey: true }),
    );
    harness.listener.mouseDragged(
      createMouseEvent({ clientX: startX, clientY: startY - 50, ctrlKey: true }),
    );
    harness.listener.mouseDragged(
      createMouseEvent({ clientX: startX, clientY: startY, ctrlKey: true }),
    );
    harness.listener.mouseReleased(
      createMouseEvent({ clientX: startX, clientY: startY, ctrlKey: true }),
    );

    expect(harness.calls.commitFieldEdit).toHaveLength(0);
  });

  it('autoscroller starts on edge drag and stops on cancel or mouseReleased', () => {
    const note = createPayload().notes[0]!;
    const harness = createListenerHarness({ notes: [note], selectedIndices: new Set([0]) });
    const startX = note.start * harness.payload.pixelSecond + 10;
    const startY = getMidiNoteY(note.octave, note.scaleDegree, harness.payload.noteHeight) + 5;

    harness.listener.mousePressed(createMouseEvent({ clientX: startX, clientY: startY }));
    harness.listener.mouseDragged(createMouseEvent({ clientX: 790, clientY: 10 }));

    expect(harness.listener.getAutoScroller().isScrolling()).toBe(true);

    harness.listener.cancel();
    expect(harness.listener.getAutoScroller().isScrolling()).toBe(false);
  });
});

function auditionFixture(prepare?: () => Promise<unknown>) {
  let inputEpoch = '1';
  let ready = true;
  const target = {
    selectionId: 'roll-1',
    selectedObjectType: 'PianoRoll',
    editorObjectType: 'PianoRoll',
    ownerKind: 'timeline' as const,
    displayContext: 'timeline' as const,
    location: { rootGroupIndex: 0, containerPath: [], layerIndex: 0, objectIndex: 0 },
    supportsTimeBehavior: true,
    supportsRepeatPoint: true,
    supportsNoteProcessorChain: true,
  };
  const send = vi.fn(async (_request: PianoRollAuditionRequest): Promise<ProjectInputOutcome> => ({
    ok: true,
  }));
  const report = vi.fn();
  const audition = new PianoRollAudition({
    audioFence: () => (ready ? { sessionId: 2, documentRevision: 9, inputEpoch } : null),
    target: () => ({ target }),
    send,
    report,
    prepare,
    gestureId: () => 'test-gesture',
  });
  return {
    audition,
    send,
    report,
    setReady: (value: boolean) => {
      ready = value;
    },
    panic: () => {
      inputEpoch = '2';
    },
  };
}

describe('Piano Roll audition ownership', () => {
  const firstPitch = { octave: 8, scaleDegree: 0 };
  const nextPitch = { octave: 8, scaleDegree: 1 };
  it('releases before acknowledgement and ignores stale completions and repeated rows', async () => {
    const { audition, send, report } = auditionFixture();
    const first = Promise.withResolvers<ProjectInputOutcome>();
    const middle = Promise.withResolvers<ProjectInputOutcome>();
    send.mockReturnValueOnce(first.promise).mockReturnValueOnce(middle.promise);
    audition.begin('header', firstPitch);
    for (let i = 0; i < 10; i++) audition.replace('header', firstPitch);
    audition.replace('header', nextPitch);
    audition.replace('header', firstPitch);
    audition.end('header');
    middle.resolve({ ok: false, message: 'obsolete pitch' });
    first.resolve({ ok: false, message: 'obsolete start' });
    await Promise.resolve();
    expect(send.mock.calls.map(([r]) => [r.type, r.sequence, r.scaleDegree])).toEqual([
      ['begin', 1, 0],
      ['replace', 2, 1],
      ['replace', 3, 0],
      ['end', 4, 0],
    ]);
    expect(report).not.toHaveBeenCalledWith(expect.any(String));
  });

  it('keeps a cold gesture silent and ends an old gesture after panic', () => {
    const { audition, send, setReady, panic } = auditionFixture();
    setReady(false);
    audition.begin('header', firstPitch);
    setReady(true);
    audition.replace('header', nextPitch);
    audition.end('header');
    expect(send).not.toHaveBeenCalled();
    audition.begin('header', firstPitch);
    panic();
    audition.cancelIfInvalid();
    audition.replace('header', nextPitch);
    expect(send.mock.calls.map(([request]) => [request.type, request.inputEpoch])).toEqual([
      ['begin', '1'],
      ['end', '1'],
    ]);
  });

  it('keeps only the last pitch while waiting for edits and suppresses an ended gesture', async () => {
    const deferred = Promise.withResolvers<void>();
    const { audition, send } = auditionFixture(() => deferred.promise);
    audition.begin('header', firstPitch);
    audition.replace('header', nextPitch);
    audition.end('header');
    const companions = [1, 2];
    audition.begin('canvas', firstPitch, 0, companions);
    companions.pop();
    audition.replace('canvas', nextPitch);
    expect(send).not.toHaveBeenCalled();
    deferred.resolve();
    await Promise.resolve();
    expect(send).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({
        type: 'begin',
        scaleDegree: 1,
        noteIndex: 0,
        companionIndices: [1, 2],
      }),
    );
    audition.end();
  });

  it('ignores scroll replay and horizontal motion for an active note audition', () => {
    vi.useFakeTimers();
    try {
      const { audition, send } = auditionFixture();
      const { listener } = createListenerHarness({ audition, scrollForReplay: true });
      const y = getMidiNoteY(8, 0, 10) + 3;
      listener.mousePressed(createMouseEvent({ clientX: 57, clientY: y }));
      listener.mouseDragged(createMouseEvent({ clientX: 58, clientY: y }));
      vi.advanceTimersByTime(150);
      listener.mouseDragged(createMouseEvent({ clientX: 60, clientY: y }));
      listener.cancel();
      expect(send.mock.calls.map(([r]) => r.type)).toEqual(['begin', 'end']);
      listener.dispose();
    } finally {
      vi.useRealTimers();
    }
  });

  it('plays the grabbed note and its clamped moving pitch, and leaves excluded gestures silent', () => {
    const { audition, send } = auditionFixture();
    const { listener } = createListenerHarness({
      audition,
      notes: [
        { ...createPayload().notes[0]!, scaleDegree: 4 },
        { ...createPayload().notes[0]!, scaleDegree: 0 },
      ],
      selectedIndices: new Set([0, 1]),
    });
    const y = getMidiNoteY(8, 0, 10) + 3;
    listener.mousePressed(createMouseEvent({ clientX: 57, clientY: y }));
    for (let i = 0; i < 10; i++)
      listener.mouseDragged(createMouseEvent({ clientX: 57 + i, clientY: y }));
    listener.mouseDragged(createMouseEvent({ clientX: 66, clientY: y - 10 }));
    listener.mouseReleased();
    expect(send.mock.calls.map(([r]) => [r.type, r.noteIndex, r.scaleDegree])).toEqual([
      ['begin', 1, 0],
      ['replace', 1, 1],
      ['end', 1, 1],
    ]);
    send.mockClear();
    for (const gesture of [
      { clientX: 41, clientY: y },
      { clientX: 79, clientY: y },
      { clientX: 57, clientY: y, ctrlKey: true },
      { clientX: 57, clientY: y, shiftKey: true },
      { clientX: 9, clientY: y },
    ]) {
      listener.mousePressed(createMouseEvent(gesture));
      listener.mouseDragged(createMouseEvent({ clientX: gesture.clientX, clientY: y - 20 }));
      listener.cancel();
    }
    expect(send).not.toHaveBeenCalled();
    listener.dispose();
  });

  it('keeps only selected notes directly overlapping the grabbed note in the audition', () => {
    const { audition, send } = auditionFixture();
    const defaults = createPayload().notes[0]!;
    const selectedIndices = new Set([4, 2, 1, 3, 0, 6]);
    const { listener } = createListenerHarness({
      audition,
      selectedIndices,
      notes: [
        defaults,
        { ...defaults, start: 0.75, duration: 0.5, scaleDegree: 1 },
        { ...defaults, start: 1.75, duration: 0.5, scaleDegree: 2 },
        { ...defaults, start: 2, octave: 10, scaleDegree: 7 },
        { ...defaults, start: 2.125, duration: 0.5, scaleDegree: 4 },
        { ...defaults, start: 1.25, duration: 0.5, scaleDegree: 5 },
        { ...defaults, start: 1.5, duration: 0, scaleDegree: 6 },
      ],
    });
    const x = 57;
    const y = getMidiNoteY(8, 0, 10) + 3;
    listener.mousePressed(createMouseEvent({ clientX: x, clientY: y }));
    // A later change to the selection cannot change the held chord.
    selectedIndices.delete(2);
    selectedIndices.add(5);
    listener.mouseDragged(createMouseEvent({ clientX: x + 10, clientY: y }));
    // The selected top-row note clamps upward movement for the whole edit.
    listener.mouseDragged(createMouseEvent({ clientX: x + 10, clientY: y - 10 }));
    listener.mouseDragged(createMouseEvent({ clientX: x + 10, clientY: y + 10 }));
    listener.mouseDragged(createMouseEvent({ clientX: x + 10, clientY: y + 10 }));
    listener.cancel();
    const requests = send.mock.calls.map(([request]) => request);
    expect(requests.map(({ type }) => type)).toEqual(['begin', 'replace', 'end']);
    expect(requests[0]).toMatchObject({
      noteIndex: 0,
      companionIndices: [1, 2],
      octave: 8,
      scaleDegree: 0,
    });
    expect(requests[1]).toMatchObject({
      noteIndex: 0,
      companionIndices: [1, 2],
      octave: 7,
      scaleDegree: 11,
    });
    expect(requests[2]).not.toHaveProperty('companionIndices');
    listener.dispose();
  });

  it('auditions an unselected note alone even if overlapping notes were selected', () => {
    const { audition, send } = auditionFixture();
    const defaults = createPayload().notes[0]!;
    const { listener, calls } = createListenerHarness({
      audition,
      selectedIndices: new Set([1]),
      notes: [defaults, { ...defaults, scaleDegree: 1 }],
    });
    listener.mousePressed(createMouseEvent({ clientX: 57, clientY: getMidiNoteY(8, 0, 10) + 3 }));
    listener.mouseReleased();
    expect(calls.setSelection).toEqual([[0]]);
    const request = send.mock.calls[0]?.[0];
    expect(request).toMatchObject({ type: 'begin', noteIndex: 0 });
    expect(request).not.toHaveProperty('companionIndices');
    listener.dispose();
  });

  it('leaves a body to audition between the resize handles of a short note', () => {
    const { audition, send } = auditionFixture();
    const { listener } = createListenerHarness({
      audition,
      notes: [{ ...createPayload().notes[0]!, duration: 0.0625 }],
    });
    const y = getMidiNoteY(8, 0, 10) + 3;
    listener.mousePressed(createMouseEvent({ clientX: 42, clientY: y }));
    expect(listener.getDragMode()).toBe('MOVE');
    listener.mouseReleased();
    expect(send.mock.calls.map(([r]) => r.type)).toEqual(['begin', 'end']);
    listener.mousePressed(createMouseEvent({ clientX: 40.5, clientY: y }));
    expect(listener.getDragMode()).toBe('RESIZE_LEFT');
    listener.cancel();
    expect(send).toHaveBeenCalledTimes(2);
  });

  it('sweeps a draw audibly and keeps its initial authored pitch and edited duration', () => {
    const { audition, send } = auditionFixture();
    const { listener, calls } = createListenerHarness({ notes: [], audition });
    const y = getMidiNoteY(8, 0, 10) + 3;
    listener.mousePressed(createMouseEvent({ clientX: 20, clientY: y, shiftKey: true }));
    listener.mouseDragged(createMouseEvent({ clientX: 40, clientY: y - 20, shiftKey: true }));
    listener.mouseReleased();
    expect(send.mock.calls.map(([r]) => [r.type, r.noteIndex, r.scaleDegree])).toEqual([
      ['begin', undefined, 0],
      ['replace', undefined, 2],
      ['end', undefined, 2],
    ]);
    expect(calls.addNote).toEqual([[0.5, 0, 8, 0.625]]);
  });
});
