import type { Note } from '../sound-objects/note';
import { RUNTIME_SCORE_NUMBER } from '../score/runtime-score-provenance';
import { formatBlueNumber } from '../utilities/number-format';
import type { PreparedLiveNote } from './blue-live-trigger';
// Match Csound realtime event strings: an escaped quote becomes a literal
// quote. Other backslashes, including those in file paths, are passed through.
function readLiveField(text: string | undefined): number | string | undefined {
  const field = text?.trim();
  if (field === undefined) return undefined;
  if (/^"(?:\\.|[^"\\])*"$/.test(field)) return field.slice(1, -1).replaceAll('\\"', '"');
  if (!RUNTIME_SCORE_NUMBER.test(field)) return undefined;
  const number = Number(field);
  return Number.isFinite(number) ? number : undefined;
}

export function prepareLiveNote(
  note: Note,
  liveObjectId: string,
  occurrenceId?: string,
): PreparedLiveNote | string {
  const instrument = readLiveField(note.getPField(1));
  if (
    instrument === undefined ||
    instrument === '' ||
    (typeof instrument === 'number' && (occurrenceId ? Math.abs(instrument) < 1 : instrument < 1))
  )
    return `Live cell ${liveObjectId} requires a named or positive numeric instrument in p1.`;

  const startSeconds = note.getStartTime();
  // Match Note.toScoreText's duration precision so the managed and legacy
  // paths request the same timing, including short or tied events.
  const magnitude = Number(formatBlueNumber(note.getSubjectiveDuration()));
  const durationSeconds = note.isTiedNote() ? -magnitude : magnitude;
  if (!Number.isFinite(startSeconds) || startSeconds < 0 || !Number.isFinite(durationSeconds))
    return `Live cell ${liveObjectId} requires finite timing and a nonnegative p2.`;

  const pfields: (number | string)[] = [];
  for (let index = 4; index <= note.getPCount(); index++) {
    const value = readLiveField(note.getPField(index));
    if (value === undefined)
      return `Live cell ${liveObjectId} requires a number or quoted string in p${index}.`;
    pfields.push(value);
  }
  return {
    liveObjectId,
    instrument,
    startSeconds,
    durationSeconds,
    pfields,
    ...(occurrenceId && { target: { kind: 'self', occurrenceId } }),
  };
}
