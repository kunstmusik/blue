/**
 * AudioClip — a file-based audio clip in a Track.
 * Mirrors the Java AudioClip class.
 *
 * AudioClip represents a reference to an audio file with temporal positioning,
 * fade in/out, and looping settings. During CSD generation, it produces a
 * diskin2-based score event.
 */
import { ScoreObject } from '../../score/score-object';
import { TimePosition } from '../../time/time-position';
import { TimeBase } from '../../time/time-base';
import { TimeDuration } from '../../time/time-duration';
import { TimeContext } from '../../time/time-context';
import { beatsToDuration } from '../../time/time-unit-math';
import { beatsToTimePosition } from '../../time/time-utilities';
import {
  edgeForSourceDelta,
  editExcerpt,
  excerptDuration,
  sourceDeltaAtEdge,
  validateAudioClipFades,
  type AudioClipExcerpt,
  type AudioClipTimingEdit,
} from './audio-clip-timing';
import { FadeType, fadeTypeFromString } from './fade-type';
import { Element } from '../../serialization/xml-reader';
import { checkRoot, checkShape, parseXmlNumber, readText, readBoolean } from '../../utilities/xml';
import {
  XmlLoadContext,
  requireXmlValue,
  type XmlDiagnosticSink,
} from '../../serialization/xml-load';
import { ObjRefSaveMap } from '../../serialization/obj-ref-map';
import { readInt, readDouble, writeInt, writeDouble, writeBoolean } from '../../utilities/xml';

/** Places and trims part of an audio file on a score track, with optional fades. */
export class AudioClip implements ScoreObject {
  /** Property name used to identify changes to the name. */
  static readonly NAME = 'name';
  /** Property name used to identify changes to the start time. */
  static readonly START_TIME = 'startTime';
  /** Property name used to identify changes to the duration. */
  static readonly DURATION = 'duration';
  /** Property name used to identify changes to the packed display color. */
  static readonly COLOR = 'color';
  /** Property name used to identify changes to the file start time. */
  static readonly FILE_START_TIME = 'fileStartTime';
  /** Property name used to identify changes to the fade in. */
  static readonly FADE_IN = 'fadeIn';
  /** Property name used to identify changes to the fade in type. */
  static readonly FADE_IN_TYPE = 'fadeInType';
  /** Property name used to identify changes to the fade out. */
  static readonly FADE_OUT = 'fadeOut';
  /** Property name used to identify changes to the fade out type. */
  static readonly FADE_OUT_TYPE = 'fadeOutType';
  /** Property name used to identify changes to the looping. */
  static readonly LOOPING = 'looping';
  /** Property name used to identify changes to the audio file. */
  static readonly AUDIO_FILE = 'audioFile';

  private _name = '';
  private _startTimePosition = TimePosition.beats(0);
  private _durationUnit = TimeDuration.beats(0);
  private _color = 0x404040; // dark gray

  private _audioFile = '';
  private _numChannels = 0;
  private _audioDuration = 0;
  private _fileStartTime = 0;
  private _excerpt?: AudioClipExcerpt;
  private _fadeIn = 0;
  private _fadeInType = FadeType.LINEAR;
  private _fadeOut = 0;
  private _fadeOutType = FadeType.LINEAR;
  private _looping = true;

  private _cloneSourceHashCode = 0;

  /** Creates a track clip with default placement and empty source path. */
  constructor() {}

  /** Copy constructor. */
  static copyFrom(src: AudioClip): AudioClip {
    const clip = new AudioClip();
    clip._name = src._name;
    clip._startTimePosition = src._startTimePosition;
    clip._durationUnit = src._durationUnit;
    clip._color = src._color;
    clip._audioFile = src._audioFile;
    clip._numChannels = src._numChannels;
    clip._audioDuration = src._audioDuration;
    clip._fileStartTime = src._fileStartTime;
    clip._excerpt = src.getExcerpt();
    clip._fadeIn = src._fadeIn;
    clip._fadeInType = src._fadeInType;
    clip._fadeOut = src._fadeOut;
    clip._fadeOutType = src._fadeOutType;
    clip._looping = src._looping;
    clip._cloneSourceHashCode = src.hashCode();
    return clip;
  }

  // ─── ScoreObject ───

  getName(): string {
    return this._name;
  }
  setName(value: string): void {
    this._name = value;
  }

  getStartTime(): TimePosition {
    return this._startTimePosition;
  }
  setStartTime(value: TimePosition): void {
    this._startTimePosition = value;
  }

  getSubjectiveDuration(): TimeDuration {
    return this._durationUnit;
  }
  /** Sets the legacy duration. Bounded AudioClip duration is owned by the excerpt. */
  setSubjectiveDuration(value: TimeDuration): void {
    if (this._excerpt && !value.equals(this._durationUnit))
      throw new RangeError('Trim the source excerpt to change the bounded AudioClip duration.');
    this._durationUnit = value;
  }

  getBackgroundColor(): number {
    return this._color;
  }
  setBackgroundColor(color: number): void {
    this._color = color;
  }

  /** Returns the permitted offsets of the left edge, in project beats. */
  getResizeLeftLimits(context: TimeContext, clock = context.getTempoMap()): number[] {
    const start = this._startTimePosition.toBeats(context);
    const earliest =
      !this._excerpt && this._looping
        ? 0
        : edgeForSourceDelta(
            this._excerpt ? clock : context,
            start,
            -this._fileStartTime,
            this._excerpt,
          );
    return [Math.max(0, earliest) - start, this.getTimelineDurationBeats(context, clock)];
  }

  /** Returns the permitted offsets of the right edge, in project beats. */
  getResizeRightLimits(context: TimeContext, clock = context.getTempoMap()): number[] {
    const duration = this.getTimelineDurationBeats(context, clock);
    if ((!this._excerpt && this._looping) || this._audioDuration <= 0) return [-duration, Infinity];
    const start = this._startTimePosition.toBeats(context);
    const latest = edgeForSourceDelta(
      this._excerpt ? clock : context,
      start,
      this._audioDuration - this._fileStartTime,
      this._excerpt,
    );
    return [-duration, latest - start - duration];
  }

  /** Trims the left edge at an absolute project beat, maintaining the authored source rate. */
  resizeLeft(context: TimeContext, beat: number): void {
    this.editTiming(context, { kind: 'leftEdge', beat });
  }

  /** Trims the right edge at an absolute project beat, maintaining the authored source rate. */
  resizeRight(context: TimeContext, beat: number): void {
    this.editTiming(context, { kind: 'rightEdge', beat });
  }

  /** Returns the occupied project beats. An explicit playback clock can supply a bounded Original clip's elapsed time. */
  getTimelineDurationBeats(context: TimeContext, clock = context.getTempoMap()): number {
    if (this._excerpt?.mode !== 'original') return this._durationUnit.toBeats(context);
    const start = this._startTimePosition.toBeats(context);
    return edgeForSourceDelta(clock, start, this._excerpt.endSeconds - this._fileStartTime) - start;
  }

  /** Returns an independent copy of the authored excerpt, or undefined for legacy Original playback. */
  getExcerpt(): AudioClipExcerpt | undefined {
    return this._excerpt && { ...this._excerpt };
  }

  /**
   * Applies one source-aware timing edit. All source values are seconds and timeline edges are
   * absolute project quarter-note beats. The clip remains unchanged if the edit fails validation.
   * @param context - Authored context used to resolve the clip's timeline position and time base.
   * @param edit - The proposed source or timeline change.
   * @param clock - Effective playback clock for bounded source edges and fade duration checks.
   * @throws RangeError when a source boundary, calibration, edge or fade is out of range.
   */
  editTiming(context: TimeContext, edit: AudioClipTimingEdit, clock = context.getTempoMap()): void {
    let start = this._startTimePosition.toBeats(context);
    let end = start + this.getTimelineDurationBeats(context, clock);
    let source = this._fileStartTime;
    let excerpt = this._excerpt;
    let duration = this._durationUnit;
    if (edit.kind === 'leftEdge' || edit.kind === 'rightEdge') {
      const left = edit.kind === 'leftEdge';
      const edge = left ? start : end;
      if (
        !Number.isFinite(edit.beat) ||
        (left ? edit.beat < 0 || edit.beat >= end : edit.beat <= start)
      )
        throw new RangeError('The AudioClip edges must enclose a positive interval.');
      const sourceDelta = sourceDeltaAtEdge(excerpt ? clock : context, edge, edit.beat, excerpt);
      if (left) {
        start = edit.beat;
        source += sourceDelta;
        if (
          !excerpt &&
          this._looping &&
          this._audioDuration > 0 &&
          (source < 0 || source > this._audioDuration)
        )
          source = ((source % this._audioDuration) + this._audioDuration) % this._audioDuration;
      } else {
        end = edit.beat;
        if (excerpt) excerpt = { ...excerpt, endSeconds: excerpt.endSeconds + sourceDelta };
      }
      if (!excerpt) {
        if (left && this._audioDuration <= 0) source = Math.max(0, source);
        if (
          !this._looping &&
          this._audioDuration > 0 &&
          source + sourceDeltaAtEdge(context, start, end) > this._audioDuration + 1e-9
        )
          throw new RangeError('The AudioClip trim extends beyond the recording.');
        duration = beatsToDuration(end - start, duration.getTimeBase(), context);
      }
    } else {
      ({ startSeconds: source, excerpt } = editExcerpt(source, excerpt, edit));
    }
    if (
      !Number.isFinite(source) ||
      source < -1e-9 ||
      (this._audioDuration > 0 && source > this._audioDuration)
    )
      throw new RangeError('Source start is outside the recording.');
    source = Math.max(0, source);
    if (excerpt) {
      if (this._audioDuration > 0 && excerpt.endSeconds > this._audioDuration) {
        if (
          excerpt.endSeconds >
          this._audioDuration + Math.abs(this._audioDuration) * Number.EPSILON * 8
        )
          throw new RangeError('Source end is outside the recording.');
        excerpt = { ...excerpt, endSeconds: this._audioDuration };
      }
      duration = excerptDuration(source, excerpt);
      const seconds =
        excerpt.mode === 'original'
          ? excerpt.endSeconds - source
          : sourceDeltaAtEdge(clock, start, start + duration.toBeats(context));
      validateAudioClipFades(this._fadeIn, this._fadeOut, seconds);
    }
    if (edit.kind === 'leftEdge') {
      this._startTimePosition = beatsToTimePosition(
        start,
        this._startTimePosition.getTimeBase(),
        context,
      );
    }
    this._fileStartTime = source;
    this._durationUnit = duration;
    this._excerpt = excerpt;
  }

  getCloneSourceHashCode(): number {
    return this._cloneSourceHashCode;
  }

  // ─── AudioClip-specific ───

  /** Returns the configured path to the audio source. */
  getAudioFile(): string {
    return this._audioFile;
  }
  /** Sets the configured path to the audio source. */
  setAudioFile(path: string): void {
    this._audioFile = path;
    // In Java, this reads the file to get numChannels/audioDuration.
    // In TS, caller must set these manually or we leave them at 0.
  }

  /** Returns the num channels stored on the audio clip. */
  getNumChannels(): number {
    return this._numChannels;
  }
  /** Sets the num channels stored on the audio clip. */
  setNumChannels(n: number): void {
    this._numChannels = n;
  }

  /** Returns the recorded full source duration in seconds. */
  getAudioDuration(): number {
    return this._audioDuration;
  }
  /** Sets the recorded full source duration in seconds. */
  setAudioDuration(d: number): void {
    this._audioDuration = d;
  }

  /** Returns the offset into the source file in seconds. */
  getFileStartTime(): number {
    return this._fileStartTime;
  }
  /** Sets the legacy source offset in seconds. Bounded excerpts use {@link editTiming}. */
  setFileStartTime(t: number): void {
    if (this._excerpt && t !== this._fileStartTime)
      throw new RangeError('Trim or slip the excerpt to change its source start.');
    this._fileStartTime = t;
  }

  /** Returns the fade-in duration in seconds. */
  getFadeIn(): number {
    return this._fadeIn;
  }
  /** Sets the fade-in duration in seconds. */
  setFadeIn(t: number): void {
    this._fadeIn = t;
  }

  /**
   * Sets both fade lengths in output seconds. A bounded excerpt must contain both fades.
   * @param context - Authored context used to resolve the clip's timeline position.
   * @param fadeIn - Fade-in duration in output seconds.
   * @param fadeOut - Fade-out duration in output seconds.
   * @param clock - Effective playback clock used to validate a synced pass.
   * @throws If either value is not finite and nonnegative or the fades exceed a bounded pass.
   */
  editFades(
    context: TimeContext,
    fadeIn: number,
    fadeOut: number,
    clock = context.getTempoMap(),
  ): void {
    const start = this.getStartTime().toBeats(context);
    const seconds = this._excerpt
      ? this._excerpt.mode === 'original'
        ? this._excerpt.endSeconds - this._fileStartTime
        : sourceDeltaAtEdge(clock, start, start + this.getTimelineDurationBeats(context, clock))
      : Infinity;
    validateAudioClipFades(fadeIn, fadeOut, seconds);
    this._fadeIn = fadeIn;
    this._fadeOut = fadeOut;
  }

  /** Returns the fade-in gain curve. */
  getFadeInType(): FadeType {
    return this._fadeInType;
  }
  /** Sets the fade-in gain curve. */
  setFadeInType(ft: FadeType): void {
    this._fadeInType = ft;
  }

  /** Returns the fade-out duration in seconds. */
  getFadeOut(): number {
    return this._fadeOut;
  }
  /** Sets the fade-out duration in seconds. */
  setFadeOut(t: number): void {
    this._fadeOut = t;
  }

  /** Returns the fade-out gain curve. */
  getFadeOutType(): FadeType {
    return this._fadeOutType;
  }
  /** Sets the fade-out gain curve. */
  setFadeOutType(ft: FadeType): void {
    this._fadeOutType = ft;
  }

  /** Reports whether the audio clip repeats playback within the object duration. */
  isLooping(): boolean {
    return this._looping;
  }
  /** Sets the looping stored on the audio clip. */
  setLooping(context: TimeContext | null, looping: boolean): void {
    this._looping = looping;
    if (!this._excerpt && !looping && context && this._audioDuration > 0) {
      const start = this._startTimePosition.toBeats(context);
      const durLimitBeats =
        edgeForSourceDelta(context, start, Math.max(0, this._audioDuration - this._fileStartTime)) -
        start;
      const durBeats = this._durationUnit.toBeats(context);
      if (durBeats > durLimitBeats) {
        this._durationUnit = beatsToDuration(
          durLimitBeats,
          this._durationUnit.getTimeBase(),
          context,
        );
      }
    }
  }

  // ─── XML Serialization ───

  /** Serializes the audio clip and its persisted settings to a new Blue XML element. */
  saveAsXML(_objRefMap?: ObjRefSaveMap): Element {
    const root = new Element('audioClip');

    root.addElement('name').setText(this._name);
    root.addElement('audioFile').setText(this._audioFile);
    root.addElement(writeInt('numChannels', this._numChannels));
    root.addElement(writeDouble('audioDuration', this._audioDuration));
    root.addElement(writeDouble('fileStart', this._fileStartTime));
    root.addElement(this._startTimePosition.saveAsXML().setName('startTime'));
    root.addElement(this._durationUnit.saveAsXML().setName('subjectiveDuration'));
    if (this._excerpt) {
      const timing = root.addElement('audioTiming');
      timing.setAttribute('version', '1');
      timing.setAttribute('mode', this._excerpt.mode);
      timing.setAttribute('endSeconds', String(this._excerpt.endSeconds));
      if (this._excerpt.sourceBpm !== undefined)
        timing.setAttribute('sourceBpm', String(this._excerpt.sourceBpm));
    }
    root.addElement(writeDouble('fadeIn', this._fadeIn));
    root.addElement('fadeInType').setText(this._fadeInType);
    root.addElement(writeDouble('fadeOut', this._fadeOut));
    root.addElement('fadeOutType').setText(this._fadeOutType);
    root.addElement(writeBoolean('looping', this._looping));
    root.addElement('backgroundColor').setText(this._color.toString());

    return root;
  }

  /** Reconstructs the audio clip from its Blue XML element, using the supplied diagnostic context when provided. */
  static loadFromXML(
    data: Element,
    providedContext?: XmlLoadContext,
    sink?: XmlDiagnosticSink,
  ): AudioClip {
    const context = providedContext ?? new XmlLoadContext(data);
    checkRoot(data, 'audioClip', context);
    checkShape(
      data,
      [],
      [
        'name',
        'audioFile',
        'numChannels',
        'audioDuration',
        'fileStart',
        'startTime',
        'start',
        'subjectiveDuration',
        'duration',
        'fadeIn',
        'fadeInType',
        'fadeOut',
        'fadeOutType',
        'looping',
        'backgroundColor',
        'audioTiming',
      ],
      context,
    );
    const clip = new AudioClip();
    const nonnegative = (node: Element): number => {
      const value = readDouble(node, context);
      if (value < 0)
        throw context.at(node).error({
          code: 'value',
          value: node.getTextString(),
          message: 'Audio durations and fades must be nonnegative.',
          recovery: 'Supply a nonnegative value.',
        });
      return value;
    };
    const readPosition = (node: Element): TimePosition => {
      if (node.getAttribute('type') === 'beats') {
        checkShape(node, ['type'], [], context, [], true);
        return TimePosition.beats(parseXmlNumber(node.getTextString(), context.at(node)));
      }
      return node.hasAttribute('type')
        ? TimePosition.loadFromXML(node, context)
        : TimePosition.beats(readDouble(node, context));
    };
    const readDuration = (node: Element): TimeDuration => {
      if (node.getAttribute('type') === 'beats') {
        checkShape(node, ['type'], [], context, [], true);
        const value = parseXmlNumber(node.getTextString(), context.at(node));
        if (value < 0)
          throw context.at(node).error({
            code: 'value',
            value: node.getTextString(),
            message: 'Audio duration must be nonnegative.',
            recovery: 'Supply a nonnegative duration.',
          });
        return TimeDuration.beats(value);
      }
      return node.hasAttribute('type')
        ? TimeDuration.loadFromXML(node, context)
        : TimeDuration.beats(nonnegative(node));
    };
    for (const node of data.getElements()) {
      switch (node.getName()) {
        case 'name':
          clip._name = readText(node, context);
          break;
        case 'audioFile':
          clip._audioFile = readText(node, context);
          break;
        case 'numChannels':
          clip._numChannels = readInt(node, context, 0, 2147483647);
          break;
        case 'audioDuration':
          clip._audioDuration = nonnegative(node);
          break;
        case 'fileStart':
          clip._fileStartTime = nonnegative(node);
          break;
        case 'fadeIn':
          clip._fadeIn = nonnegative(node);
          break;
        case 'fadeOut':
          clip._fadeOut = nonnegative(node);
          break;
        case 'backgroundColor':
          clip._color = readInt(node, context, -2147483648, 2147483647);
          break;
        case 'looping':
          clip._looping = readBoolean(node, context);
          break;
        case 'fadeInType':
        case 'fadeOutType': {
          const token = readText(node, context);
          // Uppercase enum identifiers were emitted by existing TypeScript fixtures.
          const fade =
            fadeTypeFromString(token) ??
            (Object.keys(FadeType).includes(token)
              ? FadeType[token as keyof typeof FadeType]
              : undefined);
          if (!fade)
            throw context.at(node).error({
              code: 'value',
              value: token,
              message: 'Unknown audio fade type.',
              recovery: 'Choose a supported fade envelope.',
            });
          clip[node.getName() === 'fadeInType' ? '_fadeInType' : '_fadeOutType'] = fade;
          break;
        }
      }
    }
    const start = data.getElement('startTime');
    const oldStart = data.getElement('start');
    if (start) clip._startTimePosition = readPosition(start);
    if (oldStart) {
      const value = TimePosition.beats(readDouble(oldStart, context));
      if (start && !value.equals(clip._startTimePosition))
        throw context.at(oldStart).error({
          code: 'conflict',
          message: 'Audio start aliases disagree.',
          recovery: 'Make both start forms agree.',
        });
      clip._startTimePosition = value;
    }
    const duration = data.getElement('subjectiveDuration');
    const oldDuration = data.getElement('duration');
    if (duration) clip._durationUnit = readDuration(duration);
    if (oldDuration) {
      const value = TimeDuration.beats(nonnegative(oldDuration));
      if (duration && !value.equals(clip._durationUnit))
        throw context.at(oldDuration).error({
          code: 'conflict',
          message: 'Audio duration aliases disagree.',
          recovery: 'Make both duration forms agree.',
        });
      clip._durationUnit = value;
    }
    const timing = data.getElement('audioTiming');
    if (timing) {
      checkShape(timing, ['version', 'mode', 'endSeconds', 'sourceBpm'], [], context);
      const at = context.at(timing);
      const fail = (member: string, message: string) =>
        at.error({
          code: 'value',
          member,
          message,
          recovery: 'Correct the AudioClip excerpt settings before reopening the resource.',
        });
      if (timing.getAttribute('version') !== '1')
        throw fail('@version', 'Unsupported or missing AudioClip timing version.');
      const mode = timing.getAttribute('mode');
      if (mode !== 'original' && mode !== 'sync')
        throw fail('@mode', 'AudioClip mode must be original or sync.');
      const endSeconds = parseXmlNumber(timing.getAttribute('endSeconds') ?? '', at, '@endSeconds');
      const sourceBpm = timing.hasAttribute('sourceBpm')
        ? parseXmlNumber(timing.getAttribute('sourceBpm')!, at, '@sourceBpm')
        : undefined;
      if (sourceBpm === undefined ? mode === 'sync' : sourceBpm <= 0)
        throw fail('@sourceBpm', 'Source BPM must be positive and is required for Sync.');
      if (endSeconds <= clip._fileStartTime)
        throw fail('@endSeconds', 'Source end must be later than fileStart.');
      const excerpt: AudioClipExcerpt = {
        mode,
        endSeconds,
        ...(sourceBpm === undefined ? {} : { sourceBpm }),
      };
      try {
        const expected = excerptDuration(clip._fileStartTime, excerpt);
        const base = expected.getTimeBase();
        const value =
          base === TimeBase.BEATS ? expected.getCsoundBeats() : expected.getTotalSeconds();
        const actual =
          base === TimeBase.BEATS
            ? clip._durationUnit.getCsoundBeats()
            : clip._durationUnit.getTotalSeconds();
        if (
          (!duration && !oldDuration) ||
          clip._durationUnit.getTimeBase() !== base ||
          Math.abs(actual - value) > Math.max(1e-9, 8 * Number.EPSILON * Math.abs(value))
        )
          throw new RangeError(
            'Subjective duration must match the derived excerpt duration and unit.',
          );
        if (mode === 'original') validateAudioClipFades(clip._fadeIn, clip._fadeOut, value);
        clip._durationUnit = expected;
        clip._excerpt = excerpt;
      } catch (error) {
        throw fail('subjectiveDuration', (error as Error).message);
      }
    }
    return providedContext ? clip : requireXmlValue(context.result(clip), sink);
  }

  // ─── Helpers ───

  /** Returns the clip's hash code for the model's identity tracking. */
  hashCode(): number {
    return this._cloneSourceHashCode || 0;
  }
}
