import { isValidSmpteFormat, resolveSmpteRate } from '@blue/data';
import {
  createDefaultWindowLayoutSettings,
  mergeWindowLayoutSettings,
  type WindowLayoutSettingsSnapshot,
} from './window-layout-settings';
import {
  createDefaultMidiInputPreferences,
  normalizeMidiInputPreferences,
  type MidiInputPreferences,
} from './midi-input';
import {
  createDefaultOscServerPreferences,
  isValidOscPort,
  normalizeOscServerPreferences,
  type OscServerPreferences,
} from './osc-control';
import {
  createDefaultMcpServerPreferences,
  isValidMcpPort,
  normalizeMcpServerPreferences,
  type McpServerPreferences,
} from './mcp-server';
import {
  APP_ZOOM_DEFAULT_PERCENT,
  isSupportedAppZoomPercent,
  normalizeAppZoomPercent,
} from './app-zoom';
import { normalizeFileManagerFavorites, normalizeFileManagerRootLabels } from './file-manager';
import { DEFAULT_CSOUND_MANUAL_URL, validateAndNormalizeCsoundManualRoot } from './csound-manual';

export type ProgramSettingsPanelId =
  | 'general'
  | 'projectDefaults'
  | 'playback'
  | 'utility'
  | 'realtimeRender'
  | 'diskRender'
  | 'midi'
  | 'osc'
  | 'mcp';

export interface GeneralSettingsSnapshot {
  workDirectory: string;
  newUserDefaultsEnabled: boolean;
  messageColorsEnabled: boolean;
  csoundErrorWarningEnabled: boolean;
  directoryTempFileLimit: number;
  csoundManualUrl: string;
}

export type DefaultLayerGroupType = 'TRACK' | 'SOUND_OBJECT';

export interface ProjectDefaultsSettingsSnapshot {
  defaultAuthor: string;
  mixerEnabled: boolean;
  defaultLayerGroupType: DefaultLayerGroupType;
  layerHeightDefault: number;
  defaultUdoStyle: 'CLASSIC' | 'MODERN';
  defaultPrimaryTimeBase: string;
  defaultSecondaryRulerEnabled: boolean;
  defaultSecondaryTimeBase: string;
  defaultSnapEnabled: boolean;
  defaultSnapValue: string;
  defaultSmpteFrameRate: number;
  defaultSmpteDropFrame: boolean;
}

export interface PlaybackSettingsSnapshot {
  playbackFps: number;
  playbackLatencyCorrection: number;
  followPlayback: boolean;
  followPlaybackOnStart: boolean;
}

export interface UtilitySettingsSnapshot {
  csoundExecutable: string;
  freezeFlags: string;
  /**
   * Maximum concurrent Csound renders within one freeze operation (SPEC 085).
   * Integer in 1–32; defaults to 4. Invalid or missing saved values load as 4.
   */
  freezeMaxJobs: number;
}

export type ProjectAudioLifetime = 'renderOnPlay' | 'alwaysOn';

export interface ProjectAudioLifetimePreference {
  defaultLifetime: ProjectAudioLifetime;
  override: ProjectAudioLifetime | null;
  desiredLifetime: ProjectAudioLifetime;
}

export function isProjectAudioLifetime(value: unknown): value is ProjectAudioLifetime {
  return value === 'renderOnPlay' || value === 'alwaysOn';
}

export interface RealtimeRenderSettingsSnapshot {
  /** Application default for new, unsaved, and inheriting saved projects. */
  projectAudioLifetime: ProjectAudioLifetime;
  csoundExecutable: string;
  defaultSr: string;
  defaultKsmps: string;
  defaultNchnls: string;
  useZeroDbfs: boolean;
  zeroDbfs: string;
  audioDriverEnabled: boolean;
  audioDriver: string;
  audioOutEnabled: boolean;
  audioOutText: string;
  audioInEnabled: boolean;
  audioInText: string;
  midiDriverEnabled: boolean;
  midiDriver: string;
  midiOutEnabled: boolean;
  midiOutText: string;
  midiInEnabled: boolean;
  midiInText: string;
  softwareBufferEnabled: boolean;
  softwareBufferSize: number;
  hardwareBufferEnabled: boolean;
  hardwareBufferSize: number;
  noteAmpsEnabled: boolean;
  outOfRangeEnabled: boolean;
  warningsEnabled: boolean;
  benchmarkEnabled: boolean;
  displaysDisabled: boolean;
  advancedSettings: string;
  renderMethod: string;
}

export interface DiskRenderSettingsSnapshot {
  csoundExecutable: string;
  defaultSr: string;
  defaultKsmps: string;
  defaultNchnls: string;
  useZeroDbfs: boolean;
  zeroDbfs: string;
  fileFormatEnabled: boolean;
  fileFormat: string;
  sampleFormatEnabled: boolean;
  sampleFormat: string;
  savePeakInformation: boolean;
  ditherOutput: boolean;
  rewriteHeader: boolean;
  noteAmpsEnabled: boolean;
  outOfRangeEnabled: boolean;
  warningsEnabled: boolean;
  benchmarkEnabled: boolean;
  displaysDisabled: boolean;
  advancedSettings: string;
  renderMethod: string;
  externalPlayCommandEnabled: boolean;
  externalPlayCommand: string;
  externalOpenCommand: string;
}

export interface CurrentAppSettingsSnapshot {
  enginePath: string;
  /** Empty selects the Csound library discovered by Blue Engine. */
  csoundLibraryPath: string;
  recentFiles: string[];
  windowBounds: { x: number; y: number; width: number; height: number } | null;
  midiInputDevice: string;
  midiOutputDevice: string;
  oscInputPort: number;
  oscOutputHost: string;
  oscOutputPort: number;
  windowLayout: WindowLayoutSettingsSnapshot;
  /**
   * App-wide content-zoom percentage (SPEC 061). Integer multiple of 10 in the
   * inclusive 50–300 range. Defaults to 100 and is normalized on load/merge.
   * Owned by the main-process app zoom controller, not the Settings renderer.
   */
  appZoomPercent: number;
  /**
   * File Manager favorite root paths (SPEC 076). Absolute host paths stored as
   * application preferences; never `.blue` project data. Host validation of
   * each path (existence, directory, dedupe against static roots) is owned by
   * the main-process File Manager service.
   */
  fileManagerFavorites: string[];
  /**
   * File Manager custom root labels (SPEC 076). Keyed by root path identity;
   * unrenamed roots omit their entry or map to empty string to keep defaults.
   */
  fileManagerRootLabels: Record<string, string>;
  /** Main-owned overrides keyed by canonical saved-project path. Missing paths inherit. */
  projectAudioLifetimeOverrides: Readonly<Record<string, ProjectAudioLifetime>>;
}

export interface ProgramSettingsSnapshot {
  version: number;
  general: GeneralSettingsSnapshot;
  projectDefaults: ProjectDefaultsSettingsSnapshot;
  playback: PlaybackSettingsSnapshot;
  utility: UtilitySettingsSnapshot;
  realtimeRender: RealtimeRenderSettingsSnapshot;
  diskRender: DiskRenderSettingsSnapshot;
  appSpecific: CurrentAppSettingsSnapshot;
  /**
   * App-wide MIDI input device preferences (SPEC 058). Distinct from the
   * legacy `appSpecific.midiInputDevice` placeholder (preserved for downgrade
   * safety), realtime-render MIDI driver options, and project-owned MIDI
   * processing.
   */
  midiInput: MidiInputPreferences;
  /**
   * App-wide inbound OSC server preference. This replaces the historical
   * appSpecific.oscInputPort placeholder while retaining that value for
   * downgrade safety.
   */
  osc: OscServerPreferences;
  /**
   * App-wide local MCP server preference (SPEC 123). The bearer credential is
   * owned by main and never enters this snapshot or project XML.
   */
  mcp: McpServerPreferences;
  lastSavedAt?: string;
}

export interface SettingsValidationIssue {
  path: string;
  message: string;
  severity: 'error' | 'warning';
}

export interface ProgramSettingsSaveResult {
  ok: boolean;
  snapshot?: ProgramSettingsSnapshot;
  validationIssues?: SettingsValidationIssue[];
}

/**
 * Narrow playback-preference update request. At least one field must be
 * present. Main merges only the provided boolean fields into the current
 * snapshot, validates the result, and writes atomically. Invalid payloads
 * are rejected without changing the settings file.
 */
export interface PlaybackPreferencePatch {
  followPlayback?: boolean;
  followPlaybackOnStart?: boolean;
}

/**
 * Validate a PlaybackPreferencePatch payload. Returns true when the patch
 * contains at least one boolean field and no non-boolean values.
 */
export function isValidPlaybackPreferencePatch(patch: unknown): patch is PlaybackPreferencePatch {
  if (patch == null || typeof patch !== 'object') return false;
  const p = patch as Record<string, unknown>;
  const hasFollow = 'followPlayback' in p;
  const hasOnStart = 'followPlaybackOnStart' in p;
  if (!hasFollow && !hasOnStart) return false;
  if (hasFollow && typeof p.followPlayback !== 'boolean') return false;
  if (hasOnStart && typeof p.followPlaybackOnStart !== 'boolean') return false;
  return true;
}

export type UsageStatus =
  | 'used-by-workflow'
  | 'used-as-new-project-default'
  | 'app-specific-retained'
  | 'resource-only-stale'
  | 'blocked-by-missing-feature';

export interface UsageParityMatrixEntry {
  panel: string;
  settingKey: string;
  displayName: string;
  javaDefault: string;
  javaUsage: string;
  currentStatus: UsageStatus;
  consumerPath?: string;
  missingFeature?: string;
}

export const PROGRAM_SETTINGS_VERSION = 3;

export const TIME_BASE_CHOICES: readonly string[] = [
  'BEATS',
  'BBT',
  'BBST',
  'BBF',
  'TIME',
  'SECONDS',
  'SMPTE',
  'FRAME',
];

export const SNAP_VALUE_CHOICES: readonly string[] = [
  'BAR',
  'HALF',
  'BEAT',
  'EIGHTH',
  'SIXTEENTH',
  'THIRTY_SECOND',
  'SIXTY_FOURTH',
  'QUARTER_TRIPLET',
  'EIGHTH_TRIPLET',
  'SIXTEENTH_TRIPLET',
  'ONE_SECOND',
  'HUNDRED_MS',
  'TEN_MS',
  'ONE_MS',
  'FRAME',
  'SAMPLE',
  'AUTO',
];

export const SMPTE_FRAME_RATES: readonly number[] = [23.976, 24, 25, 29.97, 30, 50, 59.94, 60];
export const SMPTE_FORMAT_CHOICES = SMPTE_FRAME_RATES.flatMap((frameRate) =>
  (frameRate === 29.97 || frameRate === 59.94 ? [false, true] : [false]).map((dropFrame) => ({
    value: `${frameRate}:${dropFrame ? 'DF' : 'NDF'}`,
    label: `${frameRate} fps${frameRate === 29.97 || frameRate === 59.94 ? ` (${dropFrame ? 'DF' : 'NDF'})` : ''}`,
    frameRate,
    dropFrame,
  })),
);

export const LAYER_HEIGHT_CHOICES: readonly number[] = [1, 2, 3, 4, 5, 6, 7, 8, 9];

export const UDO_STYLE_CHOICES: readonly ('CLASSIC' | 'MODERN')[] = ['CLASSIC', 'MODERN'];

export const DEFAULT_LAYER_GROUP_TYPE_CHOICES: readonly DefaultLayerGroupType[] = [
  'TRACK',
  'SOUND_OBJECT',
];

export function normalizeDefaultLayerGroupType(value: unknown): DefaultLayerGroupType {
  return value === 'SOUND_OBJECT' ? 'SOUND_OBJECT' : 'TRACK';
}

export const FILE_FORMAT_CHOICES: readonly string[] = [
  'WAV',
  'AIFF',
  'AU',
  'RAW',
  'IRCAM',
  'W64',
  'WAVEX',
  'SD2',
  'FLAC',
];

export const SAMPLE_FORMAT_CHOICES: readonly string[] = [
  'ALAW',
  'ULAW',
  'SCHAR',
  'UCHAR',
  'FLOAT',
  'SHORT',
  'LONG',
  '24BIT',
];

export function getAudioDrivers(platform: string): string[] {
  switch (platform) {
    case 'darwin':
      return ['PortAudio', 'pa_cb', 'pa_bl', 'CoreAudio', 'JACK'];
    case 'win32':
      return ['PortAudio', 'pa_cb', 'pa_bl', 'MME'];
    default:
      return ['PortAudio', 'pa_cb', 'pa_bl', 'ALSA', 'JACK', 'pulse'];
  }
}

export function getMidiDrivers(platform: string): string[] {
  switch (platform) {
    case 'darwin':
      return ['PortMidi'];
    case 'win32':
      return ['PortMidi', 'MME'];
    default:
      return ['PortMidi', 'alsaseq', 'ALSA'];
  }
}

export function getDefaultCsoundExecutable(platform: string): string {
  return platform === 'darwin' ? '/usr/local/bin/csound' : 'csound';
}

export function getDefaultFreezeFlags(platform: string): string {
  return platform === 'darwin' ? '-Ado' : '-Wdo';
}

export const FREEZE_MAX_JOBS_DEFAULT = 4;
export const FREEZE_MAX_JOBS_MIN = 1;
export const FREEZE_MAX_JOBS_MAX = 32;

/**
 * SPEC 085: any invalid saved freezeMaxJobs value loads as the default 4 —
 * missing, null, non-finite, non-integer, or outside 1–32. The normalized
 * value is used in memory; the file is rewritten only on the next save.
 */
export function normalizeFreezeMaxJobs(value: unknown): number {
  if (typeof value !== 'number' || !Number.isInteger(value)) return FREEZE_MAX_JOBS_DEFAULT;
  if (value < FREEZE_MAX_JOBS_MIN || value > FREEZE_MAX_JOBS_MAX) return FREEZE_MAX_JOBS_DEFAULT;
  return value;
}

export function isSupportedFreezeMaxJobs(value: unknown): value is number {
  return (
    typeof value === 'number' &&
    Number.isInteger(value) &&
    value >= FREEZE_MAX_JOBS_MIN &&
    value <= FREEZE_MAX_JOBS_MAX
  );
}

export function getDefaultAudioDriver(platform: string): string {
  switch (platform) {
    case 'darwin':
      // Csound initializes _RTAUDIO to auhal on macOS.
      return 'auhal';
    case 'linux':
      // Csound initializes _RTAUDIO to alsa on Linux.
      return 'alsa';
    default:
      // Csound initializes _RTAUDIO to PortAudio on Windows and other desktop
      // platforms. Keep this exact identifier; discovery may also expose the
      // pa_bl/pa_cb implementation choices alongside it.
      return 'PortAudio';
  }
}

export function getDefaultMidiDriver(platform: string): string {
  // Csound defaults to its PortMIDI module except on Linux, where it uses
  // ALSA. These are the exact identifiers reported by module discovery.
  return platform === 'linux' ? 'alsa' : 'portmidi';
}

export function isAbsoluteEnginePath(value: string): boolean {
  return value.startsWith('/') || /^[A-Za-z]:[\\/]/.test(value) || value.startsWith('\\\\');
}

export function normalizeEnginePathSetting(value: unknown): string {
  if (typeof value !== 'string') return 'blue-engine';
  const normalized = value.trim();
  return normalized === '' || normalized === 'blue-engine' ? 'blue-engine' : normalized;
}

export function normalizeCsoundLibraryPath(value: unknown): string {
  if (typeof value !== 'string') return '';
  return value.trim();
}

export function getDefaultSoftwareBufferSize(platform: string): number {
  switch (platform) {
    case 'darwin':
      return 1024;
    case 'win32':
      return 4096;
    default:
      return 256;
  }
}

export function getDefaultHardwareBufferSize(platform: string): number {
  switch (platform) {
    case 'darwin':
      return 4096;
    case 'win32':
      return 16384;
    default:
      return 1024;
  }
}

export function createDefaultGeneralSettings(): GeneralSettingsSnapshot {
  return {
    workDirectory: '',
    newUserDefaultsEnabled: true,
    messageColorsEnabled: false,
    csoundErrorWarningEnabled: true,
    directoryTempFileLimit: 3,
    csoundManualUrl: DEFAULT_CSOUND_MANUAL_URL,
  };
}

export function createDefaultProjectDefaultsSettings(): ProjectDefaultsSettingsSnapshot {
  return {
    defaultAuthor: '',
    mixerEnabled: true,
    defaultLayerGroupType: 'TRACK',
    layerHeightDefault: 0,
    defaultUdoStyle: 'MODERN',
    defaultPrimaryTimeBase: 'BEATS',
    defaultSecondaryRulerEnabled: false,
    defaultSecondaryTimeBase: 'TIME',
    defaultSnapEnabled: false,
    defaultSnapValue: 'BEAT',
    defaultSmpteFrameRate: 24,
    defaultSmpteDropFrame: false,
  };
}

export function createDefaultPlaybackSettings(): PlaybackSettingsSnapshot {
  return {
    playbackFps: 30,
    playbackLatencyCorrection: 0,
    followPlayback: true,
    followPlaybackOnStart: true,
  };
}

export function createDefaultUtilitySettings(platform: string): UtilitySettingsSnapshot {
  return {
    csoundExecutable: getDefaultCsoundExecutable(platform),
    freezeFlags: getDefaultFreezeFlags(platform),
    freezeMaxJobs: FREEZE_MAX_JOBS_DEFAULT,
  };
}

export function createDefaultRealtimeRenderSettings(
  platform: string,
): RealtimeRenderSettingsSnapshot {
  return {
    projectAudioLifetime: 'renderOnPlay',
    csoundExecutable: getDefaultCsoundExecutable(platform),
    defaultSr: '44100',
    defaultKsmps: '64',
    defaultNchnls: '2',
    useZeroDbfs: true,
    zeroDbfs: '1',
    audioDriverEnabled: true,
    audioDriver: getDefaultAudioDriver(platform),
    audioOutEnabled: true,
    audioOutText: 'dac',
    audioInEnabled: false,
    audioInText: 'adc',
    midiDriverEnabled: true,
    midiDriver: getDefaultMidiDriver(platform),
    midiOutEnabled: false,
    midiOutText: '',
    midiInEnabled: false,
    midiInText: '',
    softwareBufferEnabled: false,
    softwareBufferSize: getDefaultSoftwareBufferSize(platform),
    hardwareBufferEnabled: false,
    hardwareBufferSize: getDefaultHardwareBufferSize(platform),
    noteAmpsEnabled: true,
    outOfRangeEnabled: true,
    warningsEnabled: true,
    benchmarkEnabled: true,
    displaysDisabled: true,
    advancedSettings: '',
    renderMethod: '',
  };
}

export function createDefaultDiskRenderSettings(platform: string): DiskRenderSettingsSnapshot {
  return {
    csoundExecutable: getDefaultCsoundExecutable(platform),
    defaultSr: '44100',
    defaultKsmps: '64',
    defaultNchnls: '2',
    useZeroDbfs: true,
    zeroDbfs: '1',
    fileFormatEnabled: true,
    fileFormat: 'WAV',
    sampleFormatEnabled: true,
    sampleFormat: 'SHORT',
    savePeakInformation: true,
    ditherOutput: false,
    rewriteHeader: true,
    noteAmpsEnabled: true,
    outOfRangeEnabled: true,
    warningsEnabled: true,
    benchmarkEnabled: true,
    displaysDisabled: true,
    advancedSettings: '',
    renderMethod: '',
    externalPlayCommandEnabled: false,
    externalPlayCommand: 'command $outfile',
    externalOpenCommand: 'command $outfile',
  };
}

export function createDefaultCurrentAppSettings(): CurrentAppSettingsSnapshot {
  return {
    enginePath: 'blue-engine',
    csoundLibraryPath: '',
    recentFiles: [],
    windowBounds: null,
    midiInputDevice: '',
    midiOutputDevice: '',
    oscInputPort: 0,
    oscOutputHost: 'localhost',
    oscOutputPort: 0,
    windowLayout: createDefaultWindowLayoutSettings(),
    appZoomPercent: APP_ZOOM_DEFAULT_PERCENT,
    fileManagerFavorites: [],
    fileManagerRootLabels: {},
    projectAudioLifetimeOverrides: {},
  };
}

export function createDefaultProgramSettings(platform: string): ProgramSettingsSnapshot {
  return {
    version: PROGRAM_SETTINGS_VERSION,
    general: createDefaultGeneralSettings(),
    projectDefaults: createDefaultProjectDefaultsSettings(),
    playback: createDefaultPlaybackSettings(),
    utility: createDefaultUtilitySettings(platform),
    realtimeRender: createDefaultRealtimeRenderSettings(platform),
    diskRender: createDefaultDiskRenderSettings(platform),
    appSpecific: createDefaultCurrentAppSettings(),
    midiInput: createDefaultMidiInputPreferences(),
    osc: createDefaultOscServerPreferences(),
    mcp: createDefaultMcpServerPreferences(),
  };
}

export function validateProgramSettings(
  snapshot: ProgramSettingsSnapshot,
): SettingsValidationIssue[] {
  const issues: SettingsValidationIssue[] = [];

  const enginePath = normalizeEnginePathSetting(snapshot.appSpecific.enginePath);
  if (enginePath !== 'blue-engine' && !isAbsoluteEnginePath(enginePath)) {
    issues.push({
      path: 'appSpecific.enginePath',
      message: 'Blue Engine override must be an absolute path or the bundled default',
      severity: 'error',
    });
  }

  const csoundLibraryPath = normalizeCsoundLibraryPath(snapshot.appSpecific.csoundLibraryPath);
  if (csoundLibraryPath !== '' && !isAbsoluteEnginePath(csoundLibraryPath)) {
    issues.push({
      path: 'appSpecific.csoundLibraryPath',
      message: 'Csound library override must be empty or an absolute path',
      severity: 'error',
    });
  }

  if (snapshot.general.directoryTempFileLimit < 1) {
    issues.push({
      path: 'general.directoryTempFileLimit',
      message: 'Must be at least 1',
      severity: 'error',
    });
  }

  const manualValidation = validateAndNormalizeCsoundManualRoot(snapshot.general.csoundManualUrl);
  if (!manualValidation.valid) {
    issues.push({
      path: 'general.csoundManualUrl',
      message: manualValidation.error ?? 'Csound manual URL must be a valid https: or file: URL',
      severity: 'error',
    });
  }

  if (!isSupportedFreezeMaxJobs(snapshot.utility?.freezeMaxJobs)) {
    issues.push({
      path: 'utility.freezeMaxJobs',
      message: `Must be an integer between ${FREEZE_MAX_JOBS_MIN} and ${FREEZE_MAX_JOBS_MAX}`,
      severity: 'error',
    });
  }

  if (
    snapshot.projectDefaults.layerHeightDefault < 0 ||
    snapshot.projectDefaults.layerHeightDefault > 8
  ) {
    issues.push({
      path: 'projectDefaults.layerHeightDefault',
      message: 'Must be between 0 and 8',
      severity: 'error',
    });
  }

  if (!DEFAULT_LAYER_GROUP_TYPE_CHOICES.includes(snapshot.projectDefaults.defaultLayerGroupType)) {
    issues.push({
      path: 'projectDefaults.defaultLayerGroupType',
      message: 'Must be TRACK or SOUND_OBJECT',
      severity: 'error',
    });
  }

  if (!TIME_BASE_CHOICES.includes(snapshot.projectDefaults.defaultPrimaryTimeBase)) {
    issues.push({
      path: 'projectDefaults.defaultPrimaryTimeBase',
      message: `Must be one of: ${TIME_BASE_CHOICES.join(', ')}`,
      severity: 'error',
    });
  }

  if (!TIME_BASE_CHOICES.includes(snapshot.projectDefaults.defaultSecondaryTimeBase)) {
    issues.push({
      path: 'projectDefaults.defaultSecondaryTimeBase',
      message: `Must be one of: ${TIME_BASE_CHOICES.join(', ')}`,
      severity: 'error',
    });
  }

  if (!SNAP_VALUE_CHOICES.includes(snapshot.projectDefaults.defaultSnapValue)) {
    issues.push({
      path: 'projectDefaults.defaultSnapValue',
      message: `Must be a valid snap value`,
      severity: 'error',
    });
  }

  if (
    !isValidSmpteFormat(
      snapshot.projectDefaults.defaultSmpteFrameRate,
      snapshot.projectDefaults.defaultSmpteDropFrame,
    )
  ) {
    issues.push({
      path: 'projectDefaults.defaultSmpteDropFrame',
      message: 'Choose a supported SMPTE rate/mode pair',
      severity: 'error',
    });
  }

  if (snapshot.playback.playbackFps < 1 || snapshot.playback.playbackFps > 120) {
    issues.push({
      path: 'playback.playbackFps',
      message: 'Must be between 1 and 120',
      severity: 'error',
    });
  }

  if (!isProjectAudioLifetime(snapshot.realtimeRender?.projectAudioLifetime)) {
    issues.push({
      path: 'realtimeRender.projectAudioLifetime',
      message: 'Select Render on Play or Always On',
      severity: 'error',
    });
  }

  if (!isValidOscPort(snapshot.osc?.preferredPort)) {
    issues.push({
      path: 'osc.preferredPort',
      message: 'Must be an integer between 1 and 65535',
      severity: 'error',
    });
  }

  if (!isValidMcpPort(snapshot.mcp?.preferredPort)) {
    issues.push({
      path: 'mcp.preferredPort',
      message: 'Must be an integer between 1024 and 65535',
      severity: 'error',
    });
  }

  if (typeof snapshot.mcp?.enabled !== 'boolean') {
    issues.push({
      path: 'mcp.enabled',
      message: 'Must be true or false',
      severity: 'error',
    });
  }

  if (snapshot.mcp?.accessMode !== 'read-only' && snapshot.mcp?.accessMode !== 'read-write') {
    issues.push({
      path: 'mcp.accessMode',
      message: 'Must be one of: read-only, read-write',
      severity: 'error',
    });
  }

  if (!isSupportedAppZoomPercent(snapshot.appSpecific?.appZoomPercent)) {
    issues.push({
      path: 'appSpecific.appZoomPercent',
      message: 'Must be an integer multiple of 10 between 50 and 300 inclusive',
      severity: 'error',
    });
  }

  const sr = parseInt(snapshot.realtimeRender.defaultSr, 10);
  if (isNaN(sr) || sr < 1) {
    issues.push({
      path: 'realtimeRender.defaultSr',
      message: 'Must be a positive number',
      severity: 'error',
    });
  }

  const ksmps = parseInt(snapshot.realtimeRender.defaultKsmps, 10);
  if (isNaN(ksmps) || ksmps < 1) {
    issues.push({
      path: 'realtimeRender.defaultKsmps',
      message: 'Must be a positive number',
      severity: 'error',
    });
  }

  const nchnls = parseInt(snapshot.realtimeRender.defaultNchnls, 10);
  if (isNaN(nchnls) || nchnls < 1) {
    issues.push({
      path: 'realtimeRender.defaultNchnls',
      message: 'Must be a positive number',
      severity: 'error',
    });
  }

  const diskSr = parseInt(snapshot.diskRender.defaultSr, 10);
  if (isNaN(diskSr) || diskSr < 1) {
    issues.push({
      path: 'diskRender.defaultSr',
      message: 'Must be a positive number',
      severity: 'error',
    });
  }

  const diskKsmps = parseInt(snapshot.diskRender.defaultKsmps, 10);
  if (isNaN(diskKsmps) || diskKsmps < 1) {
    issues.push({
      path: 'diskRender.defaultKsmps',
      message: 'Must be a positive number',
      severity: 'error',
    });
  }

  const diskNchnls = parseInt(snapshot.diskRender.defaultNchnls, 10);
  if (isNaN(diskNchnls) || diskNchnls < 1) {
    issues.push({
      path: 'diskRender.defaultNchnls',
      message: 'Must be a positive number',
      severity: 'error',
    });
  }

  if (!FILE_FORMAT_CHOICES.includes(snapshot.diskRender.fileFormat)) {
    issues.push({
      path: 'diskRender.fileFormat',
      message: `Must be one of: ${FILE_FORMAT_CHOICES.join(', ')}`,
      severity: 'error',
    });
  }

  if (!SAMPLE_FORMAT_CHOICES.includes(snapshot.diskRender.sampleFormat)) {
    issues.push({
      path: 'diskRender.sampleFormat',
      message: `Must be one of: ${SAMPLE_FORMAT_CHOICES.join(', ')}`,
      severity: 'error',
    });
  }

  return issues;
}

export function resetProgramSettingsPanel(
  snapshot: ProgramSettingsSnapshot,
  panel: ProgramSettingsPanelId,
  platform: string,
): ProgramSettingsSnapshot {
  const result = { ...snapshot };

  switch (panel) {
    case 'general':
      result.general = createDefaultGeneralSettings();
      break;
    case 'projectDefaults':
      result.projectDefaults = createDefaultProjectDefaultsSettings();
      break;
    case 'playback':
      result.playback = createDefaultPlaybackSettings();
      break;
    case 'utility':
      result.utility = createDefaultUtilitySettings(platform);
      break;
    case 'realtimeRender':
      result.realtimeRender = createDefaultRealtimeRenderSettings(platform);
      break;
    case 'diskRender':
      result.diskRender = createDefaultDiskRenderSettings(platform);
      break;
    case 'midi':
      result.midiInput = createDefaultMidiInputPreferences();
      break;
    case 'osc':
      result.osc = createDefaultOscServerPreferences();
      break;
    case 'mcp':
      result.mcp = createDefaultMcpServerPreferences();
      break;
  }

  return result;
}

export function mergeWithDefaults(
  saved: Partial<ProgramSettingsSnapshot>,
  platform: string,
): ProgramSettingsSnapshot {
  const defaults = createDefaultProgramSettings(platform);

  const savedAppSpecific = (saved.appSpecific ?? {}) as Partial<CurrentAppSettingsSnapshot>;
  const mergedAppSpecific: CurrentAppSettingsSnapshot = {
    ...defaults.appSpecific,
    ...savedAppSpecific,
    // Deep-merge the layout envelope so partial/stale layout state still
    // gets default-filled, and unrelated app-specific values are preserved.
    windowLayout: mergeWindowLayoutSettings(savedAppSpecific.windowLayout),
    // SPEC 061: normalize the app-wide zoom percent defensively. Older files
    // without the field, and any malformed/off-step value, default to 100.
    appZoomPercent: normalizeAppZoomPercent(savedAppSpecific.appZoomPercent),
    enginePath: normalizeEnginePathSetting(savedAppSpecific.enginePath),
    csoundLibraryPath: normalizeCsoundLibraryPath(savedAppSpecific.csoundLibraryPath),
    fileManagerFavorites: normalizeFileManagerFavorites(savedAppSpecific.fileManagerFavorites),
    fileManagerRootLabels: normalizeFileManagerRootLabels(savedAppSpecific.fileManagerRootLabels),
  };

  // Preserve legacy appSpecific.midiInputDevice / midiOutputDevice placeholder
  // strings exactly as saved. They are NOT used to seed structured midiInput
  // preferences in this feature.

  // Normalize and dedupe structured midiInput preferences.
  const mergedMidiInput = saved.midiInput
    ? normalizeMidiInputPreferences(saved.midiInput)
    : createDefaultMidiInputPreferences();

  const mergedOsc = normalizeOscServerPreferences(saved.osc, savedAppSpecific.oscInputPort);

  const mergedMcp = normalizeMcpServerPreferences(saved.mcp);

  return {
    version: saved.version ?? PROGRAM_SETTINGS_VERSION,
    // Pick known fields so removed compatibility settings do not survive in
    // the in-memory snapshot or get written back to program-settings.json.
    general: {
      workDirectory: saved.general?.workDirectory ?? defaults.general.workDirectory,
      newUserDefaultsEnabled:
        saved.general?.newUserDefaultsEnabled ?? defaults.general.newUserDefaultsEnabled,
      messageColorsEnabled:
        saved.general?.messageColorsEnabled ?? defaults.general.messageColorsEnabled,
      csoundErrorWarningEnabled:
        saved.general?.csoundErrorWarningEnabled ?? defaults.general.csoundErrorWarningEnabled,
      directoryTempFileLimit:
        saved.general?.directoryTempFileLimit ?? defaults.general.directoryTempFileLimit,
      csoundManualUrl:
        saved.general?.csoundManualUrl !== undefined
          ? (validateAndNormalizeCsoundManualRoot(saved.general.csoundManualUrl).normalizedUrl ??
            saved.general.csoundManualUrl)
          : defaults.general.csoundManualUrl,
    },
    projectDefaults: {
      ...defaults.projectDefaults,
      ...saved.projectDefaults,
      defaultSmpteFrameRate: resolveSmpteRate(saved.projectDefaults?.defaultSmpteFrameRate ?? 24)
        ? (saved.projectDefaults?.defaultSmpteFrameRate ?? 24)
        : 24,
      defaultSmpteDropFrame:
        saved.projectDefaults?.defaultSmpteDropFrame === true &&
        isValidSmpteFormat(saved.projectDefaults?.defaultSmpteFrameRate ?? 24, true),
      defaultLayerGroupType: normalizeDefaultLayerGroupType(
        saved.projectDefaults?.defaultLayerGroupType,
      ),
    },
    playback: { ...defaults.playback, ...saved.playback },
    // SPEC 085: normalize defensively so missing or malformed saved values
    // (including hand-edited files) load as the default instead of an
    // unusable concurrency cap.
    utility: {
      ...defaults.utility,
      ...saved.utility,
      freezeMaxJobs: normalizeFreezeMaxJobs(saved.utility?.freezeMaxJobs),
    },
    realtimeRender: {
      ...defaults.realtimeRender,
      ...saved.realtimeRender,
      projectAudioLifetime: isProjectAudioLifetime(saved.realtimeRender?.projectAudioLifetime)
        ? saved.realtimeRender.projectAudioLifetime
        : defaults.realtimeRender.projectAudioLifetime,
    },
    diskRender: { ...defaults.diskRender, ...saved.diskRender },
    appSpecific: mergedAppSpecific,
    midiInput: mergedMidiInput,
    osc: mergedOsc,
    mcp: mergedMcp,
    lastSavedAt: saved.lastSavedAt,
  };
}

export const PROGRAM_SETTINGS_PANEL_ORDER: readonly {
  id: ProgramSettingsPanelId;
  label: string;
}[] = [
  { id: 'general', label: 'General' },
  { id: 'projectDefaults', label: 'Project Defaults' },
  { id: 'playback', label: 'Playback' },
  { id: 'utility', label: 'Utility' },
  { id: 'realtimeRender', label: 'Realtime Render' },
  { id: 'diskRender', label: 'Disk Render' },
  { id: 'midi', label: 'MIDI' },
  { id: 'osc', label: 'OSC' },
  { id: 'mcp', label: 'MCP' },
];

/**
 * Re-export structured MIDI preference helpers so consumers can import a
 * consistent surface from the program-settings module.
 */
export {
  compareMidiInputDevicePreference,
  createDefaultMidiInputPreferences,
  normalizeMidiInputPreferences,
} from './midi-input';
export type { MidiInputPreferences, MidiInputDevicePreference } from './midi-input';

export type LegacyRendererSettingsSnapshot = Pick<
  CurrentAppSettingsSnapshot,
  | 'enginePath'
  | 'recentFiles'
  | 'windowBounds'
  | 'midiInputDevice'
  | 'midiOutputDevice'
  | 'oscInputPort'
  | 'oscOutputHost'
  | 'oscOutputPort'
>;
