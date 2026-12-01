/**
 * PatternsLayerGroup — a group of PatternLayers.
 * Mirrors the Java PatternsLayerGroup class.
 *
 * PatternsLayerGroup holds multiple PatternLayers and a patternBeatsLength
 * that determines the duration of each pattern step. During CSD generation,
 * each PatternLayer repeats its SoundObject at active pattern positions.
 */
import { PatternLayer } from './pattern-layer';
import type { CopyMode } from '../../deep-copyable';
import { LayerGroup } from '../../score/layers/layer-group';
import { NoteProcessorChain } from '../../note-processors/note-processor-chain';
import { NoteList } from '../../sound-objects/note-list';
import { TimeContext } from '../../time/time-context';
import { CompileData } from '../../compile-data';
import {
  XmlLoadContext,
  requireXmlValue,
  type XmlDiagnosticSink,
} from '../../serialization/xml-load';
import { checkRoot, checkShape, readInt } from '../../utilities/xml';
import { Element } from '../../serialization/xml-reader';
import { ObjRefSaveMap, ObjRefLoadMap } from '../../serialization/obj-ref-map';
import {
  normalizeScoreGenerationOptions,
  type ScoreGenerationOptionsOrSolo,
} from '../score-generation-options';
import {
  withSoundOccurrences,
  withSoundOccurrencesAsync,
} from '../../sound-objects/sound-occurrences';
import { applyNoteProcessorChainAsync } from '../../utilities/score';

export class PatternsLayerGroup extends Array<PatternLayer> implements LayerGroup<PatternLayer> {
  /** Uses plain arrays for derived operations such as slicing or mapping. */
  static get [Symbol.species](): ArrayConstructor {
    return Array;
  }

  private _name = 'Patterns Layer Group';
  private _patternBeatsLength = 4;
  private _npc = new NoteProcessorChain();

  /** Creates a default patterns layer group or copies a supplied instance. The copy mode controls identity preservation. */
  constructor(other?: PatternsLayerGroup, mode: CopyMode = 'duplication') {
    super();
    if (other) {
      this._name = other._name;
      this._patternBeatsLength = other._patternBeatsLength;
      this._npc = new NoteProcessorChain(other._npc);
      for (const pl of other) {
        this.push(pl.deepCopy(mode));
      }
    }
  }

  // ─── LayerGroup ───

  getName(): string {
    return this._name;
  }
  setName(name: string): void {
    this._name = name;
  }

  /** Returns the pattern beats length stored on the pattern layer group. */
  getPatternBeatsLength(): number {
    return this._patternBeatsLength;
  }
  /** Sets the pattern beats length stored on the pattern layer group. */
  setPatternBeatsLength(length: number): void {
    this._patternBeatsLength = length;
  }

  getNoteProcessorChain(): NoteProcessorChain {
    return this._npc;
  }
  /** Replaces the processor chain used for the group. */
  setNoteProcessorChain(npc: NoteProcessorChain): void {
    this._npc = npc;
  }

  hasSoloLayers(): boolean {
    return this.some((layer) => layer.isSolo());
  }

  generateForCSD(
    context: TimeContext,
    compileData: CompileData,
    startTime: number,
    endTime: number,
    options?: ScoreGenerationOptionsOrSolo,
  ): NoteList {
    return withSoundOccurrences(compileData, startTime, startTime, endTime, () => {
      const noteList = new NoteList();
      const processWithSolo = normalizeScoreGenerationOptions(options).processWithSolo ?? false;

      if (processWithSolo) {
        for (const patternLayer of this) {
          if (patternLayer.isSolo() && !patternLayer.isMuted()) {
            const nl = patternLayer.generateForCSD(
              context,
              compileData,
              startTime,
              endTime,
              this._patternBeatsLength,
            );
            noteList.merge(nl);
          }
        }
      } else {
        for (const patternLayer of this) {
          if (!patternLayer.isMuted()) {
            const nl = patternLayer.generateForCSD(
              context,
              compileData,
              startTime,
              endTime,
              this._patternBeatsLength,
            );
            noteList.merge(nl);
          }
        }
      }

      // Apply note processor chain
      return this._npc.apply(noteList);
    });
  }

  /** Generates notes from active pattern layers, awaiting their score generators and processors. */
  async generateForCSDAsync(
    context: TimeContext,
    compileData: CompileData,
    startTime: number,
    endTime: number,
    options?: ScoreGenerationOptionsOrSolo,
  ): Promise<NoteList> {
    return withSoundOccurrencesAsync(compileData, startTime, startTime, endTime, async () => {
      const notes = new NoteList();
      const processWithSolo = normalizeScoreGenerationOptions(options).processWithSolo ?? false;
      for (const layer of this) {
        if (!layer.isMuted() && (!processWithSolo || layer.isSolo())) {
          notes.merge(
            await layer.generateForCSDAsync(
              context,
              compileData,
              startTime,
              endTime,
              this._patternBeatsLength,
            ),
          );
        }
      }
      return applyNoteProcessorChainAsync(notes, this._npc, compileData);
    });
  }

  saveAsXML(objRefMap?: ObjRefSaveMap): Element {
    const root = new Element('patternsLayerGroup');
    root.setAttribute('name', this._name);
    root.addElement('patternBeatsLength').setText(this._patternBeatsLength.toString());

    const patternsNode = root.addElement('patternLayers');
    for (const layer of this) {
      patternsNode.addElement(layer.saveAsXML(objRefMap));
    }

    root.addElement(this._npc.saveAsXML().setName('noteProcessorChain'));

    return root;
  }

  /** Reconstructs the pattern layer group from its Blue XML element, using the supplied diagnostic context when provided. */
  static loadFromXML(
    data: Element,
    objRefMap?: ObjRefLoadMap,
    providedContext?: XmlLoadContext,
    sink?: XmlDiagnosticSink,
  ): PatternsLayerGroup {
    const context = providedContext ?? new XmlLoadContext(data);
    checkRoot(data, 'patternsLayerGroup', context);
    checkShape(
      data,
      ['name'],
      ['patternBeatsLength', 'patternLayers', 'noteProcessorChain'],
      context,
    );
    const group = new PatternsLayerGroup();

    const name = data.getAttribute('name');
    if (name) group._name = name;

    const nodes = data.getElements();
    while (nodes.hasMoreElements()) {
      const node = nodes.next();
      if (node.getName() === 'patternBeatsLength') {
        group._patternBeatsLength = readInt(node, context, 1);
      } else if (node.getName() === 'patternLayers') {
        checkShape(node, [], ['patternLayer'], context, ['patternLayer']);
        const patternNodes = node.getElements();
        while (patternNodes.hasMoreElements()) {
          const patternNode = patternNodes.next();
          if (patternNode.getName() === 'patternLayer') {
            group.push(PatternLayer.loadFromXML(patternNode, objRefMap, context));
          }
        }
      } else if (node.getName() === 'noteProcessorChain') {
        group._npc = NoteProcessorChain.loadFromXML(node, context);
      }
    }

    return providedContext ? group : requireXmlValue(context.result(group), sink);
  }

  // ─── LayerGroup operations ───

  newLayerAt(index: number): PatternLayer {
    const patternLayer = new PatternLayer();

    const insertIndex = Math.min(Math.max(index, 0), this.length);
    this.splice(insertIndex, 0, patternLayer);

    return patternLayer;
  }

  removeLayers(startIdx: number, endIdx: number): void {
    for (let i = endIdx; i >= startIdx; i--) {
      this.splice(i, 1);
    }
  }

  pushUpLayers(startIdx: number, endIdx: number): void {
    if (startIdx <= 0) return;
    const item = this.splice(startIdx - 1, 1)[0];
    this.splice(endIdx, 0, item);
  }

  pushDownLayers(startIdx: number, endIdx: number): void {
    if (endIdx >= this.length - 1) return;
    const item = this.splice(endIdx + 1, 1)[0];
    this.splice(startIdx, 0, item);
  }

  onLoadComplete(_context: TimeContext): void {
    // No-op for pattern layers
  }

  deepCopy(mode: CopyMode = 'duplication'): PatternsLayerGroup {
    return new PatternsLayerGroup(this, mode);
  }

  /** Get the maximum pattern index across all layers. */
  getMaxPattern(): number {
    let max = 0;
    for (const layer of this) {
      const ms = layer.getPatternData().getMaxSelected();
      if (ms > max) max = ms;
    }
    return max;
  }
}
