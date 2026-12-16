import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { collectReferencedTuningProcessors, parseScalaScale, type BlueData } from '@blue/data';

export function resolveCliTuningScales(project: BlueData): void {
  for (const processor of collectReferencedTuningProcessors(project, 'performance')) {
    const { filename } = processor.getScaleReference()!;
    const source = path.isAbsolute(filename)
      ? filename
      : path.join(os.homedir(), '.blue', 'scl', filename);
    try {
      processor.resolveScale(parseScalaScale(fs.readFileSync(source, 'utf8')));
    } catch (error) {
      throw new Error('Cannot resolve tuning scale ' + source + ': ' + String(error));
    }
  }
}
