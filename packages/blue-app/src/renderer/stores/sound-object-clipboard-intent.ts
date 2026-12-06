import { create } from 'zustand';
import type { LibraryInteractionClipboard } from '../../shared/unified-library';

type ClipboardIntent =
  | { kind: 'score'; generation: number; pending: boolean }
  | { kind: 'library'; generation: number; clipboard: LibraryInteractionClipboard | null };

export const useSoundObjectClipboardIntent = create<{ latest: ClipboardIntent | null }>(() => ({
  latest: null,
}));

let nextGeneration = 0;

export function beginSoundObjectClipboardAction(kind: ClipboardIntent['kind']): number {
  const generation = ++nextGeneration;
  useSoundObjectClipboardIntent.setState({
    latest:
      kind === 'score'
        ? { kind, generation, pending: true }
        : { kind, generation, clipboard: null },
  });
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
  clipboard: LibraryInteractionClipboard | null,
) {
  const { latest } = useSoundObjectClipboardIntent.getState();
  if (latest?.kind === 'library' && latest.generation === generation) {
    useSoundObjectClipboardIntent.setState({ latest: { ...latest, clipboard } });
  }
}
