import { enterSharedScoreInstance } from '../score/runtime-score-provenance';
import { withSoundOccurrences, withSoundOccurrencesAsync } from './sound-occurrences';
/**
 * Instance — references a SoundObject from the SoundObjectLibrary.
 * Mirrors the Java Instance class.
 *
 * Delegates note generation to the referenced SoundObject, then applies
 * its own note processor chain and time behavior.
 */
import { AbstractSoundObject } from './abstract-sound-object';
import { NoteList } from './note-list';
import { TimeContext } from '../time/time-context';
import { CompileData } from '../compile-data';
import { Element } from '../serialization/xml-reader';
import { XmlLoadContext, requireXmlValue, type XmlDiagnosticSink } from '../serialization/xml-load';
import { checkShape } from '../utilities/xml';
import { BASIC_SOUND_OBJECT_CHILDREN } from './sound-object-utilities';
import { ObjRefSaveMap, ObjRefLoadMap } from '../serialization/obj-ref-map';
import { SoundObject } from './sound-object';
import { TimeBehavior } from './time-behavior';
import { initBasicFromXML, getBasicXML } from './sound-object-utilities';
import { applyTimeBehavior, normalizeNoteList, setScoreStart } from '../utilities/score';
import type {
  ScoreGenerationOptions,
  ScoreNormalizationOrigin,
} from '../score/score-generation-options';
import { markTrackInstrumentTargets } from '../score/score-generation-options';
import { getTrackPlacementForSoundObject } from './sound-object-registry';
import { containsSound, isSoundInstrumentDeferred } from './sound-occurrences';

export class Instance extends AbstractSoundObject {
  private _soundObject: SoundObject | null = null;
  private _libraryId = '';

  /** Creates a default instance or copies a supplied instance. */
  constructor(other?: Instance) {
    super();
    this.setName('Instance: ');
    if (other) {
      this.copyFrom(other);
      this._libraryId = other._libraryId;
      // Note: _soundObject reference is shared (same as Java copy constructor)
      this._soundObject = other._soundObject;
    }
  }

  /** Returns the sound object stored on the linked sound-object instance. */
  getSoundObject(): SoundObject | null {
    return this._soundObject;
  }
  /** Rebinds or clears the target while preserving the Instance's presentation. */
  setSoundObject(sObj: SoundObject | null): void {
    this._soundObject = sObj;
  }

  /** Returns the library ID stored on the linked sound-object instance. */
  getLibraryId(): string {
    return this._libraryId;
  }
  /** Sets the library ID stored on the linked sound-object instance. */
  setLibraryId(id: string): void {
    this._libraryId = id;
  }

  override generateForCSD(
    context: TimeContext,
    compileData: CompileData,
    startTime: number,
    endTime: number,
    options?: ScoreGenerationOptions,
  ): NoteList {
    return withSoundOccurrences(
      compileData,
      0,
      this._startTime.toBeats(context) + startTime,
      endTime > startTime ? this._startTime.toBeats(context) + endTime : -1,
      () => {
        if (!this._soundObject) {
          return new NoteList();
        }

        const normalizationOrigin: ScoreNormalizationOrigin = {
          owner: this._soundObject,
          allowRangeOrigin:
            this.getTimeBehavior() === TimeBehavior.NONE &&
            this.getNoteProcessorChain().getProcessors().length === 0,
        };
        const sourceOptions: ScoreGenerationOptions = {
          ...options,
          normalizationOrigin,
          deferFileSeek:
            options?.deferFileSeek ||
            (isSoundInstrumentDeferred(compileData) && containsSound(this._soundObject)),
          beatOrigin:
            (options?.beatOrigin ?? 0) +
            this._startTime.toBeats(context) -
            this._soundObject.getStartTime().toBeats(context),
        };
        const fullSoundSource =
          isSoundInstrumentDeferred(compileData) && containsSound(this._soundObject);
        const leaveScope = enterSharedScoreInstance(compileData, this);
        let nl: NoteList;
        try {
          nl = this._soundObject.generateForCSD(
            context,
            compileData,
            fullSoundSource ? 0 : startTime,
            fullSoundSource ? -1 : endTime,
            sourceOptions,
          );
        } finally {
          leaveScope();
        }
        const descriptor = getTrackPlacementForSoundObject(this._soundObject).descriptor;
        markTrackInstrumentTargets(
          nl,
          descriptor?.instrumentTargetBehavior ?? 'none',
          options?.instrumentTargetCollector,
        );

        if (normalizationOrigin.rangeOriginBeats === undefined) {
          normalizeNoteList(nl, true);
        }

        // Apply note processor chain
        const npc = this.getNoteProcessorChain();
        nl = npc.apply(nl);

        // Apply time behavior
        const duration = this._subjectiveDuration.toBeats(context);
        const rpBeats = this._repeatPoint ? this._repeatPoint.toBeats(context) : -1;
        applyTimeBehavior(nl, this.getTimeBehavior(), duration, rpBeats);
        setScoreStart(nl, this._startTime.toBeats(context));

        return nl;
      },
    );
  }

  /** Generates the linked sound-object instance’s Csound notes, awaiting asynchronous generators or processors through the compile context. */
  async generateForCSDAsync(
    context: TimeContext,
    compileData: CompileData,
    startTime: number,
    endTime: number,
    options?: ScoreGenerationOptions,
  ): Promise<NoteList> {
    return withSoundOccurrencesAsync(
      compileData,
      0,
      this._startTime.toBeats(context) + startTime,
      endTime > startTime ? this._startTime.toBeats(context) + endTime : -1,
      async () => {
        if (!this._soundObject) {
          return new NoteList();
        }

        const normalizationOrigin: ScoreNormalizationOrigin = {
          owner: this._soundObject,
          allowRangeOrigin:
            this.getTimeBehavior() === TimeBehavior.NONE &&
            this.getNoteProcessorChain().getProcessors().length === 0,
        };
        const sourceOptions: ScoreGenerationOptions = {
          ...options,
          normalizationOrigin,
          deferFileSeek:
            options?.deferFileSeek ||
            (isSoundInstrumentDeferred(compileData) && containsSound(this._soundObject)),
          beatOrigin:
            (options?.beatOrigin ?? 0) +
            this._startTime.toBeats(context) -
            this._soundObject.getStartTime().toBeats(context),
        };
        const fullSoundSource =
          isSoundInstrumentDeferred(compileData) && containsSound(this._soundObject);
        const leaveScope = enterSharedScoreInstance(compileData, this);
        let nl: NoteList;
        try {
          nl = this._soundObject.generateForCSDAsync
            ? await this._soundObject.generateForCSDAsync(
                context,
                compileData,
                fullSoundSource ? 0 : startTime,
                fullSoundSource ? -1 : endTime,
                sourceOptions,
              )
            : this._soundObject.generateForCSD(
                context,
                compileData,
                fullSoundSource ? 0 : startTime,
                fullSoundSource ? -1 : endTime,
                sourceOptions,
              );
        } finally {
          leaveScope();
        }
        const descriptor = getTrackPlacementForSoundObject(this._soundObject).descriptor;
        markTrackInstrumentTargets(
          nl,
          descriptor?.instrumentTargetBehavior ?? 'none',
          options?.instrumentTargetCollector,
        );

        if (normalizationOrigin.rangeOriginBeats === undefined) {
          normalizeNoteList(nl, true);
        }
        const npc = this.getNoteProcessorChain();
        nl = await npc.applyAsync(nl, compileData);
        const duration = this._subjectiveDuration.toBeats(context);
        const rpBeats = this._repeatPoint ? this._repeatPoint.toBeats(context) : -1;
        applyTimeBehavior(nl, this.getTimeBehavior(), duration, rpBeats);
        setScoreStart(nl, this._startTime.toBeats(context));

        return nl;
      },
    );
  }

  override saveAsXML(objRefMap?: ObjRefSaveMap): Element {
    const elem = getBasicXML(this, 'blue.soundObject.Instance');

    const refElem = elem.addElement('soundObjectReference');
    if (this._soundObject && objRefMap) {
      refElem.setAttribute('soundObjectLibraryID', objRefMap.getId(this._soundObject));
    } else {
      refElem.setAttribute('soundObjectLibraryID', this._libraryId || 'null');
    }

    return elem;
  }

  /** Reconstructs the linked sound-object instance from its Blue XML element, using the supplied diagnostic context when provided. */
  static loadFromXML(
    data: Element,
    objRefMap?: ObjRefLoadMap,
    context?: XmlLoadContext,
    sink?: XmlDiagnosticSink,
  ): Instance {
    const ctx = context ?? new XmlLoadContext(data);
    const type = data.getAttribute('type');
    if (
      data.getName() !== 'soundObject' ||
      type === null ||
      !['Instance', 'blue.soundObject.Instance'].includes(type)
    )
      throw ctx.at(data).error({
        code: 'type',
        member: '@type',
        value: type ?? '',
        message: 'Unsupported Instance type.',
        recovery: 'Supply a supported concrete SoundObject type.',
      });
    checkShape(data, ['type'], [...BASIC_SOUND_OBJECT_CHILDREN, 'soundObjectReference'], ctx);
    const obj = new Instance();
    initBasicFromXML(obj, data, ctx);

    const refNode = data.getElement('soundObjectReference');
    if (!refNode)
      throw ctx.error({
        code: 'cardinality',
        member: 'soundObjectReference',
        message: 'Instance requires a reference declaration.',
        recovery: 'Supply an explicit library reference or null sentinel.',
      });
    checkShape(refNode, ['soundObjectLibraryID'], [], ctx);
    const id = refNode.getAttribute('soundObjectLibraryID');
    if (id === null || id.length === 0)
      throw ctx.at(refNode).error({
        code: 'value',
        member: '@soundObjectLibraryID',
        value: id ?? '',
        message: 'Missing instance library reference ID.',
        recovery: 'Supply a nonempty reference ID or null sentinel.',
      });
    if (id !== 'null') {
      const link = objRefMap?.resolve(id);
      if (!link)
        throw ctx.at(refNode).error({
          code: 'reference',
          value: id,
          message: 'Instance dependency is unresolved.',
          recovery: 'Load this resource with an accepted library reference map before insertion.',
        });
      obj._libraryId = link.id;
      obj._soundObject = link.object as SoundObject;
    }

    return context ? obj : requireXmlValue(ctx.result(obj), sink);
  }

  override deepCopy(): SoundObject {
    const copy = new Instance(this);
    return copy;
  }
}
