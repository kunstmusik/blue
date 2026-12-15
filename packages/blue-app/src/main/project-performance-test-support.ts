import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, vi } from 'vite-plus/test';

import type { BlueData } from '@blue/data';
import { EngineBridge } from './engine-bridge';
import { EngineRuntimeService } from './engine-runtime';
import { ProjectSession } from './project-session';
import { SharedProjectPlayback } from './shared-project-playback';
import { ClipStretchPreparation } from './clip-stretch-preparation';
import { updateProjectAudioLifetime } from './program-settings-store';
const root = fileURLToPath(new URL('../../../../', import.meta.url));
const engine = process.env.BLUE_ENGINE_PATH;
export const skipNative = !engine && process.env.BLUE_REQUIRE_SHARED_PLAYBACK_TESTS !== '1';

export function performanceHost(
  directory: string,
  lifetime: 'alwaysOn' | 'renderOnPlay',
  data: BlueData,
) {
  if (!engine) throw new Error('Set BLUE_ENGINE_PATH');
  const service = new EngineRuntimeService({
    isPackaged: false,
    repoRoot: root,
    resourcesPath: root,
    getSettingsEnginePath: () => engine,
    getCsoundLibraryPath: () => process.env.CSOUND_LIBRARY_PATH ?? '',
  });
  const bridge = new EngineBridge(
    {
      isDestroyed: () => false,
      webContents: { isDestroyed: () => false, send: vi.fn() },
    } as never,
    engine,
    undefined,
    undefined,
    'realtime',
    service,
  );
  const start = vi.spyOn(bridge, 'startSharedPlayback');
  const project = new ProjectSession();
  project.replace(data, join(directory, 'performance.blue'));
  const media = new ClipStretchPreparation({
    executeCsound: (request, hooks) => service.executeCsound(request, hooks),
  });
  updateProjectAudioLifetime(lifetime);
  const shared = new SharedProjectPlayback({
    enabled: () => true,
    readProject: () => project.read(),
    bridge: () => bridge,
    projectDirectory: () => directory,
    engineOptions: () => ['-+rtaudio=null', '-odac', '-d', '-m0'],
    prepareMedia: media,
    notify: () => {},
  });

  return {
    service,
    bridge,
    start,
    project,
    media,
    shared,
    async power() {
      shared.syncProject();
      const result = await shared.command({ ...shared.status().fence!, type: 'audio-on' });
      expect(result, JSON.stringify(shared.status())).toEqual({ ok: true });
    },
    async dispose() {
      try {
        await shared.dispose();
      } finally {
        await bridge.stopEngine(false);
        await media.dispose();
      }
    },
  };
}
