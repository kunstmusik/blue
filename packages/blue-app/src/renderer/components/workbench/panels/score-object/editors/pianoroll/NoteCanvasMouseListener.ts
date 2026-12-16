import { overlapsRollNote } from '../../../../../../../shared/project-performance';
import type { NoteSnapshot, ScaleSnapshot, FieldDefSnapshot, DragMode, NoteData } from './types';
import type { PianoRollAudition } from './PianoRollAudition';
import {
  pianoRollPitchAtY,
  snapBeatFloor,
  snapBeatRound,
  OCTAVES,
  CENTER_OCTAVE,
  GENERATE_MIDI,
  MIDI_NOTE_COUNT,
} from './types';

const EDGE = 5;
const AUTO_SCROLL_MARGIN = 30;
const AUTO_SCROLL_SPEED = 10;

export interface NoteCanvasListenerCallbacks {
  readonly notes: NoteSnapshot[];
  readonly scale: ScaleSnapshot;
  readonly fieldDefinitions: FieldDefSnapshot[];
  readonly selectedIndices: Set<number>;
  readonly pixelSecond: number;
  readonly noteHeight: number;
  readonly snapEnabled: boolean;
  readonly snapBeats: number;
  readonly durationBeats: number;
  readonly selectedFieldDef: FieldDefSnapshot | null;
  readonly pchGenerationMethod: number;

  audition?: Pick<PianoRollAudition, 'begin' | 'replace' | 'end'>;
  addNote: (start: number, scaleDegree: number, octave: number, duration?: number) => void;
  commitNoteTimeEdit: (noteData: NoteData[], endData: NoteData[]) => void;
  commitFieldEdit: (
    noteIndices: number[],
    fieldIndex: number,
    originalValues: number[],
    endValues: number[],
  ) => void;
  removeSelectedNotes: () => void;
  copySelectedNotes: () => void;
  cutSelectedNotes: () => void;
  pasteNotesAt: (startBeat: number, octave: number, scaleDegree: number) => void;
  setPasteTarget: (target: { startBeat: number; octave: number; scaleDegree: number }) => void;
  setSelection: (indices: Set<number>) => void;
  addToSelection: (index: number) => void;
  removeFromSelection: (index: number) => void;
  clearSelection: () => void;
  requestRedraw: () => void;
  getCanvasRect: () => DOMRect | null;
  getViewportRect: () => DOMRect | null;
  getScrollPosition: () => { scrollLeft: number; scrollTop: number };
  getViewportSize: () => { width: number; height: number };
  setScrollPosition: (left: number, top: number) => void;
}

export type PianoRollGestureState =
  | { readonly kind: 'idle' }
  | {
      readonly kind: 'selecting';
      readonly startX: number;
      readonly startY: number;
      currentX: number;
      currentY: number;
      pointerX: number;
      pointerY: number;
    }
  | {
      readonly kind: 'move';
      readonly startBeat: number;
      readonly startOctave: number;
      readonly startScaleDegree: number;
      readonly mouseNoteIndex: number;
      readonly sourceData: NoteData[];
      readonly sourceByIndex: Map<number, NoteData>;
      pointerX: number;
      pointerY: number;
    }
  | {
      readonly kind: 'create';
      readonly startBeat: number;
      readonly dragStartX: number;
      createNote: NoteSnapshot;
      pointerX: number;
      pointerY: number;
    }
  | {
      readonly kind: 'resize_right';
      readonly dragStartX: number;
      readonly mouseNoteIndex: number;
      readonly sourceData: NoteData[];
      readonly sourceByIndex: Map<number, NoteData>;
      readonly minTimeAdjust: number;
      pointerX: number;
      pointerY: number;
    }
  | {
      readonly kind: 'resize_left';
      readonly dragStartX: number;
      readonly mouseNoteIndex: number;
      readonly sourceData: NoteData[];
      readonly sourceByIndex: Map<number, NoteData>;
      readonly sourceStart: number;
      readonly minTimeAdjust: number;
      pointerX: number;
      pointerY: number;
    }
  | {
      readonly kind: 'field_edit';
      readonly startBeat: number;
      readonly startOctave: number;
      readonly startScaleDegree: number;
      readonly dragStartY: number;
      readonly affectedFieldIndex: number;
      readonly fieldEditNoteIndices: number[];
      readonly originalFieldValues: number[];
      pointerX: number;
      pointerY: number;
    };

/**
 * Separate controller managing viewport-edge autoscrolling during gestures.
 */
export class PianoRollAutoScroller {
  private interval: ReturnType<typeof setInterval> | null = null;
  private pointer: { clientX: number; clientY: number } | null = null;

  constructor(
    private readonly getBounds: () => {
      viewportRect: DOMRect | null;
      viewportSize: { width: number; height: number };
      scrollPosition: { scrollLeft: number; scrollTop: number };
    },
    private readonly setScroll: (scrollLeft: number, scrollTop: number) => void,
    private readonly onScrollTick?: () => void,
  ) {}

  updatePointer(clientX: number, clientY: number): void {
    this.pointer = { clientX, clientY };
  }

  getPointer(): { clientX: number; clientY: number } | null {
    return this.pointer;
  }

  isScrolling(): boolean {
    return this.interval !== null;
  }

  start(): void {
    if (this.interval) return;
    this.interval = setInterval(() => {
      if (!this.pointer) return;
      const { viewportRect, viewportSize, scrollPosition } = this.getBounds();
      if (!viewportRect) return;

      let dx = 0;
      let dy = 0;
      const relX = this.pointer.clientX - viewportRect.left;
      const relY = this.pointer.clientY - viewportRect.top;

      if (relX < AUTO_SCROLL_MARGIN) dx = -AUTO_SCROLL_SPEED;
      else if (relX > viewportSize.width - AUTO_SCROLL_MARGIN) dx = AUTO_SCROLL_SPEED;
      if (relY < AUTO_SCROLL_MARGIN) dy = -AUTO_SCROLL_SPEED;
      else if (relY > viewportSize.height - AUTO_SCROLL_MARGIN) dy = AUTO_SCROLL_SPEED;

      if (dx !== 0 || dy !== 0) {
        this.setScroll(scrollPosition.scrollLeft + dx, scrollPosition.scrollTop + dy);
        this.onScrollTick?.();
      }
    }, 50);
  }

  stop(): void {
    if (this.interval) {
      clearInterval(this.interval);
      this.interval = null;
    }
  }

  dispose(): void {
    this.stop();
    this.pointer = null;
  }
}

export class NoteCanvasMouseListener {
  private callbacks: NoteCanvasListenerCallbacks;
  private state: PianoRollGestureState = { kind: 'idle' };
  private previewNotes: ReadonlyMap<number, NoteSnapshot> | null = null;
  private readonly autoScroller: PianoRollAutoScroller;

  constructor(callbacks: NoteCanvasListenerCallbacks) {
    this.callbacks = callbacks;
    this.autoScroller = new PianoRollAutoScroller(
      () => ({
        viewportRect: this.callbacks.getViewportRect(),
        viewportSize: this.callbacks.getViewportSize(),
        scrollPosition: this.callbacks.getScrollPosition(),
      }),
      (left, top) => this.callbacks.setScrollPosition(left, top),
      () => {
        const ptr = this.autoScroller.getPointer();
        if (ptr) {
          this.updateGestureFromPointer(ptr.clientX, ptr.clientY);
        }
      },
    );
  }

  getDragMode(): DragMode {
    switch (this.state.kind) {
      case 'idle':
        return 'NONE';
      case 'selecting':
        return 'SELECTING';
      case 'move':
        return 'MOVE';
      case 'create':
        return 'CREATE';
      case 'resize_right':
        return 'RESIZE_RIGHT';
      case 'resize_left':
        return 'RESIZE_LEFT';
      case 'field_edit':
        return 'FIELD_EDIT';
    }
  }

  getPreviewNotes(): ReadonlyMap<number, NoteSnapshot> | null {
    return this.previewNotes;
  }

  getMarquee(): { x1: number; y1: number; x2: number; y2: number } | null {
    if (this.state.kind !== 'selecting') return null;
    return {
      x1: Math.min(this.state.startX, this.state.currentX),
      y1: Math.min(this.state.startY, this.state.currentY),
      x2: Math.max(this.state.startX, this.state.currentX),
      y2: Math.max(this.state.startY, this.state.currentY),
    };
  }

  getAutoScroller(): PianoRollAutoScroller {
    return this.autoScroller;
  }

  private isMidi(): boolean {
    return this.callbacks.pchGenerationMethod === GENERATE_MIDI;
  }

  private numDegrees(): number {
    return this.isMidi() ? 12 : this.callbacks.scale.ratios.length || 12;
  }

  private totalRows(): number {
    return this.isMidi() ? MIDI_NOTE_COUNT : OCTAVES * this.numDegrees();
  }

  private beatToX(beat: number): number {
    return beat * this.callbacks.pixelSecond;
  }

  private xToBeat(x: number): number {
    return x / this.callbacks.pixelSecond;
  }

  private pitchToY(octave: number, scaleDegree: number): number {
    if (this.isMidi()) {
      const midiNote = octave * 12 + scaleDegree;
      return (MIDI_NOTE_COUNT - 1 - midiNote) * this.callbacks.noteHeight;
    }
    const nd = this.numDegrees();
    const rowFromTop =
      (OCTAVES - 1 - (octave - (CENTER_OCTAVE - Math.floor(OCTAVES / 2)))) * nd +
      (nd - 1 - scaleDegree);
    return rowFromTop * this.callbacks.noteHeight;
  }

  private yToPitch(y: number): { octave: number; scaleDegree: number } {
    return pianoRollPitchAtY(y, this.callbacks.noteHeight, this.numDegrees(), this.isMidi());
  }

  private hitTestNotes(
    x: number,
    y: number,
  ): { index: number; edge: 'left' | 'right' | 'body' } | null {
    const notes = this.callbacks.notes;
    for (let i = notes.length - 1; i >= 0; i--) {
      const n = notes[i]!;
      const nx = this.beatToX(n.start);
      const nw = Math.max(4, n.duration * this.callbacks.pixelSecond);
      const ny = this.pitchToY(n.octave, n.scaleDegree);
      if (x >= nx && x <= nx + nw && y >= ny && y <= ny + this.callbacks.noteHeight) {
        const fromLeft = x - nx;
        const fromRight = nx + nw - x;
        // Keep a playable body on short notes at low zoom.
        const resizeEdge = Math.min(EDGE, nw / 3);
        if (fromLeft < resizeEdge) return { index: i, edge: 'left' };
        if (fromRight < resizeEdge) return { index: i, edge: 'right' };
        return { index: i, edge: 'body' };
      }
    }
    return null;
  }

  private getSourceData(mouseNoteIndex: number): {
    sourceData: NoteData[];
    sourceByIndex: Map<number, NoteData>;
    sourceStart: number;
    minTimeAdjust: number;
  } {
    const notes = this.callbacks.notes;
    const selected = this.callbacks.selectedIndices;
    const sourceIndices =
      selected.size > 0 && selected.has(mouseNoteIndex) ? [...selected] : [mouseNoteIndex];
    const sourceData: NoteData[] = [];
    const sourceByIndex = new Map<number, NoteData>();
    let sourceStart = Infinity;
    let minTimeAdjust = -Infinity;
    for (const i of sourceIndices) {
      const note = notes[i];
      if (!note) continue;
      const entry: NoteData = {
        noteIndex: i,
        originStart: note.start,
        originDuration: note.duration,
        octave: note.octave,
        scaleDegree: note.scaleDegree,
      };
      sourceData.push(entry);
      sourceByIndex.set(i, entry);
      if (entry.originStart < sourceStart) sourceStart = entry.originStart;
      if (-entry.originDuration > minTimeAdjust) minTimeAdjust = -entry.originDuration;
    }
    return { sourceData, sourceByIndex, sourceStart, minTimeAdjust };
  }

  mousePressed(e: React.MouseEvent | MouseEvent): void {
    const rect = this.callbacks.getCanvasRect();
    if (!rect) return;
    const x = e.clientX - rect.left;
    const y = e.clientY - rect.top;
    const snapBeats = this.callbacks.snapEnabled ? this.callbacks.snapBeats : 0;
    const beat = snapBeatFloor(this.xToBeat(x), snapBeats);
    const { octave, scaleDegree } = this.yToPitch(y);
    this.callbacks.setPasteTarget({ startBeat: beat, octave, scaleDegree });

    if (e.button === 2) {
      // Context menu handles paste, using the target recorded above.
      return;
    }

    if (e.button !== 0) return;

    const hit = this.hitTestNotes(x, y);
    const ctrlOrMeta = e.ctrlKey || e.metaKey;

    if (hit) {
      if (ctrlOrMeta && this.callbacks.selectedFieldDef) {
        if (!this.callbacks.selectedIndices.has(hit.index)) {
          this.callbacks.setSelection(new Set([hit.index]));
        }
        const fdIndex = this.callbacks.fieldDefinitions.findIndex(
          (fd) => fd.fieldName === this.callbacks.selectedFieldDef!.fieldName,
        );
        const selectedForFieldEdit = this.callbacks.selectedIndices.has(hit.index)
          ? [...this.callbacks.selectedIndices]
          : [hit.index];
        const originalFieldValues = selectedForFieldEdit.map((i) => {
          const note = this.callbacks.notes[i]!;
          return note.fieldValues[fdIndex] ?? this.callbacks.selectedFieldDef!.defaultValue;
        });

        this.state = {
          kind: 'field_edit',
          startBeat: beat,
          startOctave: octave,
          startScaleDegree: scaleDegree,
          dragStartY: y,
          affectedFieldIndex: fdIndex,
          fieldEditNoteIndices: selectedForFieldEdit,
          originalFieldValues,
          pointerX: e.clientX,
          pointerY: e.clientY,
        };
        return;
      }

      if (e.shiftKey) {
        if (this.callbacks.selectedIndices.has(hit.index)) {
          this.callbacks.removeFromSelection(hit.index);
        } else {
          this.callbacks.addToSelection(hit.index);
        }
        return;
      }

      const wasSelected = this.callbacks.selectedIndices.has(hit.index);
      if (!wasSelected) this.callbacks.setSelection(new Set([hit.index]));

      const { sourceData, sourceByIndex, sourceStart, minTimeAdjust } = this.getSourceData(
        hit.index,
      );

      if (hit.edge === 'right') {
        this.state = {
          kind: 'resize_right',
          dragStartX: x,
          mouseNoteIndex: hit.index,
          sourceData,
          sourceByIndex,
          minTimeAdjust,
          pointerX: e.clientX,
          pointerY: e.clientY,
        };
      } else if (hit.edge === 'left') {
        this.state = {
          kind: 'resize_left',
          dragStartX: x,
          mouseNoteIndex: hit.index,
          sourceData,
          sourceByIndex,
          sourceStart,
          minTimeAdjust,
          pointerX: e.clientX,
          pointerY: e.clientY,
        };
      } else {
        this.state = {
          kind: 'move',
          startBeat: beat,
          startOctave: octave,
          startScaleDegree: scaleDegree,
          mouseNoteIndex: hit.index,
          sourceData,
          sourceByIndex,
          pointerX: e.clientX,
          pointerY: e.clientY,
        };
        const { notes, audition } = this.callbacks;
        const grabbed = notes[hit.index];
        if (grabbed && audition) {
          // Capture companions from the pre-drag selection and original note intervals.
          const companionIndices = wasSelected
            ? sourceData
                .map(({ noteIndex }) => noteIndex)
                .filter((index) => index !== hit.index && overlapsRollNote(grabbed, notes[index]!))
                .sort((a, b) => a - b)
            : undefined;
          audition.begin('canvas', grabbed, hit.index, companionIndices);
        }
      }
    } else {
      if (ctrlOrMeta) {
        this.callbacks.pasteNotesAt(beat, octave, scaleDegree);
        return;
      }

      if (e.shiftKey) {
        const initialDuration = this.callbacks.snapEnabled
          ? this.callbacks.snapBeats > 0
            ? this.callbacks.snapBeats
            : 1
          : 5 / this.callbacks.pixelSecond;
        const createNote: NoteSnapshot = {
          octave,
          scaleDegree,
          start: beat,
          duration: initialDuration,
          fieldValues: this.callbacks.fieldDefinitions.map((fd) => fd.defaultValue),
        };
        this.state = {
          kind: 'create',
          startBeat: beat,
          dragStartX: x,
          createNote,
          pointerX: e.clientX,
          pointerY: e.clientY,
        };
        this.previewNotes = new Map([[this.callbacks.notes.length, createNote]]);
        this.callbacks.audition?.begin('canvas', createNote);
        this.callbacks.requestRedraw();
        return;
      }

      this.callbacks.clearSelection();
      this.state = {
        kind: 'selecting',
        startX: x,
        startY: y,
        currentX: x,
        currentY: y,
        pointerX: e.clientX,
        pointerY: e.clientY,
      };
      this.callbacks.requestRedraw();
    }
  }

  mouseDragged(e: React.MouseEvent | MouseEvent): void {
    this.updateGestureFromPointer(e.clientX, e.clientY, true);
  }

  private updateGestureFromPointer(clientX: number, clientY: number, physicalMotion = false): void {
    if (this.state.kind === 'idle') return;
    const rect = this.callbacks.getCanvasRect();
    if (!rect) return;
    const pitchMotion = physicalMotion && clientY !== this.state.pointerY;
    const x = clientX - rect.left;
    const y = clientY - rect.top;

    this.autoScroller.updatePointer(clientX, clientY);

    const snapBeats = this.callbacks.snapEnabled ? this.callbacks.snapBeats : 0;
    const beat = snapBeatRound(this.xToBeat(x), snapBeats);
    const { octave, scaleDegree } = this.yToPitch(y);

    switch (this.state.kind) {
      case 'selecting': {
        this.state.currentX = x;
        this.state.currentY = y;
        this.state.pointerX = clientX;
        this.state.pointerY = clientY;
        this.autoScroller.start();
        this.callbacks.requestRedraw();
        break;
      }

      case 'move': {
        this.state.pointerX = clientX;
        this.state.pointerY = clientY;
        const deltaBeat = beat - this.state.startBeat;
        const nd = this.numDegrees();
        const requestedPitchDelta =
          (octave - this.state.startOctave) * nd + scaleDegree - this.state.startScaleDegree;
        const minOctave = this.isMidi() ? 0 : CENTER_OCTAVE - Math.floor(OCTAVES / 2);
        const minPitch = minOctave * nd;
        const maxPitch = minPitch + this.totalRows() - 1;
        let pitchDelta = requestedPitchDelta;
        if (pitchDelta > 0) {
          for (const src of this.state.sourceData) {
            pitchDelta = Math.min(
              pitchDelta,
              Math.max(0, maxPitch - (src.octave * nd + src.scaleDegree)),
            );
          }
        } else if (pitchDelta < 0) {
          for (const src of this.state.sourceData) {
            pitchDelta = Math.max(
              pitchDelta,
              Math.min(0, minPitch - (src.octave * nd + src.scaleDegree)),
            );
          }
        }
        const notes = this.callbacks.notes;
        const selected = this.callbacks.selectedIndices;
        const preview = new Map<number, NoteSnapshot>();
        for (const src of this.state.sourceData) {
          const i = src.noteIndex;
          const note = notes[i];
          if (!note || (!selected.has(i) && i !== this.state.mouseNoteIndex)) continue;
          const pitch = src.octave * nd + src.scaleDegree + pitchDelta;
          preview.set(i, {
            ...note,
            start: src.originStart + deltaBeat,
            octave: Math.floor(pitch / nd),
            scaleDegree: ((pitch % nd) + nd) % nd,
          });
        }
        this.previewNotes = preview;
        if (pitchMotion) {
          const grabbed = preview.get(this.state.mouseNoteIndex);
          if (grabbed) this.callbacks.audition?.replace('canvas', grabbed);
        }
        this.autoScroller.start();
        this.callbacks.requestRedraw();
        break;
      }

      case 'create': {
        this.state.pointerX = clientX;
        this.state.pointerY = clientY;
        const pixelSecond = this.callbacks.pixelSecond;
        const minDuration = this.callbacks.snapEnabled
          ? this.callbacks.snapBeats > 0
            ? this.callbacks.snapBeats
            : 0.0625
          : EDGE / pixelSecond;
        const initialDuration = this.callbacks.snapEnabled
          ? this.callbacks.snapBeats > 0
            ? this.callbacks.snapBeats
            : 1
          : 5 / pixelSecond;
        const originEnd = this.state.startBeat + initialDuration;
        const rawTimeAdjust = (x - this.state.dragStartX) / pixelSecond;
        let duration = Math.max(minDuration, initialDuration + rawTimeAdjust);

        if (this.callbacks.snapEnabled && this.callbacks.snapBeats > 0) {
          const snapValue = this.callbacks.snapBeats;
          const snapEndTime = snapBeatRound(originEnd + rawTimeAdjust, snapValue);
          let newDuration = snapEndTime - this.state.startBeat;
          const rawDuration = initialDuration + rawTimeAdjust;
          duration = newDuration < rawDuration ? newDuration + snapValue : newDuration;
          duration = Math.max(minDuration, duration);
        }

        if (pitchMotion) this.callbacks.audition?.replace('canvas', { octave, scaleDegree });
        this.state.createNote = { ...this.state.createNote, duration };
        this.previewNotes = new Map([[this.callbacks.notes.length, this.state.createNote]]);
        this.callbacks.requestRedraw();
        break;
      }

      case 'resize_right': {
        this.state.pointerX = clientX;
        this.state.pointerY = clientY;
        const pixelSecond = this.callbacks.pixelSecond;
        const minDuration = EDGE / pixelSecond;
        const rawTimeAdjust = (x - this.state.dragStartX) / pixelSecond;
        let timeAdjust = Math.max(rawTimeAdjust, this.state.minTimeAdjust + minDuration);

        if (this.callbacks.snapEnabled && this.callbacks.snapBeats > 0) {
          const snapValue = this.callbacks.snapBeats;
          const src = this.state.sourceByIndex.get(this.state.mouseNoteIndex);
          if (src) {
            const originEnd = src.originStart + src.originDuration;
            const snapEndTime = snapBeatRound(originEnd + timeAdjust, snapValue);
            let newTimeAdjust = snapEndTime - originEnd;
            timeAdjust = newTimeAdjust < timeAdjust ? newTimeAdjust + snapValue : newTimeAdjust;
          }
        }

        const notes = this.callbacks.notes;
        const preview = new Map<number, NoteSnapshot>();
        for (const src of this.state.sourceData) {
          const note = notes[src.noteIndex];
          if (!note) continue;
          preview.set(src.noteIndex, {
            ...note,
            start: src.originStart,
            duration: Math.max(minDuration, src.originDuration + timeAdjust),
          });
        }
        this.previewNotes = preview;
        this.callbacks.requestRedraw();
        break;
      }

      case 'resize_left': {
        this.state.pointerX = clientX;
        this.state.pointerY = clientY;
        const pixelSecond = this.callbacks.pixelSecond;
        const minDuration = EDGE / pixelSecond;
        const rawTimeAdjust = (x - this.state.dragStartX) / pixelSecond;

        let timeAdjust = rawTimeAdjust;
        timeAdjust = Math.max(-this.state.sourceStart, timeAdjust);
        const leftMinTimeAdjust = -this.state.minTimeAdjust - minDuration;
        timeAdjust = Math.min(timeAdjust, leftMinTimeAdjust);

        if (this.callbacks.snapEnabled && this.callbacks.snapBeats > 0) {
          const snapValue = this.callbacks.snapBeats;
          const src = this.state.sourceByIndex.get(this.state.mouseNoteIndex);
          if (src) {
            const snapStartTime = snapBeatRound(src.originStart + timeAdjust, snapValue);
            let newTimeAdjust = snapStartTime - src.originStart;
            timeAdjust =
              newTimeAdjust > leftMinTimeAdjust ? newTimeAdjust - snapValue : newTimeAdjust;
          }
        }

        const notes = this.callbacks.notes;
        const preview = new Map<number, NoteSnapshot>();
        for (const src of this.state.sourceData) {
          const note = notes[src.noteIndex];
          if (!note) continue;
          const originEnd = src.originStart + src.originDuration;
          const start = src.originStart + timeAdjust;
          preview.set(src.noteIndex, {
            ...note,
            start,
            duration: Math.max(minDuration, originEnd - start),
          });
        }
        this.previewNotes = preview;
        this.callbacks.requestRedraw();
        break;
      }

      case 'field_edit': {
        this.state.pointerX = clientX;
        this.state.pointerY = clientY;
        const deltaY = y - this.state.dragStartY;
        const fieldDef = this.callbacks.selectedFieldDef;
        if (!fieldDef || this.state.affectedFieldIndex < 0) break;
        const range = fieldDef.maxValue - fieldDef.minValue;
        if (range <= 0) break;
        const yScale = 200;
        const valueDelta = -(deltaY / yScale) * range;
        const selected = this.state.fieldEditNoteIndices;
        const notes = this.callbacks.notes;
        const fieldIndex = this.state.affectedFieldIndex;
        const preview = new Map<number, NoteSnapshot>();
        for (const [selIdx, i] of selected.entries()) {
          const note = notes[i];
          if (!note) continue;
          const origVal = this.state.originalFieldValues[selIdx]!;
          const newVal = Math.max(
            fieldDef.minValue,
            Math.min(fieldDef.maxValue, origVal + valueDelta),
          );
          const fieldValues = [...note.fieldValues];
          if (fieldIndex < fieldValues.length) {
            fieldValues[fieldIndex] =
              fieldDef.fieldType === 'DISCRETE' ? Math.round(newVal) : newVal;
          }
          preview.set(i, { ...note, fieldValues });
        }
        this.previewNotes = preview;
        this.callbacks.requestRedraw();
        break;
      }
    }
  }

  mouseReleased(_e?: React.MouseEvent | MouseEvent): void {
    this.callbacks.audition?.end('canvas');
    this.autoScroller.stop();
    const state = this.state;

    switch (state.kind) {
      case 'selecting': {
        this.endMarquee();
        break;
      }

      case 'move': {
        if (this.previewNotes) {
          const endData: NoteData[] = [];
          for (const src of state.sourceData) {
            const pn = this.previewNotes.get(src.noteIndex);
            if (pn) {
              endData.push({
                noteIndex: src.noteIndex,
                originStart: pn.start,
                originDuration: pn.duration,
                octave: pn.octave,
                scaleDegree: pn.scaleDegree,
              });
            }
          }
          const hasChange = endData.some((end) => {
            const src = state.sourceByIndex.get(end.noteIndex);
            if (!src) return false;
            return (
              end.originStart !== src.originStart ||
              end.originDuration !== src.originDuration ||
              end.octave !== src.octave ||
              end.scaleDegree !== src.scaleDegree
            );
          });
          if (hasChange) {
            this.callbacks.commitNoteTimeEdit(state.sourceData, endData);
          }
        }
        break;
      }

      case 'create': {
        if (state.createNote) {
          this.callbacks.addNote(
            state.createNote.start,
            state.createNote.scaleDegree,
            state.createNote.octave,
            state.createNote.duration,
          );
        }
        break;
      }

      case 'resize_right':
      case 'resize_left': {
        if (this.previewNotes) {
          const endData: NoteData[] = [];
          for (const src of state.sourceData) {
            const pn = this.previewNotes.get(src.noteIndex);
            if (pn && (pn.start !== src.originStart || pn.duration !== src.originDuration)) {
              endData.push({ ...src, originStart: pn.start, originDuration: pn.duration });
            }
          }
          if (endData.length > 0) {
            this.callbacks.commitNoteTimeEdit(state.sourceData, endData);
          }
        }
        break;
      }

      case 'field_edit': {
        if (this.previewNotes && state.affectedFieldIndex >= 0) {
          const selected = state.fieldEditNoteIndices;
          const endValues = selected.map((i) => {
            const note = this.previewNotes!.get(i);
            return note ? (note.fieldValues[state.affectedFieldIndex] ?? 0) : 0;
          });
          const hasChange = endValues.some((val, idx) => val !== state.originalFieldValues[idx]);
          if (hasChange) {
            this.callbacks.commitFieldEdit(
              selected,
              state.affectedFieldIndex,
              state.originalFieldValues,
              endValues,
            );
          }
        }
        break;
      }

      case 'idle':
        break;
    }

    this.state = { kind: 'idle' };
    this.previewNotes = null;
    this.callbacks.requestRedraw();
  }

  cancel(): void {
    this.callbacks.audition?.end('canvas');
    if (this.state.kind === 'idle') return;
    this.autoScroller.stop();
    this.state = { kind: 'idle' };
    this.previewNotes = null;
    this.callbacks.requestRedraw();
  }

  dispose(): void {
    this.callbacks.audition?.end('canvas');
    this.autoScroller.dispose();
    this.state = { kind: 'idle' };
    this.previewNotes = null;
  }

  private endMarquee(): void {
    const m = this.getMarquee();
    if (!m) return;
    const notes = this.callbacks.notes;
    const selected = new Set<number>();
    for (let i = 0; i < notes.length; i++) {
      const n = notes[i]!;
      const nx = this.beatToX(n.start);
      const nw = n.duration * this.callbacks.pixelSecond;
      const ny = this.pitchToY(n.octave, n.scaleDegree);
      const nh = this.callbacks.noteHeight;
      if (nx + nw >= m.x1 && nx <= m.x2 && ny + nh >= m.y1 && ny <= m.y2) {
        selected.add(i);
      }
    }
    this.callbacks.setSelection(selected);
  }

  getCursor(x: number, y: number): string {
    if (this.state.kind === 'resize_right' || this.state.kind === 'resize_left') {
      return 'ew-resize';
    }
    if (this.state.kind === 'field_edit') {
      return 'ns-resize';
    }
    if (this.state.kind !== 'idle') {
      return 'default';
    }
    const hit = this.hitTestNotes(x, y);
    if (!hit) return 'default';
    if (hit.edge === 'right') return 'ew-resize';
    if (hit.edge === 'left') return 'ew-resize';
    return 'default';
  }

  updateCallbacks(callbacks: NoteCanvasListenerCallbacks): void {
    this.callbacks = callbacks;
  }
}
