// SPDX-License-Identifier: GPL-3.0-or-later
// Isolated historical panel. No file picker, preload, engine or live project.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { information } from './information.mjs';
import { captureRenderer } from './renderer.mjs';

const xml = readFileSync(new URL('../../fixtures/properties-audit.blue', import.meta.url), 'utf8');

await captureRenderer(
  () => information(xml, 'properties-audit.blue'),
  async (page, dir) => {
    async function shot(panel) {
      await page.mouse.move(0, 0);
      await page.evaluate(async () => {
        await document.fonts.ready;
      });
      await page.screenshot({ path: join(dir, panel + '.png'), animations: 'disabled' });
    }
    const field = (name) => page.getByRole('textbox', { name, exact: true });
    assert.equal(await field('Title').inputValue(), 'Night Signals');
    assert.equal(await field('Author').inputValue(), 'Blue Studio');
    assert.match(
      await page.getByPlaceholder('Project notes').inputValue(),
      /four beats of silence\.$/,
    );
    await shot('Properties');
    await page.getByRole('button', { name: 'Realtime', exact: true }).click();
    await page.getByText('Advanced Settings', { exact: true }).waitFor();
    const advanced = page.locator('textarea');
    assert.equal(await advanced.inputValue(), '-m0\n-d');
    await advanced.evaluate((el) => {
      for (let parent = el.parentElement; parent; parent = parent.parentElement) {
        if (getComputedStyle(parent).overflowY === 'auto') parent.scrollTop = parent.scrollHeight;
      }
    });
    await shot('Realtime');
  },
  { small: [690, 780], fixture: xml },
);
