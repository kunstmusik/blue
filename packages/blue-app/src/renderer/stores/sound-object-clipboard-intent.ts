import { create } from 'zustand';
import type { LibraryInteractionClipboard } from '../../shared/unified-library';

type ClipboardIntent =
  | { kind: 'score'; generation: number; pending: boolean }
  | { kind: 'library'; generation: number; clipboard: LibraryInteractionClipboard };

export const useSoundObjectClipboardIntent = create<{ latest: ClipboardIntent | null }>(() => ({
  latest: null,
}));

let nextGeneration = 0;
let latestLibraryGeneration = 0;

export function beginSoundObjectClipboardAction(kind: ClipboardIntent['kind']): number {
  const generation = ++nextGeneration;
  if (kind === 'score') {
    useSoundObjectClipboardIntent.setState({ latest: { kind, generation, pending: true } });
  }
  return generation;
}

export function finishScoreClipboardAction(generation: number) {
  const { latest } = useSoundObjectClipboardIntent.getState();
  if (latest?.kind === 'score' && latest.generation === generation) {
    useSoundObjectClipboardIntent.setState({ latest: { ...latest, pending: false } });
  }
}

export function finishLibraryClipboardAction(
  generation: number,
  clipboard: LibraryInteractionClipboard,
) {
  if (generation < latestLibraryGeneration) return false;
  latestLibraryGeneration = generation;
  const { latest } = useSoundObjectClipboardIntent.getState();
  if (!latest || latest.generation <= generation) {
    useSoundObjectClipboardIntent.setState({ latest: { kind: 'library', generation, clipboard } });
  }
  return true;
}

export function clearPublishedLibraryClipboardIntent(): void {
  if (useSoundObjectClipboardIntent.getState().latest?.kind === 'library') {
    useSoundObjectClipboardIntent.setState({ latest: null });
  }
}

export function clearLibraryClipboardIntent(): void {
  latestLibraryGeneration = ++nextGeneration;
  clearPublishedLibraryClipboardIntent();
}
