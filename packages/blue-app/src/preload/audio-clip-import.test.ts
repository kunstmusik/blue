import { expect, it, vi } from 'vite-plus/test';
import {
  IMPORT_AUDIO_CLIP_CHANNEL,
  type AudioClipImportIntent,
  type AudioClipImportResult,
} from '../shared/file-manager';

const { invoke, getPathForFile } = vi.hoisted(() => ({ invoke: vi.fn(), getPathForFile: vi.fn() }));
vi.mock('electron', () => ({
  clipboard: { writeText: vi.fn(), readText: vi.fn() },
  contextBridge: { exposeInMainWorld: vi.fn() },
  ipcRenderer: { invoke },
  webUtils: { getPathForFile },
}));

it('keeps the initiating project and bin through each import route and serializes the OS handle', async () => {
  await import('./preload');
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
