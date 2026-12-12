import { describe, it, expect } from 'vite-plus/test';
import {
  compactHistoryRuntimePatches,
  structuralRuntimeInverse,
} from './project-history-runtime-patches';
import { extractPatchRuntimeWork, isDormantClipsCommit } from './project-runtime-reconciliation';
import type { ProjectDocumentPatch } from '../shared/project-editor';
import { validateProjectDocumentPatch } from '../shared/project-editor';
describe('bounded history runtime hints', () => {
  it('preserves dormant Clips replay without hiding ordinary Score or library work', () => {
    const clipsOnly: ProjectDocumentPatch = { clips: { type: 'createScene' } };
    for (const hints of [
      compactHistoryRuntimePatches([clipsOnly]),
      structuralRuntimeInverse([clipsOnly]),
    ]) {
      expect(isDormantClipsCommit(hints)).toBe(true);
      expect(validateProjectDocumentPatch(hints[0]!).valid).toBe(false);
    }
    const mixed = compactHistoryRuntimePatches([clipsOnly, { globalSco: 'i1 0 1' }]);
    expect(isDormantClipsCommit(mixed)).toBe(false);
    expect(extractPatchRuntimeWork(mixed[0]!).restartRequiredOwnerIds).toEqual(['globalSco']);
  });
  it('drops code payloads while preserving exact restart owners', () => {
    const patches = [{ globalOrc: 'large code'.repeat(100000) }];
    const hints = compactHistoryRuntimePatches(patches);
    expect(JSON.stringify(hints).length).toBeLessThan(300);
    expect(extractPatchRuntimeWork(hints[0]!)).toEqual(extractPatchRuntimeWork(patches[0]!));
    expect(validateProjectDocumentPatch(hints[0]!).valid).toBe(false);
  });

  it('retains independent Score and mixer work when a Clip removal is also committed', () => {
    const clipRemoval: ProjectDocumentPatch = {
      clips: {
        type: 'clearCell',
        sceneId: 'scene',
        track: { rootGroupId: 'group', trackId: 'bass', projectSessionId: 3, projectRevision: 4 },
        expected: { kind: 'clip', clipId: 'fill' },
      },
    };
    const mask: ProjectDocumentPatch = {
      mixer: { type: 'updateChannel', channelId: 'master', patch: { muted: true } },
    };
    const removeTrack: ProjectDocumentPatch = {
      score: { type: 'removeLayer', groupId: 'group', layerIndex: 1 },
    };
    expect(isDormantClipsCommit(compactHistoryRuntimePatches([clipRemoval]))).toBe(true);
    for (const hints of [
      compactHistoryRuntimePatches([clipRemoval, mask, removeTrack]),
      structuralRuntimeInverse([clipRemoval, mask, removeTrack]),
    ]) {
      expect(isDormantClipsCommit(hints)).toBe(false);
      expect(hints.flatMap((hint) => extractPatchRuntimeWork(hint).operations)).toContainEqual(
        expect.objectContaining({ kind: 'mixer-gates' }),
      );
    }
  });
  it('keeps latest values forward and earliest values backward per runtime target', () => {
    const patches = [0.2, 0.4, 0.9].map((level) => ({
      mixer: { type: 'updateChannel' as const, channelId: 'Master', patch: { level } },
    }));
    expect(compactHistoryRuntimePatches(patches)).toEqual([patches[2]]);
    expect(compactHistoryRuntimePatches(patches, 'first')).toEqual([patches[0]]);
  });
  it('keeps independent operations from overlapping composite patches', () => {
    const hints = compactHistoryRuntimePatches([
      { mixer: { type: 'updateChannel', channelId: 'Master', patch: { level: 0.2, pan: 0.4 } } },
      { mixer: { type: 'updateChannel', channelId: 'Master', patch: { level: 0.9 } } },
    ]);
    expect(hints.flatMap((hint) => extractPatchRuntimeWork(hint).operations)).toEqual(
      expect.arrayContaining([
        expect.objectContaining({ parameterId: 'level', value: 0.9 }),
        expect.objectContaining({ parameterId: 'pan', value: 0.4 }),
      ]),
    );
  });
  it('drops cosmetic payloads and deduplicates restart-only owners', () => {
    expect(
      compactHistoryRuntimePatches([{ scratchPad: { text: 'large cosmetic content' } }]),
    ).toEqual([]);
    expect(
      compactHistoryRuntimePatches(Array.from({ length: 100 }, () => ({ globalOrc: 'code' }))),
    ).toHaveLength(1);
  });
});
