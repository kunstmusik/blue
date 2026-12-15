import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { attachHostGesture, type HostGestureDisposer } from '../../../../../../lib/host-gesture';
import { useHostDocument } from '../../../../../../hooks/use-host-document';
import { containsNode } from '../../../../../../utils/cross-realm-dom';
import type { PianoRollAudition } from './PianoRollAudition';
import type { NoteSnapshot, ScaleSnapshot } from './types';
import {
  pianoRollPitchAtY,
  OCTAVES,
  CENTER_OCTAVE,
  NOTE_NAMES_FULL,
  GENERATE_MIDI,
  MIDI_NOTE_COUNT,
  PITCH_HEADER_WIDTH,
} from './types';

interface PitchHeaderProps {
  notes: NoteSnapshot[];
  selectedIndices: Set<number>;
  scale: ScaleSnapshot;
  noteHeight: number;
  pchGenerationMethod: number;
  audition: PianoRollAudition;
  scrollTop: number;
  revealPitch: (row: number) => void;
}

export default function PitchHeader({
  notes,
  selectedIndices,
  scale,
  noteHeight,
  pchGenerationMethod,
  audition,
  scrollTop,
  revealPitch,
}: PitchHeaderProps): React.ReactElement {
  const isMidi = pchGenerationMethod === GENERATE_MIDI;
  const numDegrees = isMidi ? 12 : scale.ratios.length || 12;
  const minOctave = CENTER_OCTAVE - Math.floor(OCTAVES / 2);
  const totalRows = isMidi ? MIDI_NOTE_COUNT : OCTAVES * numDegrees;
  const totalHeight = totalRows * noteHeight;
  const headerRef = useRef<HTMLDivElement>(null);
  const buttonRefs = useRef(new Map<number, HTMLButtonElement>());
  const hostDocument = useHostDocument();
  const pointer = useRef<{
    id: number;
    host: HTMLButtonElement;
    dispose: HostGestureDisposer;
  } | null>(null);
  const key = useRef<{ name: string; dispose: () => void } | null>(null);
  const [focusedRow, setFocusedRow] = useState<number | null>(null);
  const tabRow = focusedRow ?? Math.min(totalRows - 1, Math.ceil(scrollTop / noteHeight));
  const pitchAtY = (y: number) => pianoRollPitchAtY(y, noteHeight, numDegrees, isMidi);
  const stop = useCallback(() => {
    const capture = pointer.current;
    pointer.current = null;
    const keyboard = key.current;
    key.current = null;
    keyboard?.dispose();
    if (capture) {
      capture.dispose();
      if (capture.host.hasPointerCapture?.(capture.id))
        capture.host.releasePointerCapture(capture.id);
    }
    audition.end('header');
  }, [audition]);

  useEffect(() => stop, [stop, hostDocument]);

  const handlePointerDown = (event: React.PointerEvent<HTMLButtonElement>, row: number) => {
    if (event.button !== 0 || !event.isPrimary) return;
    event.preventDefault();
    event.currentTarget.focus({ preventScroll: true });
    stop();
    if (!audition.begin('header', pitchAtY(row * noteHeight))) return;
    const host = event.currentTarget;
    const id = event.pointerId;
    let previousY = event.clientY;
    const dispose = attachHostGesture({
      host,
      kind: 'pointer',
      pointerId: id,
      onMove: ({ clientY }) => {
        if (clientY === previousY) return;
        previousY = clientY;
        const bounds = headerRef.current?.getBoundingClientRect();
        if (bounds) audition.replace('header', pitchAtY(clientY - bounds.top));
      },
      onTerminal: stop,
    });
    pointer.current = { id, host, dispose };
    try {
      host.setPointerCapture(id);
    } catch {
      // The host window listeners also receive a release outside the key.
    }
  };

  const handleKeyDown = (event: React.KeyboardEvent<HTMLButtonElement>, row: number) => {
    if (event.nativeEvent.isComposing || event.metaKey || event.ctrlKey || event.altKey) return;
    const pressed = event.key;
    if (pressed === ' ' || pressed === 'Enter') {
      event.preventDefault();
      event.stopPropagation();
      if (event.repeat || key.current !== null) return;
      stop();
      if (audition.begin('header', pitchAtY(row * noteHeight))) {
        const host = event.currentTarget.ownerDocument.defaultView;
        const onEscape = (escape: KeyboardEvent) => {
          if (escape.key !== 'Escape' || escape.isComposing) return;
          escape.preventDefault();
          escape.stopImmediatePropagation();
          stop();
        };
        host?.addEventListener('blur', stop);
        host?.addEventListener('keydown', onEscape, true);
        key.current = {
          name: pressed,
          dispose: () => {
            host?.removeEventListener('blur', stop);
            host?.removeEventListener('keydown', onEscape, true);
          },
        };
      }
      return;
    }
    let nextRow: number;
    switch (pressed) {
      case 'ArrowUp':
        nextRow = Math.max(0, row - 1);
        break;
      case 'ArrowDown':
        nextRow = Math.min(totalRows - 1, row + 1);
        break;
      case 'Home':
        nextRow = 0;
        break;
      case 'End':
        nextRow = totalRows - 1;
        break;
      default:
        return;
    }
    event.preventDefault();
    event.stopPropagation();
    revealPitch(nextRow);
    buttonRefs.current.get(nextRow)?.focus({ preventScroll: true });
  };

  const rows = useMemo(() => {
    const result: Array<{ y: number; label: string; isOctave: boolean }> = [];

    if (isMidi) {
      for (let midi = MIDI_NOTE_COUNT - 1; midi >= 0; midi--) {
        const octave = Math.floor(midi / 12);
        const degree = midi % 12;
        const y = (MIDI_NOTE_COUNT - 1 - midi) * noteHeight;
        const isC = degree === 0;
        let label = '';
        if (isC) {
          label = `C${octave}`;
        } else if (noteHeight >= 10) {
          label = NOTE_NAMES_FULL[degree] ?? '';
        }
        result.push({ y, label, isOctave: isC });
      }
    } else {
      for (let oct = minOctave + OCTAVES - 1; oct >= minOctave; oct--) {
        for (let deg = numDegrees - 1; deg >= 0; deg--) {
          const rowFromTop =
            (OCTAVES - 1 - (oct - minOctave)) * numDegrees + (numDegrees - 1 - deg);
          const isOctave = deg === 0;
          let label = '';
          if (isOctave) {
            label = `${oct}.00`;
          } else if (noteHeight >= 10) {
            label = deg < 10 ? `0${deg}` : `${deg}`;
          }
          result.push({ y: rowFromTop * noteHeight, label, isOctave });
        }
      }
    }
    return result;
  }, [isMidi, numDegrees, noteHeight, minOctave]);

  const selectedHighlights = useMemo(() => {
    return [...selectedIndices]
      .map((i) => {
        const n = notes[i];
        if (!n) return null;
        let y: number;
        if (isMidi) {
          const midiNote = n.octave * 12 + n.scaleDegree;
          y = (MIDI_NOTE_COUNT - 1 - midiNote) * noteHeight;
        } else {
          const rowFromTop =
            (OCTAVES - 1 - (n.octave - minOctave)) * numDegrees + (numDegrees - 1 - n.scaleDegree);
          y = rowFromTop * noteHeight;
        }
        return { key: i, y };
      })
      .filter(Boolean);
  }, [selectedIndices, notes, noteHeight, isMidi, numDegrees, minOctave]);

  return (
    <div
      ref={headerRef}
      role="group"
      aria-label="Piano Roll pitch keys"
      className="relative bg-app-surface-strong"
      style={{ width: PITCH_HEADER_WIDTH, height: totalHeight }}
    >
      {rows.map((row, i) => {
        const pitch = pitchAtY(row.y);
        const label = isMidi
          ? `${NOTE_NAMES_FULL[pitch.scaleDegree]} ${pitch.octave}`
          : `${pitch.octave}.${String(pitch.scaleDegree).padStart(2, '0')}`;
        return (
          <button
            key={`ph-${i}`}
            ref={(button) => {
              if (button) buttonRefs.current.set(i, button);
              else buttonRefs.current.delete(i);
            }}
            type="button"
            aria-label={`Audition pitch ${label}`}
            tabIndex={i === tabRow ? 0 : -1}
            data-piano-roll-pitch
            className="absolute left-0 right-0 border-b touch-none focus-visible:outline focus-visible:outline-1 focus-visible:outline-app-focus focus-visible:-outline-offset-1"
            style={{
              top: row.y,
              height: noteHeight,
              borderColor: row.isOctave ? 'rgba(100,150,255,0.25)' : 'rgba(255,255,255,0.06)',
            }}
            onFocus={() => setFocusedRow(i)}
            onBlur={(e) => {
              if (key.current !== null) stop();
              if (!containsNode(headerRef.current, e.relatedTarget)) setFocusedRow(null);
            }}
            onPointerDown={(e) => handlePointerDown(e, i)}
            onLostPointerCapture={(e) => {
              if (e.pointerId === pointer.current?.id) stop();
            }}
            onKeyDown={(e) => handleKeyDown(e, i)}
            onKeyUp={(e) => {
              if (e.key !== key.current?.name) return;
              e.preventDefault();
              e.stopPropagation();
              stop();
            }}
          >
            {row.label && (
              <span
                className="absolute right-1 text-role-subheadline select-none"
                style={{
                  top: Math.max(1, (noteHeight - 10) / 2),
                  color: row.isOctave ? 'rgba(198,226,255,0.9)' : 'rgba(198,226,255,0.45)',
                }}
              >
                {row.label}
              </span>
            )}
          </button>
        );
      })}
      {selectedHighlights.map(
        (h) =>
          h && (
            <div
              key={`hl-${h.key}`}
              className="absolute left-0 pointer-events-none"
              style={{
                top: h.y,
                width: 4,
                height: noteHeight,
                backgroundColor:
                  'color-mix(in srgb, var(--color-app-success) 70%, var(--color-app-clear))',
              }}
            />
          ),
      )}
    </div>
  );
}
