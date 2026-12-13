/**
 * ProjectProperties — holds project-level settings for CSD generation.
 * Mirrors the Java ProjectProperties class while preserving existing
 * compatibility fields used by the current TypeScript codebase.
 */
import { Element } from './serialization/xml-reader';
import { ObjRefSaveMap } from './serialization/obj-ref-map';
import { XmlLoadContext, requireXmlValue, type XmlDiagnosticSink } from './serialization/xml-load';
import { checkRoot, checkShape, readBoolean, readInt, readText } from './utilities/xml';

/** Stock Csound 7 MAXCHNLS. Its per-output peak and range arrays have this many entries. */
export const CSOUND_MAX_OUTPUT_CHANNELS = 256;

const STRING_FIELDS = [
  'title',
  'author',
  'notes',
  'sampleRate',
  'ksmps',
  'channels',
  'zeroDbFS',
  'diskSampleRate',
  'diskKsmps',
  'diskChannels',
  'diskZeroDbFS',
  'advancedSettings',
  'fileName',
  'diskAdvancedSettings',
  'mediaFolder',
  'commandLine',
  'diskCommandLine',
  'oFormat',
  'audioOutput',
] as const;
const BOOLEAN_FIELDS = [
  'useZeroDbFS',
  'diskUseZeroDbFS',
  'useAudioOut',
  'useAudioIn',
  'useMidiIn',
  'useMidiOut',
  'noteAmpsEnabled',
  'outOfRangeEnabled',
  'warningsEnabled',
  'benchmarkEnabled',
  'completeOverride',
  'askOnRender',
  'diskNoteAmpsEnabled',
  'diskOutOfRangeEnabled',
  'diskWarningsEnabled',
  'diskBenchmarkEnabled',
  'diskCompleteOverride',
  'diskAlwaysRenderEntireProject',
  'copyToMediaFileOnImport',
] as const;

/** Project metadata and Csound configuration for realtime and disk rendering. Numeric settings are stored as strings to preserve editable project values. */
export class ProjectProperties {
  /** Editable project title. */
  title = '';
  /** Editable author credit stored with the project. */
  author = '';
  /** Free-form project notes stored in XML. */
  notes = '';

  /** Realtime audio sample rate in Hz. */
  sampleRate = '44100';
  /** Realtime number of audio samples per Csound control period. */
  ksmps = '64';
  private _channels = '2';

  /** Whether realtime CSD generation writes an explicit `0dbfs` value. */
  useZeroDbFS = false;
  /** Realtime amplitude representing full scale when the override is enabled. */
  zeroDbFS = '1';

  /** Disk-render sample rate in Hz. */
  diskSampleRate = '44100';
  /** Disk-render audio samples per Csound control period. */
  diskKsmps = '1';
  /** Disk-render channel count. */
  diskChannels = '2';
  /** Whether disk CSD generation writes an explicit `0dbfs` value. */
  diskUseZeroDbFS = false;
  /** Disk-render full-scale amplitude when the override is enabled. */
  diskZeroDbFS = '1';

  /** Enables realtime audio output through Csound's default output device. */
  useAudioOut = true;
  /** Enables realtime audio input through Csound's default input device. */
  useAudioIn = false;
  /** Stores the project's realtime MIDI input preference for the host. */
  useMidiIn = false;
  /** Stores the project's realtime MIDI output preference for the host. */
  useMidiOut = false;
  /** Includes note amplitude messages in the realtime Csound message level. */
  noteAmpsEnabled = true;
  /** Includes out-of-range messages in the realtime Csound message level. */
  outOfRangeEnabled = true;
  /** Includes warnings in the realtime Csound message level. */
  warningsEnabled = true;
  /** Includes timing information in the realtime Csound message level. */
  benchmarkEnabled = true;
  /** Extra realtime Csound options, or all option tokens when `completeOverride` is enabled. */
  advancedSettings = '';
  /** Uses only the configured realtime option text and skips the generated defaults. */
  completeOverride = false;

  /** Configured output filename for disk rendering. */
  fileName = '';
  /** Stores the host preference to prompt for disk-render output. */
  askOnRender = false;
  /** Includes note amplitude messages in the disk-render Csound message level. */
  diskNoteAmpsEnabled = true;
  /** Includes out-of-range messages in the disk-render Csound message level. */
  diskOutOfRangeEnabled = true;
  /** Includes warnings in the disk-render Csound message level. */
  diskWarningsEnabled = true;
  /** Includes timing information in the disk-render Csound message level. */
  diskBenchmarkEnabled = true;
  /** Stores advanced Csound option text for disk rendering. */
  diskAdvancedSettings = '';
  /** Stores whether disk rendering should use the configured command options as a complete override. */
  diskCompleteOverride = false;
  /** Uses the full project for disk rendering instead of the saved render window. */
  diskAlwaysRenderEntireProject = false;

  /** Configured project media folder. Hosts resolve paths and perform file operations. */
  mediaFolder = '';
  /** Host preference to copy imported media into the configured project media folder. */
  copyToMediaFileOnImport = true;

  // Legacy compatibility fields retained for existing callers and file formats.
  /** Legacy realtime command text used as a fallback when the complete override has no advanced settings. */
  commandLine = '';
  /** Legacy disk-render command line stored for compatibility with existing projects and callers. */
  diskCommandLine = '';
  /** Legacy output format string retained in project XML. */
  oFormat = '';
  /** Legacy audio output string retained in project XML. */
  audioOutput = '';

  /** Creates default settings or a copy of the supplied project properties. */
  constructor(other?: ProjectProperties) {
    if (other) {
      this.title = other.title;
      this.author = other.author;
      this.notes = other.notes;
      this.sampleRate = other.sampleRate;
      this.ksmps = other.ksmps;
      this.channels = other.channels;
      this.useZeroDbFS = other.useZeroDbFS;
      this.zeroDbFS = other.zeroDbFS;
      this.diskSampleRate = other.diskSampleRate;
      this.diskKsmps = other.diskKsmps;
      this.diskChannels = other.diskChannels;
      this.diskUseZeroDbFS = other.diskUseZeroDbFS;
      this.diskZeroDbFS = other.diskZeroDbFS;
      this.useAudioOut = other.useAudioOut;
      this.useAudioIn = other.useAudioIn;
      this.useMidiIn = other.useMidiIn;
      this.useMidiOut = other.useMidiOut;
      this.noteAmpsEnabled = other.noteAmpsEnabled;
      this.outOfRangeEnabled = other.outOfRangeEnabled;
      this.warningsEnabled = other.warningsEnabled;
      this.benchmarkEnabled = other.benchmarkEnabled;
      this.advancedSettings = other.advancedSettings;
      this.completeOverride = other.completeOverride;
      this.fileName = other.fileName;
      this.askOnRender = other.askOnRender;
      this.diskNoteAmpsEnabled = other.diskNoteAmpsEnabled;
      this.diskOutOfRangeEnabled = other.diskOutOfRangeEnabled;
      this.diskWarningsEnabled = other.diskWarningsEnabled;
      this.diskBenchmarkEnabled = other.diskBenchmarkEnabled;
      this.diskAdvancedSettings = other.diskAdvancedSettings;
      this.diskCompleteOverride = other.diskCompleteOverride;
      this.diskAlwaysRenderEntireProject = other.diskAlwaysRenderEntireProject;
      this.mediaFolder = other.mediaFolder;
      this.copyToMediaFileOnImport = other.copyToMediaFileOnImport;
      this.commandLine = other.commandLine;
      this.diskCommandLine = other.diskCommandLine;
      this.oFormat = other.oFormat;
      this.audioOutput = other.audioOutput;
    }
  }

  /** Gets the realtime audio channel count. */
  get channels(): string {
    return this._channels;
  }

  /** Sets the realtime audio channel count. */
  set channels(value: string) {
    this._channels = value;
  }

  /** Gets the realtime audio channel count through the Csound-style alias. */
  get nchnls(): string {
    return this._channels;
  }

  /** Sets the realtime audio channel count through the Csound-style alias. */
  set nchnls(value: string) {
    this._channels = value;
  }

  /**
   * Backward-compatible helper that returns realtime options as a newline list.
   */
  toCsoundOptions(): string {
    return this.getRealtimeCsoundOptions().join('\n');
  }

  /**
   * Java parity with ProjectPropertiesUtil.getRealtimeCommandLine(), but
   * returns only Csound option tokens suitable for setOption().
   */
  getRealtimeCsoundOptions(): string[] {
    if (this.completeOverride) {
      const overrideText = this.advancedSettings || this.commandLine || '';
      return this.parseOptionTokens(overrideText);
    }

    const options: string[] = [];

    if (this.useAudioOut) {
      options.push('-odac');
    }

    if (this.useAudioIn) {
      options.push('-iadc');
    }

    options.push(this.getRealtimeMessageLevelFlag());
    options.push(...this.parseOptionTokens(this.advancedSettings));

    return options;
  }

  /** Encodes the realtime message preferences as a Csound `-m` option. */
  getRealtimeMessageLevelFlag(): string {
    let level = 0;

    if (this.noteAmpsEnabled) level += 1;
    if (this.outOfRangeEnabled) level += 2;
    if (this.warningsEnabled) level += 4;
    if (this.benchmarkEnabled) level += 128;

    return `-m${level}`;
  }

  private parseOptionTokens(text: string): string[] {
    const trimmed = text.trim();
    if (!trimmed) {
      return [];
    }

    const matches = trimmed.match(/"[^"]*"|'[^']*'|\S+/g) ?? [];
    const tokens = matches
      .map((token) => token.trim())
      .filter((token) => token.length > 0)
      .map((token) => {
        if (
          (token.startsWith('"') && token.endsWith('"')) ||
          (token.startsWith("'") && token.endsWith("'"))
        ) {
          return token.slice(1, -1);
        }
        return token;
      })
      .filter((token) => token.startsWith('-'));

    return tokens;
  }

  // ─── XML ───

  /** Writes project properties and both render profiles into a new XML element. */
  saveAsXML(_objRefMap?: ObjRefSaveMap): Element {
    const elem = new Element('projectProperties');

    elem.addElement('title').setText(this.title);
    elem.addElement('author').setText(this.author);
    elem.addElement('notes').setText(this.notes);
    if (this.sampleRate) elem.addElement('sampleRate').setText(this.sampleRate);
    if (this.ksmps) elem.addElement('ksmps').setText(this.ksmps);
    if (this.channels) elem.addElement('channels').setText(this.channels);
    elem.addElement('useZeroDbFS').setText(this.useZeroDbFS.toString());
    if (this.zeroDbFS) elem.addElement('zeroDbFS').setText(this.zeroDbFS);

    if (this.diskSampleRate) elem.addElement('diskSampleRate').setText(this.diskSampleRate);
    if (this.diskKsmps) elem.addElement('diskKsmps').setText(this.diskKsmps);
    if (this.diskChannels) elem.addElement('diskChannels').setText(this.diskChannels);
    elem.addElement('diskUseZeroDbFS').setText(this.diskUseZeroDbFS.toString());
    if (this.diskZeroDbFS) elem.addElement('diskZeroDbFS').setText(this.diskZeroDbFS);

    elem.addElement('useAudioOut').setText(this.useAudioOut.toString());
    elem.addElement('useAudioIn').setText(this.useAudioIn.toString());
    elem.addElement('useMidiIn').setText(this.useMidiIn.toString());
    elem.addElement('useMidiOut').setText(this.useMidiOut.toString());
    elem.addElement('noteAmpsEnabled').setText(this.noteAmpsEnabled.toString());
    elem.addElement('outOfRangeEnabled').setText(this.outOfRangeEnabled.toString());
    elem.addElement('warningsEnabled').setText(this.warningsEnabled.toString());
    elem.addElement('benchmarkEnabled').setText(this.benchmarkEnabled.toString());
    elem.addElement('advancedSettings').setText(this.advancedSettings);
    elem.addElement('completeOverride').setText(this.completeOverride.toString());

    elem.addElement('fileName').setText(this.fileName);
    elem.addElement('askOnRender').setText(this.askOnRender.toString());
    elem.addElement('diskNoteAmpsEnabled').setText(this.diskNoteAmpsEnabled.toString());
    elem.addElement('diskOutOfRangeEnabled').setText(this.diskOutOfRangeEnabled.toString());
    elem.addElement('diskWarningsEnabled').setText(this.diskWarningsEnabled.toString());
    elem.addElement('diskBenchmarkEnabled').setText(this.diskBenchmarkEnabled.toString());
    elem.addElement('diskAdvancedSettings').setText(this.diskAdvancedSettings);
    elem.addElement('diskCompleteOverride').setText(this.diskCompleteOverride.toString());
    elem
      .addElement('diskAlwaysRenderEntireProject')
      .setText(this.diskAlwaysRenderEntireProject.toString());

    elem.addElement('mediaFolder').setText(this.mediaFolder);
    elem.addElement('copyToMediaFileOnImport').setText(this.copyToMediaFileOnImport.toString());

    if (this.commandLine) elem.addElement('commandLine').setText(this.commandLine);
    if (this.diskCommandLine) elem.addElement('diskCommandLine').setText(this.diskCommandLine);
    if (this.oFormat) elem.addElement('oFormat').setText(this.oFormat);
    if (this.audioOutput) elem.addElement('audioOutput').setText(this.audioOutput);

    return elem;
  }

  /** Reads persisted settings, defaulting fields absent from the source and validating known XML members. */
  static loadFromXML(
    data: Element,
    providedContext?: XmlLoadContext,
    sink?: XmlDiagnosticSink,
  ): ProjectProperties {
    const context = providedContext ?? new XmlLoadContext(data);
    checkRoot(data, 'projectProperties', context);
    checkShape(
      data,
      [],
      [...STRING_FIELDS, ...BOOLEAN_FIELDS, 'copyToMediaFolderOnImport', 'csladspaSettings'],
      context,
    );
    const props = new ProjectProperties();
    for (const field of STRING_FIELDS) {
      const child = data.getElement(field);
      if (child) props[field] = readText(child, context);
    }
    for (const field of BOOLEAN_FIELDS) {
      const child = data.getElement(field);
      if (child) props[field] = readBoolean(child, context);
    }
    const alias = data.getElement('copyToMediaFolderOnImport');
    if (alias) {
      const value = readBoolean(alias, context);
      if (data.hasElement('copyToMediaFileOnImport') && value !== props.copyToMediaFileOnImport) {
        throw context.at(alias).error({
          code: 'conflict',
          member: alias.getName(),
          value: alias.getTextString(),
          message: 'Conflicting media-copy aliases.',
          recovery: 'Keep one consistent media-copy setting.',
        });
      }
      props.copyToMediaFileOnImport = value;
    }

    const retiredSettings = data.getElement('csladspaSettings');
    if (retiredSettings) {
      const fields = ['name', 'maker', 'uniqueId', 'copyright', 'portDefinitionList', 'enabled'];
      checkShape(retiredSettings, [], fields, context);
      for (const field of fields) {
        if (!retiredSettings.hasElement(field))
          throw context.at(retiredSettings).error({
            code: 'member',
            member: field,
            message: `Retired csladspaSettings is missing ${field}.`,
            recovery:
              'Keep only a complete inactive default or migrate the settings in a compatible editor.',
          });
      }
      const name = retiredSettings.getElement('name')!;
      const maker = retiredSettings.getElement('maker')!;
      const uniqueId = retiredSettings.getElement('uniqueId')!;
      const copyright = retiredSettings.getElement('copyright')!;
      const ports = retiredSettings.getElement('portDefinitionList')!;
      const enabled = retiredSettings.getElement('enabled')!;
      for (const field of [name, maker, copyright]) {
        if (readText(field, context) !== '')
          throw context.at(field).error({
            code: 'value',
            value: field.getTextString(),
            message: 'Retired csladspaSettings contains populated metadata.',
            recovery:
              'Migrate this content in a compatible editor; it cannot be saved by the current model.',
          });
      }
      readInt(uniqueId, context, 0, 0);
      checkShape(ports, [], [], context);
      if (readBoolean(enabled, context))
        throw context.at(enabled).error({
          code: 'value',
          value: enabled.getTextString(),
          message: 'Retired csladspaSettings is enabled.',
          recovery: 'Migrate the active LADSPA settings in a compatible editor.',
        });
      context.at(retiredSettings).diagnostic({
        code: 'PP-LADSPA-RETIRED-DEFAULT',
        severity: 'warning',
        member: 'csladspaSettings',
        message:
          'The retired inactive default LADSPA settings have no current model representation.',
        recovery:
          'This exact empty default is omitted on save; migrate any active or populated settings in a compatible editor.',
      });
    }

    return providedContext ? props : requireXmlValue(context.result(props), sink);
  }
}
