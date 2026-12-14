// SPDX-License-Identifier: GPL-3.0-or-later
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

// Keep the existing sign-offs in their owning task lists. A missing or
// renamed task needs review, just like an unchecked one.
const qualification = {
  '129-shared-score-clips-playback': ['T043', 'T046'],
  '130-live-mixer-effects': ['T038', 'T040', 'T046'],
  '131-dynamic-orchestra-crud': ['T061', 'T062', 'T063', 'T080', 'T081', 'T085'],
  '132-dynamic-mixer-routing': [
    'T066',
    'T067',
    'T068',
    'T074',
    'T075',
    'T076',
    'T082',
    'T083',
    'T084',
    'T085',
    'T086',
    'T087',
  ],
};

export function desktopAudioBlockers(
  version,
  readTasks = (spec) =>
    readFileSync(join(import.meta.dirname, '..', 'specs', spec, 'tasks.md'), 'utf8'),
) {
  if (version !== '3.0.0') return [];
  const blockers = [];
  for (const [spec, required] of Object.entries(qualification)) {
    const tasks = [...readTasks(spec).matchAll(/^- \[([ xX])\] (T\d+)\b/gm)];
    const pending = required.filter((id) => {
      const rows = tasks.filter(([, , task]) => task === id);
      return rows.length !== 1 || rows[0][1] === ' ';
    });
    if (pending.length) blockers.push(`specs/${spec}/tasks.md (${pending.join(', ')})`);
  }
  return blockers;
}
