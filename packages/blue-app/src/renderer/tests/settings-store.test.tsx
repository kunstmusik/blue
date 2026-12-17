import { afterEach, describe, expect, it } from 'vite-plus/test';
import { useSettingsStore } from '../stores/settings-store';

afterEach(() => {
  useSettingsStore.setState(useSettingsStore.getInitialState(), true);
});

describe('Settings store (T066)', () => {
  it('has default enginePath', () => {
    const state = useSettingsStore.getState();
    expect(state.enginePath).toBe('blue-engine');
  });

  it('has default MIDI/OSC fields', () => {
    const state = useSettingsStore.getState();
    expect(state.midiInputDevice).toBe('');
    expect(state.midiOutputDevice).toBe('');
    expect(state.oscInputPort).toBe(0);
    expect(state.oscOutputPort).toBe(0);
    expect(state.oscOutputHost).toBe('localhost');
  });

  it('restores the saved settings after the in-memory values change', async () => {
    const saved = {
      enginePath: '/usr/local/bin/blue-engine',
      windowBounds: { x: 10, y: 20, width: 800, height: 600 },
      midiInputDevice: 'MIDI Device 1',
      midiOutputDevice: 'MIDI Out 1',
      oscInputPort: 8000,
      oscOutputPort: 9000,
      oscOutputHost: '192.168.1.100',
    };
    useSettingsStore.setState(saved);
    const storage = useSettingsStore.persist.getOptions().storage!;
    const persisted = await storage.getItem('blue-settings');
    expect(persisted?.state).toMatchObject(saved);
    useSettingsStore.setState(useSettingsStore.getInitialState(), true);
    await storage.setItem('blue-settings', persisted!);
    await useSettingsStore.persist.rehydrate();
    expect(useSettingsStore.getState()).toMatchObject(saved);
  });

  it('keeps the ten most recent projects in descending recency order', () => {
    const paths = Array.from({ length: 12 }, (_, i) => '/path/file' + i + '.blue');
    for (const path of paths) useSettingsStore.getState().addRecentFile(path);
    expect(useSettingsStore.getState().recentFiles).toEqual(paths.slice(-10).reverse());
  });

  it('addRecentFile adds and deduplicates', () => {
    useSettingsStore.getState().addRecentFile('/a.blue');
    useSettingsStore.getState().addRecentFile('/b.blue');
    useSettingsStore.getState().addRecentFile('/a.blue');
    useSettingsStore.getState().addRecentFile('/export.csd');
    const files = useSettingsStore.getState().recentFiles;
    expect(files[0]).toBe('/a.blue');
    expect(files.filter((f: string) => f === '/a.blue')).toHaveLength(1);
    expect(files).not.toContain('/export.csd');
  });

  it('removes old CSD entries when recent projects are restored', async () => {
    await useSettingsStore.persist.getOptions().storage!.setItem('blue-settings', {
      state: { recentFiles: ['/export.csd', '/project.blue', '/other.CSD'] },
      version: 0,
    });

    await useSettingsStore.persist.rehydrate();

    expect(useSettingsStore.getState().recentFiles).toEqual(['/project.blue']);
  });

  it('removeRecentFile removes the file', () => {
    useSettingsStore.getState().addRecentFile('/b.blue');
    useSettingsStore.getState().addRecentFile('/c.blue');
    useSettingsStore.getState().removeRecentFile('/c.blue');
    expect(useSettingsStore.getState().recentFiles).toEqual(['/b.blue']);
  });
});
