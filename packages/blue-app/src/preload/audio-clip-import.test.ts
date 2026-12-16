import { beforeEach, expect, it, vi } from 'vite-plus/test';
import {
  AUDIO_CLIP_DROP_CHANNEL,
  COMMIT_AUDIO_FILE_DROP_CHANNEL,
  IMPORT_AUDIO_CLIP_CHANNEL,
  type AudioClipImportIntent,
  type AudioClipImportResult,
  type CommitAudioFileDropIntent,
  type CommitAudioFileDropResult,
} from '../shared/file-manager';

const { invoke, send, getPathForFile } = vi.hoisted(() => ({
  invoke: vi.fn(),
  send: vi.fn(),
  getPathForFile: vi.fn(),
}));
vi.mock('electron', () => ({
  clipboard: { writeText: vi.fn(), readText: vi.fn() },
  contextBridge: { exposeInMainWorld: vi.fn() },
  ipcRenderer: { invoke, send },
  webUtils: { getPathForFile },
}));

const addEventListener = vi.fn();

beforeEach(async () => {
  vi.resetModules();
  vi.stubGlobal('window', { addEventListener });
  try {
    await import('./preload');
  } finally {
    vi.unstubAllGlobals();
  }
});

it('only grants a single file from a trusted drop and clears the grant on a new drop', () => {
  const listener = addEventListener.mock.calls.find(([name]) => name === 'drop');
  expect(listener?.[2]).toBe(true);
  const drop = listener![1];
  const file = new File(['wave'], 'take.wav');
  drop({ isTrusted: false, dataTransfer: { files: [file] } });
  expect(send).not.toHaveBeenCalled();
  getPathForFile.mockReturnValueOnce('/audio/take.wav');
  drop({ isTrusted: true, dataTransfer: { files: [file] } });
  drop({ isTrusted: true, dataTransfer: { files: [file, file] } });
  expect(send.mock.calls).toEqual([
    [AUDIO_CLIP_DROP_CHANNEL, '/audio/take.wav'],
    [AUDIO_CLIP_DROP_CHANNEL, ''],
  ]);
});

it('keeps the initiating project and bin through each import route and serializes the OS handle', async () => {
  const { contextBridge } = await import('electron');
  const api = vi
    .mocked(contextBridge.exposeInMainWorld)
    .mock.calls.find(([name]) => name === 'blueAPI')![1] as {
    importAudioClip(intent: AudioClipImportIntent): Promise<AudioClipImportResult>;
  };
  const target = {
    documentId: 'project-doc',
    sceneId: 'verse',
    expected: { kind: 'stop' } as const,
    track: { rootGroupId: 'band', trackId: 'lead', projectSessionId: 2, projectRevision: 7 },
  };
  const pick = { ...target, source: { kind: 'picker' as const } };
  invoke.mockResolvedValueOnce({ status: 'cancelled' });
  await expect(api.importAudioClip(pick)).resolves.toEqual({ status: 'cancelled' });
  expect(invoke).toHaveBeenLastCalledWith(IMPORT_AUDIO_CLIP_CHANNEL, pick);
  const reference = { ...target, source: { kind: 'file-manager' as const, path: '/audio.aiff' } };
  invoke.mockResolvedValueOnce({ status: 'stale', message: 'The bin changed.' });
  await expect(api.importAudioClip(reference)).resolves.toEqual({
    status: 'stale',
    message: 'The bin changed.',
  });
  expect(invoke).toHaveBeenLastCalledWith(IMPORT_AUDIO_CLIP_CHANNEL, reference);
  const file = new File(['wave'], 'take.wav');
  getPathForFile.mockReturnValueOnce('/audio/take.wav');
  invoke.mockResolvedValueOnce({
    status: 'created',
    clipId: 'new',
    receipt: { changed: true, revision: 8, sessionId: 2 },
  });
  await expect(
    api.importAudioClip({ ...target, source: { kind: 'external-os', file } }),
  ).resolves.toMatchObject({ status: 'created', clipId: 'new' });
  expect(getPathForFile).toHaveBeenCalledWith(file);
  expect(invoke).toHaveBeenLastCalledWith(IMPORT_AUDIO_CLIP_CHANNEL, {
    ...target,
    source: { kind: 'external-os', path: '/audio/take.wav' },
  });
  invoke.mockClear();
  getPathForFile.mockReturnValueOnce('');
  await expect(
    api.importAudioClip({ ...target, source: { kind: 'external-os', file } }),
  ).resolves.toMatchObject({ status: 'rejected' });
  await expect(api.importAudioClip({ ...pick, sceneId: '' })).resolves.toMatchObject({
    status: 'rejected',
  });
  getPathForFile.mockClear();
  for (const source of [
    { kind: 'external-os', path: '/audio/take.wav' },
    { kind: 'external-os', file, path: '/audio/take.wav' },
    { kind: 'external-os', files: [file, file] },
  ]) {
    await expect(
      api.importAudioClip({ ...target, source } as unknown as AudioClipImportIntent),
    ).resolves.toMatchObject({ status: 'rejected' });
  }
  expect(getPathForFile).not.toHaveBeenCalled();
  expect(invoke).not.toHaveBeenCalled();
});

it('only serializes Score native drop paths from an Electron File', async () => {
  const { contextBridge } = await import('electron');
  const api = vi
    .mocked(contextBridge.exposeInMainWorld)
    .mock.calls.find(([name]) => name === 'blueAPI')![1] as {
    commitAudioFileDrop(intent: CommitAudioFileDropIntent): Promise<CommitAudioFileDropResult>;
  };
  const target = {
    track: { rootGroupId: 'band', trackId: 'lead', projectSessionId: 2, projectRevision: 7 },
    startBeats: 3,
  };
  const file = new File(['wave'], 'take.wav');
  const path = '/audio/take.wav';
  for (const source of [
    { kind: 'external-os', path },
    { kind: 'external-os', file, path },
    { kind: 'external-os', files: [file, file] },
  ]) {
    await expect(
      api.commitAudioFileDrop({ ...target, source } as unknown as CommitAudioFileDropIntent),
    ).resolves.toMatchObject({ status: 'rejected', code: 'untrusted-source' });
  }
  expect(getPathForFile).not.toHaveBeenCalled();
  expect(invoke).not.toHaveBeenCalled();

  getPathForFile.mockReturnValueOnce('');
  await expect(
    api.commitAudioFileDrop({ ...target, source: { kind: 'external-os', file } }),
  ).resolves.toMatchObject({ status: 'rejected', code: 'untrusted-source' });
  expect(invoke).not.toHaveBeenCalled();

  getPathForFile.mockReturnValueOnce(path);
  await api.commitAudioFileDrop({ ...target, source: { kind: 'external-os', file } });
  expect(invoke).toHaveBeenLastCalledWith(COMMIT_AUDIO_FILE_DROP_CHANNEL, {
    ...target,
    sourceKind: 'external-os',
    sourcePath: path,
  });
  await api.commitAudioFileDrop({ ...target, source: { kind: 'file-manager', path } });
  expect(invoke).toHaveBeenLastCalledWith(COMMIT_AUDIO_FILE_DROP_CHANNEL, {
    ...target,
    sourceKind: 'file-manager',
    sourcePath: path,
  });
});
