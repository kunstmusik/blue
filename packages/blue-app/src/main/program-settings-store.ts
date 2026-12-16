import * as fs from 'fs';
import * as path from 'path';
import { app } from 'electron';
import {
  type ProgramSettingsSnapshot,
  type ProgramSettingsPanelId,
  type ProgramSettingsSaveResult,
  type ProjectAudioLifetime,
  type PlaybackPreferencePatch,
  isProjectAudioLifetime,
  isValidPlaybackPreferencePatch,
  validateProgramSettings,
  resetProgramSettingsPanel,
  mergeWithDefaults,
  PROGRAM_SETTINGS_VERSION,
} from '../shared/program-settings';

type StoredProgramSettings = Partial<ProgramSettingsSnapshot> & {
  appSpecific?: LegacyAppSettings;
};
type LegacyAppSettings = ProgramSettingsSnapshot['appSpecific'] & {
  projectAudioLifetimeOverrides?: unknown;
};

let cachedSettings: ProgramSettingsSnapshot | null = null;
let settingsFilePath: string | null = null;

export function getSettingsFilePath(): string {
  if (!settingsFilePath) {
    settingsFilePath = path.join(app.getPath('userData'), 'program-settings.json');
  }
  return settingsFilePath;
}

export function setSettingsFilePathForTesting(filePath: string): void {
  settingsFilePath = filePath;
}

export function clearSettingsCache(): void {
  cachedSettings = null;
}

function readFromFile(filePath: string): StoredProgramSettings | null {
  try {
    if (!fs.existsSync(filePath)) {
      return null;
    }
    const raw = fs.readFileSync(filePath, 'utf-8');
    return JSON.parse(raw) as StoredProgramSettings;
  } catch {
    return null;
  }
}

function writeToFile(filePath: string, snapshot: ProgramSettingsSnapshot): void {
  const dir = path.dirname(filePath);
  if (!fs.existsSync(dir)) {
    fs.mkdirSync(dir, { recursive: true });
  }
  const tmpPath = filePath + '.tmp';
  fs.writeFileSync(tmpPath, JSON.stringify(snapshot, null, 2), 'utf-8');
  fs.renameSync(tmpPath, filePath);
}

export function loadProgramSettings(platform: string = process.platform): ProgramSettingsSnapshot {
  if (cachedSettings) {
    return cachedSettings;
  }

  const filePath = getSettingsFilePath();
  const saved = readFromFile(filePath);
  const containsRemovedAudioOverrides =
    saved?.appSpecific && Object.hasOwn(saved.appSpecific, 'projectAudioLifetimeOverrides');
  if (containsRemovedAudioOverrides) delete saved.appSpecific?.projectAudioLifetimeOverrides;
  const merged = mergeWithDefaults(saved ?? {}, platform);
  const savedLifetime = saved?.realtimeRender?.projectAudioLifetime;
  if (savedLifetime !== undefined && !isProjectAudioLifetime(savedLifetime)) {
    console.warn('Ignoring malformed realtimeRender.projectAudioLifetime setting.');
  }
  const containsRemovedAlphaMarqueeSetting = Boolean(
    saved?.general &&
    Object.prototype.hasOwnProperty.call(saved.general, 'drawAlphaBackgroundOnMarquee'),
  );

  if (
    saved &&
    (saved.version !== PROGRAM_SETTINGS_VERSION ||
      containsRemovedAlphaMarqueeSetting ||
      containsRemovedAudioOverrides)
  ) {
    merged.version = PROGRAM_SETTINGS_VERSION;
    try {
      writeToFile(filePath, merged);
    } catch (error) {
      console.warn('Unable to persist normalized program settings.', error);
    }
  }

  cachedSettings = merged;
  return cachedSettings;
}

export function saveProgramSettings(snapshot: ProgramSettingsSnapshot): ProgramSettingsSaveResult {
  const issues = validateProgramSettings(snapshot);
  return persistSettings(snapshot, issues);
}

function persistSettings(
  snapshot: ProgramSettingsSnapshot,
  issues: ReturnType<typeof validateProgramSettings>,
): ProgramSettingsSaveResult {
  const errors = issues.filter((i) => i.severity === 'error');
  if (errors.length > 0) {
    return { ok: false, validationIssues: issues };
  }

  const appSpecific: LegacyAppSettings = { ...snapshot.appSpecific };
  delete appSpecific.projectAudioLifetimeOverrides;
  const toSave: ProgramSettingsSnapshot = {
    ...snapshot,
    appSpecific,
    version: PROGRAM_SETTINGS_VERSION,
    lastSavedAt: new Date().toISOString(),
  };

  const filePath = getSettingsFilePath();
  try {
    writeToFile(filePath, toSave);
  } catch (error) {
    return {
      ok: false,
      validationIssues: [
        {
          path: 'programSettings',
          message: `Unable to save program settings: ${error instanceof Error ? error.message : String(error)}`,
          severity: 'error',
        },
      ],
    };
  }
  cachedSettings = toSave;

  return { ok: true, snapshot: toSave, validationIssues: issues.length > 0 ? issues : undefined };
}

/** Updates the global lifetime without overwriting unrelated settings. */
export function updateProjectAudioLifetime(
  lifetime: ProjectAudioLifetime,
  platform: string = process.platform,
): ProgramSettingsSaveResult {
  const current = loadProgramSettings(platform);
  const next = {
    ...current,
    realtimeRender: { ...current.realtimeRender, projectAudioLifetime: lifetime },
  };
  // A toolbar choice owns only the lifetime. Keep full validation for the Settings editor.
  if (!isProjectAudioLifetime(lifetime)) return saveProgramSettings(next);
  return persistSettings(next, []);
}

export function resetPanel(
  panel: ProgramSettingsPanelId,
  platform: string = process.platform,
): ProgramSettingsSnapshot {
  const current = loadProgramSettings(platform);
  const reset = resetProgramSettingsPanel(current, panel, platform);
  const result = saveProgramSettings(reset);
  if (!result.ok || !result.snapshot) {
    throw new Error('Failed to save reset settings');
  }
  return result.snapshot;
}

export function syncLegacyRendererSettings(
  legacy: {
    enginePath?: string;
    recentFiles?: string[];
    windowBounds?: { x: number; y: number; width: number; height: number } | null;
    midiInputDevice?: string;
    midiOutputDevice?: string;
    oscInputPort?: number;
    oscOutputHost?: string;
    oscOutputPort?: number;
  },
  platform: string = process.platform,
): ProgramSettingsSnapshot {
  const current = loadProgramSettings(platform);

  current.appSpecific = {
    ...current.appSpecific,
    ...legacy,
  };

  const result = saveProgramSettings(current);
  if (!result.ok || !result.snapshot) {
    throw new Error('Failed to sync legacy settings');
  }
  return result.snapshot;
}

/**
 * Atomically merge a narrow playback-preference patch into the current
 * settings. Only `followPlayback` and `followPlaybackOnStart` are accepted.
 * Invalid payloads are rejected without changing the settings file.
 */
export function updatePlaybackPreferences(
  patch: PlaybackPreferencePatch,
  platform: string = process.platform,
): ProgramSettingsSaveResult {
  if (!isValidPlaybackPreferencePatch(patch)) {
    return {
      ok: false,
      validationIssues: [
        {
          path: 'playback',
          message:
            'Playback preference patch must contain at least one boolean field (followPlayback, followPlaybackOnStart)',
          severity: 'error',
        },
      ],
    };
  }

  const current = loadProgramSettings(platform);
  const merged: ProgramSettingsSnapshot = {
    ...current,
    playback: {
      ...current.playback,
      ...(patch.followPlayback !== undefined ? { followPlayback: patch.followPlayback } : {}),
      ...(patch.followPlaybackOnStart !== undefined
        ? { followPlaybackOnStart: patch.followPlaybackOnStart }
        : {}),
    },
  };

  return saveProgramSettings(merged);
}
