// SPDX-License-Identifier: GPL-3.0-or-later
// Electron has no Scripts page or project script-consent flow. Compare the shared
// Project Information panel only. Never install a preload or load script objects.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { information } from './information.mjs';
import { captureRenderer } from './renderer.mjs';

const xml = readFileSync(new URL('../../fixtures/sine.blue', import.meta.url), 'utf8');
await captureRenderer(
  () => information(xml, 'Study.blue'),
  async (page, dir) => {
    const field = (name) => page.getByRole('textbox', { name, exact: true });
    assert.equal(await field('Title').inputValue(), 'Blue Projects Skill Example');
    assert.equal(await field('Author').inputValue(), 'Blue');
    assert.equal(await page.getByRole('button', { name: /Withdraw/ }).count(), 0);
    await page.evaluate(async () => {
      await document.fonts.ready;
    });
    await page.screenshot({ path: join(dir, 'Properties.png'), animations: 'disabled' });
  },
  { fixture: xml },
);
