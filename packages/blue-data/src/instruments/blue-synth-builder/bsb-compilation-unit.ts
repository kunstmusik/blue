import type { Parameter } from '../../automation/parameter';
import type { BSBGraphicInterface } from './bsb-graphic-interface';

/**
 * BSBCompilationUnit — collects replacement values and performs text substitution.
 * Mirrors the Java BSBCompilationUnit class.
 *
 * Each BSB widget's `objectName` becomes a `<key>` → `value` replacement pair.
 * During instrument generation, all `<key>` tokens in the instrument text
 * are replaced with their corresponding values.
 */
export class BSBCompilationUnit {
  private readonly replacementValues: Map<string, string>;

  /** Creates a widget substitution unit, optionally seeded with an existing ordered mapping. */
  constructor(entries?: Iterable<readonly [string, string]>) {
    this.replacementValues = new Map(entries);
  }

  /** Returns the widget replacement entries in the order used by compilation. */
  entries(): IterableIterator<readonly [string, string]> {
    return this.replacementValues.entries();
  }

  /** Associates a widget token key with its replacement text, replacing any previous mapping. */
  addReplacementValue(key: string, value: string): void {
    this.replacementValues.set(key, value);
  }

  /**
   * Replace all `<key>` tokens in the instrument text with their values.
   * Uses simple string replacement (matching Java's TextUtilities.replaceAll).
   */
  replaceBSBValues(instrumentText: string): string {
    let result = instrumentText;
    for (const [key, value] of this.replacementValues) {
      result = result.replaceAll(`<${key}>`, value);
    }
    return result;
  }
}

/** Collect the same widget substitutions for regular CSD generation and live Apply. */
export function collectBSBWidgetReplacements(
  graphic: BSBGraphicInterface,
  parameters: Parameter[],
): BSBCompilationUnit {
  const unit = new BSBCompilationUnit();
  graphic.collectReplacements(unit, parameters);
  return unit;
}
