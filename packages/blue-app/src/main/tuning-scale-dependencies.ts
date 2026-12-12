import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {
  collectReferencedTuningProcessors,
  parseScalaScale,
  type BlueData,
  type SoundObject,
} from '@blue/data';

export interface TuningDependencyOptions {
  readonly scaleDirectory?: string;
  readonly readFile?: (nativePath: string) => string;
  readonly scope?: 'inventory' | 'performance';
}

export { parseScalaScale } from '@blue/data';

/** Resolve a detached insertion/render candidate; validate every file before changing it. */
export function resolveTuningDependencies(
  candidate: BlueData | SoundObject,
  options: TuningDependencyOptions = {},
): void {
  for (const { processor, scale } of readTuningDependencies(candidate, options))
    processor.resolveScale(scale);
}

/** Check that every referenced scale can be read without changing any processor. */
export function assertTuningDependencies(candidate: SoundObject): void {
  readTuningDependencies(candidate, {});
}

function readTuningDependencies(
  candidate: BlueData | SoundObject,
  options: TuningDependencyOptions,
) {
  const directory = options.scaleDirectory ?? path.join(os.homedir(), '.blue', 'scl');
  const readFile = options.readFile ?? ((nativePath) => fs.readFileSync(nativePath, 'utf8'));
  return collectReferencedTuningProcessors(candidate, options.scope).map((processor) => {
    const reference = processor.getScaleReference()!;
    const nativePath = path.isAbsolute(reference.filename)
      ? reference.filename
      : path.join(directory, reference.filename);
    try {
      return { processor, scale: parseScalaScale(readFile(nativePath)) };
    } catch (error) {
      throw new Error(
        `Unresolved tuning scale ${reference.filename}: ${error instanceof Error ? error.message : String(error)}`,
      );
    }
  });
}

/** Resolve Score dependencies on a disposable copy, preserving the canonical project. */
export function prepareProjectTuningDependencies(
  project: BlueData,
  options?: TuningDependencyOptions,
): BlueData {
  if (collectReferencedTuningProcessors(project, 'performance').length === 0) return project;
  const candidate = project.historyCopy();
  resolveTuningDependencies(candidate, { ...options, scope: 'performance' });
  return candidate;
}
