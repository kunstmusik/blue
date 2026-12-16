// SPDX-License-Identifier: GPL-3.0-or-later
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const checklistPath = 'docs/desktop-audio-qualification.md';

// A missing or renamed sign-off blocks release just like an unchecked one.
const required = [
  'macos-audio',
  'windows-audio',
  'linux-audio',
  'macos-desktop',
  'windows-desktop',
  'linux-desktop',
  'macos-candidate',
  'windows-candidate',
  'linux-candidate',
  'macos-silent-buffer',
  'macos-missed-clip-launch',
];

export function desktopAudioBlockers(
  version,
  readChecklist = () => readFileSync(join(import.meta.dirname, '..', checklistPath), 'utf8'),
) {
  if (version !== '3.0.0') return [];
  let checklist;
  try {
    checklist = readChecklist();
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
    return [`${checklistPath} (checklist missing)`];
  }
  const rows = [...checklist.matchAll(/^- \[([ xX])\] ([a-z0-9-]+)(?=\s|$)([^\r\n]*)/gm)];
  const pending = required.filter((id) => {
    const matches = rows.filter(([, , rowId]) => rowId === id);
    return (
      matches.length !== 1 ||
      matches[0][1] === ' ' ||
      !/\[Evidence\]\([^\s()#][^\s()]*\)\s*$/.test(matches[0][3])
    );
  });
  return pending.length ? [`${checklistPath} (${pending.join(', ')})`] : [];
}
