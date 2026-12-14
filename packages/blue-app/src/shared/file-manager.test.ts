import { describe, expect, it } from 'vite-plus/test';
import {
  BLUE_FILE_MANAGER_DRAG_MIME,
  CSOUND_AUDIO_SOURCE_EXTENSIONS,
  getFileManagerActionState,
  isCsoundAudioSourcePath,
  isCommitAudioFileDropRequest,
  isAudioClipImportRequest,
  normalizeFileManagerFavorites,
  normalizeFileManagerRootLabels,
  parseFileManagerDragPayload,
  serializeFileManagerDragPayload,
} from './file-manager';

describe('file-manager shared contract', () => {
  it('checks the bin identity, expected occupant and one serializable file source', () => {
    const target = {
      documentId: 'project-doc',
      sceneId: 'verse',
      track: {
        rootGroupId: 'band',
        trackId: 'lead',
        projectSessionId: 1,
        projectRevision: 4,
      },
      expected: { kind: 'clip', clipId: 'previous' },
    };
    expect(isAudioClipImportRequest({ ...target, source: { kind: 'picker' } })).toBe(true);
    for (const kind of ['file-manager', 'external-os']) {
      expect(isAudioClipImportRequest({ ...target, source: { kind, path: '/audio.wav' } })).toBe(
        true,
      );
    }
    for (const source of [
      { kind: 'picker', path: '/forged.wav' },
      { kind: 'file-manager', path: ['/one.wav', '/two.wav'] },
      { kind: 'external-os', path: '/malformed\0.wav' },
      { kind: 'external-os', files: [] },
    ]) {
      expect(isAudioClipImportRequest({ ...target, source })).toBe(false);
    }
    const source = { kind: 'picker' };
    expect(
      isAudioClipImportRequest({
        ...target,
        track: { ...target.track, projectRevision: -1 },
        source,
      }),
    ).toBe(false);
    expect(isAudioClipImportRequest({ ...target, expected: { kind: 'clip' }, source })).toBe(false);
    expect(
      isAudioClipImportRequest({ ...target, expected: { kind: 'stop', clipId: 'forged' }, source }),
    ).toBe(false);
  });

  describe('context action eligibility matrix', () => {
    it('regular files expose no File Manager actions', () => {
      expect(getFileManagerActionState({ nodeKind: 'file', rootKind: null })).toEqual({
        refreshFolder: false,
        addToFavorites: false,
        removeFromFavorites: false,
      });
    });

    it('static roots expose Refresh Folder only', () => {
      expect(getFileManagerActionState({ nodeKind: 'directory', rootKind: 'static' })).toEqual({
        refreshFolder: true,
        addToFavorites: false,
        removeFromFavorites: false,
      });
    });

    it('favorite roots expose Refresh Folder and Remove from Favorites', () => {
      expect(getFileManagerActionState({ nodeKind: 'directory', rootKind: 'favorite' })).toEqual({
        refreshFolder: true,
        addToFavorites: false,
        removeFromFavorites: true,
      });
    });

    it('ordinary directories expose Refresh Folder and Add to Favorites', () => {
      expect(getFileManagerActionState({ nodeKind: 'directory', rootKind: null })).toEqual({
        refreshFolder: true,
        addToFavorites: true,
        removeFromFavorites: false,
      });
    });
  });

  describe('favorite settings normalization', () => {
    it('missing and non-array values become empty lists', () => {
      expect(normalizeFileManagerFavorites(undefined)).toEqual([]);
      expect(normalizeFileManagerFavorites(null)).toEqual([]);
      expect(normalizeFileManagerFavorites('nope')).toEqual([]);
    });

    it('discards non-string and blank entries and exact duplicates', () => {
      expect(
        normalizeFileManagerFavorites([
          '/Users/a/music',
          42,
          null,
          '   ',
          '/Users/a/music',
          '/Users/a/samples',
        ]),
      ).toEqual(['/Users/a/music', '/Users/a/samples']);
    });
  });

  describe('root labels normalization', () => {
    it('missing and non-object values become empty maps', () => {
      expect(normalizeFileManagerRootLabels(undefined)).toEqual({});
      expect(normalizeFileManagerRootLabels(null)).toEqual({});
      expect(normalizeFileManagerRootLabels('nope')).toEqual({});
      expect(normalizeFileManagerRootLabels([1, 2, 3])).toEqual({});
    });

    it('discards non-string and blank keys and values', () => {
      expect(
        normalizeFileManagerRootLabels({
          '/Users/a': 'Home Folder',
          '/': '   ',
          '   ': 'Root Folder',
          '/Volumes/media': 123,
          '/Volumes/backup': 'Backup Drive',
        }),
      ).toEqual({
        '/Users/a': 'Home Folder',
        '/Volumes/backup': 'Backup Drive',
      });
    });
  });

  describe('drag payload', () => {
    it('round-trips a versioned regular-file payload', () => {
      const payload = {
        version: 1 as const,
        kind: 'file' as const,
        path: '/tmp/a.wav',
        name: 'a.wav',
      };
      expect(parseFileManagerDragPayload(serializeFileManagerDragPayload(payload))).toEqual(
        payload,
      );
    });

    it('rejects malformed payloads', () => {
      expect(parseFileManagerDragPayload(null)).toBeNull();
      expect(parseFileManagerDragPayload('not json')).toBeNull();
      expect(
        parseFileManagerDragPayload(
          JSON.stringify({ version: 2, kind: 'file', path: '/a', name: 'a' }),
        ),
      ).toBeNull();
      expect(
        parseFileManagerDragPayload(
          JSON.stringify({ version: 1, kind: 'directory', path: '/a', name: 'a' }),
        ),
      ).toBeNull();
      expect(
        parseFileManagerDragPayload(
          JSON.stringify({ version: 1, kind: 'file', path: '', name: 'a' }),
        ),
      ).toBeNull();
    });

    it('uses the documented custom MIME type', () => {
      expect(BLUE_FILE_MANAGER_DRAG_MIME).toBe('application/x-blue-file-manager-file');
    });
  });

  describe('Csound audio-source allowlist', () => {
    it('accepts core Java extensions plus capability-derived formats', () => {
      for (const name of ['a.wav', 'b.AIFF', 'c.aif', 'd.flac', 'e.ogg', 'f.mp3', 'g.WAVE']) {
        expect(isCsoundAudioSourcePath(name)).toBe(true);
      }
    });

    it('rejects browser-only and headerless formats', () => {
      for (const name of ['a.m4a', 'b.mp4', 'c.webm', 'd.opus', 'e.raw']) {
        expect(isCsoundAudioSourcePath(name)).toBe(false);
      }
    });

    it('matches the final suffix only', () => {
      expect(isCsoundAudioSourcePath('take.WAV.backup')).toBe(false);
      expect(isCsoundAudioSourcePath('archive.tar.wav')).toBe(true);
    });

    it('never matches bare dotfiles or extensionless names', () => {
      expect(isCsoundAudioSourcePath('.wav')).toBe(false);
      expect(isCsoundAudioSourcePath('noext')).toBe(false);
      expect(isCsoundAudioSourcePath('trailing.')).toBe(false);
    });

    it('keeps the documented extension list', () => {
      expect(CSOUND_AUDIO_SOURCE_EXTENSIONS).toHaveLength(24);
    });
  });

  it('validates one serializable Score audio drop and its Track target', () => {
    const request = {
      sourceKind: 'external-os',
      sourcePath: '/audio.wav',
      startBeats: 4,
      track: {
        rootGroupId: 'band',
        trackId: 'lead',
        projectSessionId: 1,
        projectRevision: 4,
      },
    };
    expect(isCommitAudioFileDropRequest(request)).toBe(true);
    expect(isCommitAudioFileDropRequest({ ...request, sourceKind: 'file-manager' })).toBe(true);
    for (const invalid of [
      { ...request, sourceKind: 'unknown' },
      { ...request, sourcePath: '/audio\0.wav' },
      { ...request, sourcePath: ['/first.wav', '/second.wav'] },
      { ...request, track: null },
      { ...request, track: { ...request.track, projectSessionId: -1 } },
      { ...request, startBeats: '4' },
      { ...request, source: { kind: 'external-os', path: '/other.wav' } },
    ]) {
      expect(isCommitAudioFileDropRequest(invalid)).toBe(false);
    }
  });
});
