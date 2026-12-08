import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import * as fs from 'fs';
import * as path from 'path';
import * as os from 'os';
import { BlueData } from '@blue/data';
import {
  loadProgramSettings,
  saveProgramSettings,
  resetPanel,
  syncLegacyRendererSettings,
  clearSettingsCache,
  setSettingsFilePathForTesting,
  updatePlaybackPreferences,
  getProjectAudioLifetimePreference,
  updateProjectAudioLifetimeOverride,
} from './program-settings-store';
import { applyProgramSettingsToNewProject } from './program-settings-application';
import { createDefaultProgramSettings } from '../shared/program-settings';

let tempDir: string;

beforeEach(() => {
  tempDir = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-settings-test-'));
  setSettingsFilePathForTesting(path.join(tempDir, 'program-settings.json'));
  clearSettingsCache();
});

afterEach(() => {
  fs.rmSync(tempDir, { recursive: true, force: true });
  clearSettingsCache();
});

describe('program-settings-store', () => {
  it('creates defaults when no file exists', () => {
    const settings = loadProgramSettings('darwin');
    expect(settings.version).toBe(3);
    expect(settings.general.messageColorsEnabled).toBe(false);
    expect(settings.realtimeRender.audioDriver).toBe('auhal');
  });

  it('persists and reloads settings', () => {
    const settings = loadProgramSettings('darwin');
    settings.general.workDirectory = '/test-dir';
    const result = saveProgramSettings(settings, 'darwin');
    expect(result.ok).toBe(true);

    clearSettingsCache();
    const reloaded = loadProgramSettings('darwin');
    expect(reloaded.general.workDirectory).toBe('/test-dir');
  });

  it('rejects invalid settings', () => {
    const settings = loadProgramSettings('darwin');
    settings.general.directoryTempFileLimit = -1;
    const result = saveProgramSettings(settings, 'darwin');
    expect(result.ok).toBe(false);
    expect(result.validationIssues?.length).toBeGreaterThan(0);
  });

  it('resets a panel to defaults', () => {
    let settings = loadProgramSettings('darwin');
    settings.general.workDirectory = '/changed';
    saveProgramSettings(settings, 'darwin');

    const reset = resetPanel('general', 'darwin');
    expect(reset.general.workDirectory).toBe('');
  });

  it('syncs legacy renderer settings', () => {
    const reset = syncLegacyRendererSettings(
      {
        enginePath: '/my-engine',
        recentFiles: ['/a.blue'],
      },
      'darwin',
    );
    expect(reset.appSpecific.enginePath).toBe('/my-engine');
    expect(reset.appSpecific.recentFiles).toEqual(['/a.blue']);
  });

  it('merges partial saved data with defaults', () => {
    const filePath = path.join(tempDir, 'program-settings.json');
    fs.writeFileSync(filePath, JSON.stringify({ general: { workDirectory: '/partial' } }));
    clearSettingsCache();

    const settings = loadProgramSettings('darwin');
    expect(settings.general.workDirectory).toBe('/partial');
    expect(settings.general.messageColorsEnabled).toBe(false);
    expect(settings.realtimeRender.audioDriver).toBe('auhal');
  });

  it('removes the legacy alpha marquee setting from persisted snapshots', () => {
    const filePath = path.join(tempDir, 'program-settings.json');
    fs.writeFileSync(
      filePath,
      JSON.stringify({
        version: 2,
        general: {
          drawAlphaBackgroundOnMarquee: true,
          messageColorsEnabled: true,
        },
      }),
    );
    clearSettingsCache();

    const settings = loadProgramSettings('darwin');
    expect(Object.hasOwn(settings.general, 'drawAlphaBackgroundOnMarquee')).toBe(false);
    expect(
      JSON.parse(fs.readFileSync(filePath, 'utf8')).general.drawAlphaBackgroundOnMarquee,
    ).toBeUndefined();
  });

  it('migrates a valid legacy OSC input port without treating output placeholders as live settings', () => {
    const filePath = path.join(tempDir, 'program-settings.json');
    fs.writeFileSync(
      filePath,
      JSON.stringify({
        version: 1,
        appSpecific: {
          oscInputPort: 9010,
          oscOutputHost: 'controller.local',
          oscOutputPort: 9020,
        },
      }),
    );
    clearSettingsCache();

    const settings = loadProgramSettings('darwin');
    expect(settings.osc.preferredPort).toBe(9010);
    expect(settings.appSpecific.oscOutputHost).toBe('controller.local');
    expect(settings.appSpecific.oscOutputPort).toBe(9020);
    expect(settings.version).toBe(3);
  });

  it('falls back to defaults when the settings file contains corrupted JSON', () => {
    const filePath = path.join(tempDir, 'program-settings.json');
    fs.writeFileSync(filePath, '{ this is not valid JSON !!!');
    clearSettingsCache();

    const settings = loadProgramSettings('darwin');
    expect(settings.version).toBe(3);
    expect(settings.general.workDirectory).toBe('');
  });

  it('falls back to defaults when the settings file is empty', () => {
    const filePath = path.join(tempDir, 'program-settings.json');
    fs.writeFileSync(filePath, '');
    clearSettingsCache();

    const settings = loadProgramSettings('darwin');
    expect(settings.version).toBe(3);
  });

  it('creates default midiInput preferences when none are saved', () => {
    const settings = loadProgramSettings('darwin');
    expect(settings.midiInput).toEqual({ devices: [] });
  });

  describe('project audio lifetime preferences', () => {
    const firstPath = 'C:\\Projects\\étude.blue';
    const samePath = 'c:/PROJECTS/./ÉTUDE.blue';
    const newPath = 'C:\\Projects\\étude-copy.blue';
    const platform = 'win32';

    it('inherits for old preferences, unsaved projects, and a Save As destination', () => {
      const file = path.join(tempDir, 'program-settings.json');
      fs.writeFileSync(
        file,
        JSON.stringify({ version: 3, general: { messageColorsEnabled: true } }),
      );
      const read = (filePath: string | null) =>
        getProjectAudioLifetimePreference(filePath, platform);
      expect(read(null)).toEqual({
        defaultLifetime: 'renderOnPlay',
        override: null,
        desiredLifetime: 'renderOnPlay',
      });
      expect(updateProjectAudioLifetimeOverride(firstPath, 'alwaysOn', platform).ok).toBe(true);
      expect(read(samePath)).toMatchObject({ override: 'alwaysOn', desiredLifetime: 'alwaysOn' });
      expect(read(newPath)).toMatchObject({ override: null, desiredLifetime: 'renderOnPlay' });
      expect(updateProjectAudioLifetimeOverride(newPath, 'renderOnPlay', platform).ok).toBe(true);
      clearSettingsCache();
      expect(read(firstPath).override).toBe('alwaysOn');
      expect(read(newPath).override).toBe('renderOnPlay');
      expect(read(null).desiredLifetime).toBe('renderOnPlay');
      expect(loadProgramSettings(platform).general.messageColorsEnabled).toBe(true);
    });

    it('merges updates and preserves a newer override against a stale full draft', () => {
      const staleDraft = structuredClone(loadProgramSettings(platform));
      expect(updateProjectAudioLifetimeOverride(firstPath, 'renderOnPlay', platform).ok).toBe(true);
      staleDraft.realtimeRender.projectAudioLifetime = 'alwaysOn';
      expect(saveProgramSettings(staleDraft, platform).ok).toBe(true);
      expect(getProjectAudioLifetimePreference(samePath, platform)).toEqual({
        defaultLifetime: 'alwaysOn',
        override: 'renderOnPlay',
        desiredLifetime: 'renderOnPlay',
      });
      expect(getProjectAudioLifetimePreference(null, platform).desiredLifetime).toBe('alwaysOn');
      expect(updateProjectAudioLifetimeOverride(samePath, null, platform).ok).toBe(true);
      clearSettingsCache();
      expect(getProjectAudioLifetimePreference(firstPath, platform)).toEqual({
        defaultLifetime: 'alwaysOn',
        override: null,
        desiredLifetime: 'alwaysOn',
      });
      expect(loadProgramSettings(platform).appSpecific.projectAudioLifetimeOverrides).toEqual({});
    });

    it('normalizes and diagnoses malformed stored preferences while retaining usable values', () => {
      const file = path.join(tempDir, 'program-settings.json');
      fs.writeFileSync(
        file,
        JSON.stringify({
          version: 3,
          realtimeRender: { projectAudioLifetime: 'Always' },
          appSpecific: {
            projectAudioLifetimeOverrides: {
              [firstPath]: 'alwaysOn',
              [newPath]: true,
              'relative.blue': 'alwaysOn',
            },
          },
        }),
      );
      const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
      try {
        expect(getProjectAudioLifetimePreference(samePath, platform)).toMatchObject({
          defaultLifetime: 'renderOnPlay',
          override: 'alwaysOn',
        });
        expect(getProjectAudioLifetimePreference(newPath, platform).override).toBeNull();
        expect(
          Object.keys(loadProgramSettings(platform).appSpecific.projectAudioLifetimeOverrides),
        ).toHaveLength(1);
        expect(warn).toHaveBeenCalledWith(expect.stringContaining('projectAudioLifetime'));
        expect(warn).toHaveBeenCalledWith(expect.stringContaining('projectAudioLifetimeOverrides'));
      } finally {
        warn.mockRestore();
      }
    });

    it('rejects malformed writes and unsaved overrides without altering the persisted file', () => {
      expect(updateProjectAudioLifetimeOverride(firstPath, 'alwaysOn', platform).ok).toBe(true);
      const file = path.join(tempDir, 'program-settings.json');
      const before = fs.readFileSync(file, 'utf8');
      const malformed = 'Always' as 'alwaysOn';
      expect(updateProjectAudioLifetimeOverride(firstPath, malformed, platform).ok).toBe(false);
      expect(updateProjectAudioLifetimeOverride(null, 'alwaysOn', platform).ok).toBe(false);
      expect(updateProjectAudioLifetimeOverride('relative.blue', 'alwaysOn', platform).ok).toBe(
        false,
      );
      const draft = structuredClone(loadProgramSettings(platform));
      draft.realtimeRender.projectAudioLifetime = malformed;
      expect(saveProgramSettings(draft, platform).ok).toBe(false);
      expect(fs.readFileSync(file, 'utf8')).toBe(before);
    });

    it('preserves disk and effective preferences when a save fails', () => {
      expect(updateProjectAudioLifetimeOverride(firstPath, 'alwaysOn', platform).ok).toBe(true);
      const file = path.join(tempDir, 'program-settings.json');
      const before = fs.readFileSync(file, 'utf8');
      fs.mkdirSync(`${file}.tmp`);
      expect(updateProjectAudioLifetimeOverride(firstPath, 'renderOnPlay', platform).ok).toBe(
        false,
      );
      const draft = structuredClone(loadProgramSettings(platform));
      draft.realtimeRender.projectAudioLifetime = 'alwaysOn';
      expect(saveProgramSettings(draft, platform).ok).toBe(false);
      expect(getProjectAudioLifetimePreference(firstPath, platform).desiredLifetime).toBe(
        'alwaysOn',
      );
      expect(getProjectAudioLifetimePreference(null, platform).desiredLifetime).toBe(
        'renderOnPlay',
      );
      expect(fs.readFileSync(file, 'utf8')).toBe(before);
    });

    it('can read old preferences when their settings file cannot be upgraded', () => {
      const file = path.join(tempDir, 'program-settings.json');
      const before = JSON.stringify({ version: 2, general: { messageColorsEnabled: true } });
      fs.writeFileSync(file, before);
      fs.mkdirSync(`${file}.tmp`);
      const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
      try {
        expect(getProjectAudioLifetimePreference(null, platform).desiredLifetime).toBe(
          'renderOnPlay',
        );
        expect(loadProgramSettings(platform).general.messageColorsEnabled).toBe(true);
        expect(updateProjectAudioLifetimeOverride(firstPath, 'alwaysOn', platform).ok).toBe(false);
        expect(getProjectAudioLifetimePreference(firstPath, platform).desiredLifetime).toBe(
          'renderOnPlay',
        );
        expect(fs.readFileSync(file, 'utf8')).toBe(before);
        expect(warn).toHaveBeenCalledWith(
          expect.stringContaining('normalized program settings'),
          expect.anything(),
        );
      } finally {
        warn.mockRestore();
      }
    });

    it('keeps settings outside project XML when applying defaults to a new project', () => {
      const data = new BlueData();
      const baseline = data.historyCopy();
      const defaults = createDefaultProgramSettings(platform);
      defaults.projectDefaults.defaultLayerGroupType = 'SOUND_OBJECT';
      applyProgramSettingsToNewProject(baseline, defaults);
      expect(updateProjectAudioLifetimeOverride(firstPath, 'renderOnPlay', platform).ok).toBe(true);
      const settings = structuredClone(loadProgramSettings(platform));
      settings.projectDefaults.defaultLayerGroupType = 'SOUND_OBJECT';
      settings.realtimeRender.projectAudioLifetime = 'alwaysOn';
      applyProgramSettingsToNewProject(data, settings);
      expect(data.saveToString()).toBe(baseline.saveToString());
    });
  });

  it('normalizes and dedupes structured midiInput preferences on load', () => {
    const filePath = path.join(tempDir, 'program-settings.json');
    const base = loadProgramSettings('darwin');
    fs.writeFileSync(
      filePath,
      JSON.stringify({
        ...base,
        midiInput: {
          devices: [
            { id: 'a', name: 'A', enabled: true },
            { id: 'a', name: 'A2', enabled: false },
            { id: 'b', name: 'B', enabled: true },
            { id: '', name: 'dropped', enabled: false },
          ],
        },
      }),
    );
    clearSettingsCache();

    const settings = loadProgramSettings('darwin');
    // last valid enabled wins (false for 'a'), dedupe, enabled-first order
    expect(settings.midiInput.devices.map((d) => d.id)).toEqual(['b', 'a']);
    expect(settings.midiInput.devices.find((d) => d.id === 'a')?.enabled).toBe(false);
  });

  it('preserves legacy appSpecific.midiInputDevice and midiOutputDevice values', () => {
    const filePath = path.join(tempDir, 'program-settings.json');
    const base = loadProgramSettings('darwin');
    fs.writeFileSync(
      filePath,
      JSON.stringify({
        ...base,
        appSpecific: {
          ...base.appSpecific,
          midiInputDevice: 'Legacy Keyboard',
          midiOutputDevice: 'Legacy Out',
        },
      }),
    );
    clearSettingsCache();

    const settings = loadProgramSettings('darwin');
    expect(settings.appSpecific.midiInputDevice).toBe('Legacy Keyboard');
    expect(settings.appSpecific.midiOutputDevice).toBe('Legacy Out');
  });

  it('round-trips structured midiInput preferences through save/load', () => {
    const settings = loadProgramSettings('darwin');
    settings.midiInput = {
      devices: [{ id: 'dev-1', name: 'Dev 1', manufacturer: 'M', version: '1', enabled: true }],
    };
    const result = saveProgramSettings(settings, 'darwin');
    expect(result.ok).toBe(true);

    clearSettingsCache();
    const reloaded = loadProgramSettings('darwin');
    expect(reloaded.midiInput.devices).toHaveLength(1);
    expect(reloaded.midiInput.devices[0]).toMatchObject({ id: 'dev-1', enabled: true });
  });

  it('does not modify realtimeRender MIDI options when saving midiInput', () => {
    const settings = loadProgramSettings('darwin');
    const beforeDriver = settings.realtimeRender.midiDriver;
    const beforeInText = settings.realtimeRender.midiInText;
    settings.midiInput = {
      devices: [{ id: 'x', name: 'X', manufacturer: '', version: '', enabled: true }],
    };
    saveProgramSettings(settings, 'darwin');
    clearSettingsCache();

    const reloaded = loadProgramSettings('darwin');
    expect(reloaded.realtimeRender.midiDriver).toBe(beforeDriver);
    expect(reloaded.realtimeRender.midiInText).toBe(beforeInText);
    expect(reloaded.midiInput.devices[0]?.id).toBe('x');
  });
});

describe('program-settings-store appZoomPercent (SPEC 061)', () => {
  it('round-trips a valid appZoomPercent through save/load', () => {
    const settings = loadProgramSettings('darwin');
    settings.appSpecific.appZoomPercent = 170;
    const result = saveProgramSettings(settings, 'darwin');
    expect(result.ok).toBe(true);

    clearSettingsCache();
    const reloaded = loadProgramSettings('darwin');
    expect(reloaded.appSpecific.appZoomPercent).toBe(170);
  });

  it('defaults to 100 when appZoomPercent is missing from the saved file', () => {
    const filePath = path.join(tempDir, 'program-settings.json');
    const base = loadProgramSettings('darwin');
    delete (base.appSpecific as any).appZoomPercent;
    fs.writeFileSync(filePath, JSON.stringify(base));
    clearSettingsCache();

    const reloaded = loadProgramSettings('darwin');
    expect(reloaded.appSpecific.appZoomPercent).toBe(100);
  });

  it('normalizes malformed saved appZoomPercent to 100', () => {
    const filePath = path.join(tempDir, 'program-settings.json');
    const base = loadProgramSettings('darwin');
    const cases: Array<{ value: unknown; label: string }> = [
      { value: '120', label: 'string' },
      { value: null, label: 'null' },
      { value: 49, label: 'below-range' },
      { value: 301, label: 'above-range' },
      { value: 105, label: 'off-step' },
      { value: 100.5, label: 'fractional' },
    ];

    for (const { value, label } of cases) {
      fs.writeFileSync(
        filePath,
        JSON.stringify({
          ...base,
          appSpecific: { ...base.appSpecific, appZoomPercent: value },
        }),
      );
      clearSettingsCache();
      const reloaded = loadProgramSettings('darwin');
      expect(reloaded.appSpecific.appZoomPercent, label).toBe(100);
    }
  });

  it('preserves unrelated app-specific siblings when normalizing appZoomPercent', () => {
    const filePath = path.join(tempDir, 'program-settings.json');
    const base = loadProgramSettings('darwin');
    fs.writeFileSync(
      filePath,
      JSON.stringify({
        ...base,
        appSpecific: {
          ...base.appSpecific,
          enginePath: '/my-engine',
          recentFiles: ['/keep.blue'],
          appZoomPercent: 999,
        },
      }),
    );
    clearSettingsCache();

    const reloaded = loadProgramSettings('darwin');
    expect(reloaded.appSpecific.appZoomPercent).toBe(100);
    expect(reloaded.appSpecific.enginePath).toBe('/my-engine');
    expect(reloaded.appSpecific.recentFiles).toEqual(['/keep.blue']);
  });

  it('does not bump the settings version when seeding appZoomPercent', () => {
    const filePath = path.join(tempDir, 'program-settings.json');
    const base = loadProgramSettings('darwin');
    fs.writeFileSync(filePath, JSON.stringify({ ...base, version: 2 }));
    clearSettingsCache();

    const reloaded = loadProgramSettings('darwin');
    expect(reloaded.version).toBe(3);
  });

  it('rejects a save with an unsupported appZoomPercent via validation', () => {
    const settings = loadProgramSettings('darwin');
    settings.appSpecific.appZoomPercent = 105;
    const result = saveProgramSettings(settings, 'darwin');
    expect(result.ok).toBe(false);
    expect(result.validationIssues?.some((i) => i.path === 'appSpecific.appZoomPercent')).toBe(
      true,
    );
  });
});

describe('updatePlaybackPreferences', () => {
  it('updates only followPlayback', () => {
    const result = updatePlaybackPreferences({ followPlayback: false }, 'darwin');
    expect(result.ok).toBe(true);
    const settings = loadProgramSettings('darwin');
    expect(settings.playback.followPlayback).toBe(false);
    expect(settings.playback.followPlaybackOnStart).toBe(
      createDefaultProgramSettings('darwin').playback.followPlaybackOnStart,
    );
  });

  it('updates only followPlaybackOnStart', () => {
    const result = updatePlaybackPreferences({ followPlaybackOnStart: false }, 'darwin');
    expect(result.ok).toBe(true);
    const settings = loadProgramSettings('darwin');
    expect(settings.playback.followPlaybackOnStart).toBe(false);
    expect(settings.playback.followPlayback).toBe(
      createDefaultProgramSettings('darwin').playback.followPlayback,
    );
  });

  it('updates both followPlayback and followPlaybackOnStart', () => {
    const result = updatePlaybackPreferences(
      { followPlayback: false, followPlaybackOnStart: false },
      'darwin',
    );
    expect(result.ok).toBe(true);
    const settings = loadProgramSettings('darwin');
    expect(settings.playback.followPlayback).toBe(false);
    expect(settings.playback.followPlaybackOnStart).toBe(false);
  });

  it('rejects invalid non-boolean payload', () => {
    const result = updatePlaybackPreferences({ followPlayback: 'yes' as any }, 'darwin');
    expect(result.ok).toBe(false);
  });

  it('rejects empty object payload', () => {
    const result = updatePlaybackPreferences({}, 'darwin');
    expect(result.ok).toBe(false);
  });

  it('rejects missing-field request (null/undefined)', () => {
    const result = updatePlaybackPreferences(null as any, 'darwin');
    expect(result.ok).toBe(false);
    const result2 = updatePlaybackPreferences(undefined as any, 'darwin');
    expect(result2.ok).toBe(false);
  });

  it('preserves unrelated settings', () => {
    let settings = loadProgramSettings('darwin');
    settings.general.workDirectory = '/my/work/dir';
    saveProgramSettings(settings, 'darwin');
    clearSettingsCache();

    updatePlaybackPreferences({ followPlayback: false }, 'darwin');

    settings = loadProgramSettings('darwin');
    expect(settings.general.workDirectory).toBe('/my/work/dir');
  });

  it('preserves existing unrelated fields when a previous save failed', () => {
    let settings = loadProgramSettings('darwin');
    settings.general.workDirectory = '/my/valid/dir';
    saveProgramSettings(settings, 'darwin');
    clearSettingsCache();

    settings = loadProgramSettings('darwin');
    settings.general.directoryTempFileLimit = -1;
    saveProgramSettings(settings, 'darwin');
    clearSettingsCache();

    updatePlaybackPreferences({ followPlayback: false }, 'darwin');

    settings = loadProgramSettings('darwin');
    expect(settings.general.workDirectory).toBe('/my/valid/dir');
  });

  it('persists and reloads general.csoundManualUrl', () => {
    let settings = loadProgramSettings('darwin');
    expect(settings.general.csoundManualUrl).toBe('https://csound.com/manual');

    settings.general.csoundManualUrl = 'file:///opt/csound/manual';
    const result = saveProgramSettings(settings, 'darwin');
    expect(result.ok).toBe(true);

    clearSettingsCache();
    const reloaded = loadProgramSettings('darwin');
    expect(reloaded.general.csoundManualUrl).toBe('file:///opt/csound/manual');
  });

  it('rejects invalid csoundManualUrl and preserves last valid snapshot on disk and in cache', () => {
    let settings = loadProgramSettings('darwin');
    settings.general.csoundManualUrl = 'https://valid.csound.org/manual';
    saveProgramSettings(settings, 'darwin');

    const invalidRoots = [
      'http://insecure.url',
      'file:relative/manual',
      'https:example.com/manual',
      'FILE:relative/manual',
      'HTTPS:example.com/manual',
      'https://example.com/%ZZ',
      'https://csound.com/\uD800',
    ];

    for (const invalidRoot of invalidRoots) {
      settings.general.csoundManualUrl = invalidRoot;
      const result = saveProgramSettings(settings, 'darwin');
      expect(result.ok, `Expected rejection for: ${invalidRoot}`).toBe(false);
      expect(
        result.validationIssues?.some((issue) => issue.path === 'general.csoundManualUrl'),
      ).toBe(true);

      clearSettingsCache();
      const reloaded = loadProgramSettings('darwin');
      expect(reloaded.general.csoundManualUrl).toBe('https://valid.csound.org/manual');
    }
  });

  it('persists valid file URLs with encoded spaces and platform formats', () => {
    let settings = loadProgramSettings('darwin');
    settings.general.csoundManualUrl = 'file:///opt/my%20csound%20manual';
    const result = saveProgramSettings(settings, 'darwin');
    expect(result.ok).toBe(true);

    clearSettingsCache();
    const reloaded = loadProgramSettings('darwin');
    expect(reloaded.general.csoundManualUrl).toBe('file:///opt/my%20csound%20manual');
  });

  it('resetting the general panel restores default csoundManualUrl', () => {
    let settings = loadProgramSettings('darwin');
    settings.general.csoundManualUrl = 'file:///my/custom/manual';
    saveProgramSettings(settings, 'darwin');

    const reset = resetPanel('general', 'darwin');
    expect(reset.general.csoundManualUrl).toBe('https://csound.com/manual');

    clearSettingsCache();
    const reloaded = loadProgramSettings('darwin');
    expect(reloaded.general.csoundManualUrl).toBe('https://csound.com/manual');
  });

  describe('MCP server preferences', () => {
    const MCP_DEFAULTS = { enabled: false, preferredPort: 8765, accessMode: 'read-only' };
    const MCP_EXPLICIT = { enabled: true, preferredPort: 9000, accessMode: 'read-write' } as const;

    function writeSettingsFile(value: unknown): string {
      const filePath = path.join(tempDir, 'program-settings.json');
      fs.writeFileSync(filePath, JSON.stringify(value));
      clearSettingsCache();
      return filePath;
    }

    it('starts disabled and read-only on the default port when no file exists', () => {
      expect(loadProgramSettings('darwin').mcp).toEqual(MCP_DEFAULTS);
    });

    it('gives settings saved before MCP existed the safe defaults', () => {
      writeSettingsFile({ version: 3, osc: { preferredPort: 9010 } });

      expect(loadProgramSettings('darwin').mcp).toEqual(MCP_DEFAULTS);
    });

    it('persists and reloads explicit preferences', () => {
      const settings = loadProgramSettings('darwin');
      settings.mcp = MCP_EXPLICIT;
      expect(saveProgramSettings(settings, 'darwin').ok).toBe(true);

      clearSettingsCache();
      expect(loadProgramSettings('darwin').mcp).toEqual(MCP_EXPLICIT);
    });

    it('fails closed on invalid persisted enablement, mode, and port', () => {
      const cases: [Record<string, unknown>, Record<string, unknown>][] = [
        [
          { enabled: 'true', preferredPort: 9000, accessMode: 'read-write' },
          { enabled: false, preferredPort: 9000, accessMode: 'read-write' },
        ],
        [
          { enabled: 1, preferredPort: 9000 },
          { enabled: false, preferredPort: 9000, accessMode: 'read-only' },
        ],
        [
          { enabled: true, preferredPort: 80 },
          { enabled: true, preferredPort: 8765, accessMode: 'read-only' },
        ],
        [
          { enabled: true, preferredPort: 70000 },
          { enabled: true, preferredPort: 8765, accessMode: 'read-only' },
        ],
        [
          { enabled: true, preferredPort: 8765.5 },
          { enabled: true, preferredPort: 8765, accessMode: 'read-only' },
        ],
        [
          { enabled: true, preferredPort: '9000' },
          { enabled: true, preferredPort: 8765, accessMode: 'read-only' },
        ],
        [
          { enabled: true, preferredPort: 9000, accessMode: 'write' },
          { enabled: true, preferredPort: 9000, accessMode: 'read-only' },
        ],
        [
          { enabled: true, preferredPort: 9000, accessMode: 'READ-WRITE' },
          { enabled: true, preferredPort: 9000, accessMode: 'read-only' },
        ],
      ];

      for (const [persisted, expected] of cases) {
        writeSettingsFile({ mcp: persisted });
        expect(loadProgramSettings('darwin').mcp, JSON.stringify(persisted)).toEqual(expected);
      }
    });

    it('rejects invalid renderer payloads without changing the file', () => {
      const settings = loadProgramSettings('darwin');
      settings.mcp = MCP_EXPLICIT;
      saveProgramSettings(settings, 'darwin');
      const filePath = path.join(tempDir, 'program-settings.json');
      const before = fs.readFileSync(filePath, 'utf8');

      const cases: [unknown, string][] = [
        [{ enabled: 'yes', preferredPort: 9000, accessMode: 'read-write' }, 'mcp.enabled'],
        [{ enabled: true, preferredPort: 80, accessMode: 'read-write' }, 'mcp.preferredPort'],
        [{ enabled: true, preferredPort: 9000, accessMode: 'write' }, 'mcp.accessMode'],
      ];

      for (const [mcp, expectedPath] of cases) {
        const result = saveProgramSettings({ ...settings, mcp } as typeof settings, 'darwin');
        expect(result.ok).toBe(false);
        expect(result.validationIssues?.map((issue) => issue.path)).toContain(expectedPath);
        expect(fs.readFileSync(filePath, 'utf8')).toBe(before);
      }
    });

    it('keeps MCP preferences through narrow partial saves', () => {
      const settings = loadProgramSettings('darwin');
      settings.mcp = MCP_EXPLICIT;
      saveProgramSettings(settings, 'darwin');

      updatePlaybackPreferences({ followPlayback: false }, 'darwin');
      syncLegacyRendererSettings({ recentFiles: ['/a.blue'] }, 'darwin');
      clearSettingsCache();

      expect(loadProgramSettings('darwin').mcp).toEqual(MCP_EXPLICIT);
    });

    it('resets the MCP panel to disabled and read-only', () => {
      const settings = loadProgramSettings('darwin');
      settings.mcp = MCP_EXPLICIT;
      saveProgramSettings(settings, 'darwin');

      expect(resetPanel('mcp', 'darwin').mcp).toEqual(MCP_DEFAULTS);
    });

    it('keeps credential material out of ordinary settings reads and writes', () => {
      const filePath = writeSettingsFile({
        mcp: {
          enabled: true,
          preferredPort: 9000,
          accessMode: 'read-only',
          credential: 'f'.repeat(64),
          token: 'not-a-preference',
        },
      });

      const settings = loadProgramSettings('darwin');
      expect(Object.keys(settings.mcp).sort()).toEqual(['accessMode', 'enabled', 'preferredPort']);
      expect(JSON.stringify(settings)).not.toContain('not-a-preference');
      expect(settings.mcp).toEqual({ enabled: true, preferredPort: 9000, accessMode: 'read-only' });

      settings.general.workDirectory = '/changed';
      saveProgramSettings(settings, 'darwin');
      expect(fs.readFileSync(filePath, 'utf8')).not.toContain('not-a-preference');
    });

    it('never copies MCP preferences into a new project', () => {
      const settings = createDefaultProgramSettings('darwin');
      settings.mcp = MCP_EXPLICIT;
      const data = new BlueData();

      applyProgramSettingsToNewProject(data, settings);

      const xml = data.saveToString();
      expect(xml).not.toContain('9000');
      expect(xml).not.toContain('accessMode');
      expect(xml).not.toContain('read-write');
    });
  });
});
