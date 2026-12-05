import type { NoteProcessorChain } from '../note-processors/note-processor-chain';
import { TuningProcessor } from '../note-processors/tuning-processor';
import { BlueData } from '../blue-data';
import { FrozenSoundObject } from '../sound-objects/frozen-sound-object';
import { Instance } from '../sound-objects/instance';
import type { SoundObject } from '../sound-objects/sound-object';
import { PatternLayer } from './patterns/pattern-layer';

/**
 * Visit each score container, clip and SoundObject once by identity, following
 * instance, pattern and frozen references. A project includes library and Live
 * roots. Callers should leave the graph structure intact during traversal.
 */
export function visitScoreGraph(root: BlueData | SoundObject, visit: (node: object) => void): void {
  walkScoreGraph(root, visit, true);
}

function walkScoreGraph(
  root: BlueData | SoundObject,
  visit: (node: object) => void,
  includeInventory: boolean,
): void {
  const seen = new Set<object>();
  const walk = (node: object | null | undefined): void => {
    if (!node || seen.has(node)) return;
    seen.add(node);
    visit(node);
    if (Array.isArray(node)) {
      for (const child of node) walk(child);
    }
    if (node instanceof Instance || node instanceof PatternLayer) walk(node.getSoundObject());
    if (includeInventory && node instanceof FrozenSoundObject) walk(node.getFrozenSoundObject());
  };

  if (root instanceof BlueData) {
    walk(root.getScore());
    if (!includeInventory) return;
    for (const object of root.getSoundObjectLibrary().getAllObjects()) walk(object);
    const bins = root.getLiveData().getLiveObjectBins();
    for (let column = 0; column < bins.getColumnCount(); column++) {
      for (let row = 0; row < bins.getRowCount(); row++) {
        walk(bins.getLiveObject(column, row)?.getSoundObject());
      }
    }
  } else {
    walk(root);
  }
}

/**
 * Collect unique processors that still require a referenced Scala scale from the host.
 *
 * @param root Project or individual SoundObject to traverse.
 * @param scope Inventory includes library, Live and frozen originals. Performance follows
 * the Score for a project or the supplied SoundObject for an individual performance.
 */
export function collectReferencedTuningProcessors(
  root: BlueData | SoundObject,
  scope: 'inventory' | 'performance' = 'inventory',
): TuningProcessor[] {
  const found = new Set<TuningProcessor>();
  walkScoreGraph(
    root,
    (node) => {
      if (!('getNoteProcessorChain' in node) || typeof node.getNoteProcessorChain !== 'function')
        return;
      const chain: NoteProcessorChain = node.getNoteProcessorChain();
      for (const processor of chain.getProcessors()) {
        if (processor instanceof TuningProcessor && processor.getScaleReference())
          found.add(processor);
      }
    },
    scope === 'inventory',
  );
  return [...found];
}
