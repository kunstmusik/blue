// SPDX-License-Identifier: GPL-3.0-or-later
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { captureRenderer } from './renderer.mjs';

const xml = readFileSync(
  new URL('../../../apps/blue/audit/line-focus.blue', import.meta.url),
  'utf8',
);
await captureRenderer(
  () => `
import React from 'react';
import { createRoot } from 'react-dom/client';
import '@fontsource/roboto/400.css';
import '@fontsource/roboto/500.css';
import '@fontsource/roboto/700.css';
import './styles/index.css';
import { readProjectXml } from '@blue/data';
import LineObjectEditor from './components/workbench/panels/score-object/editors/LineObjectEditor';
const result = readProjectXml(${JSON.stringify(xml)});
if (!result.ok) throw new Error(JSON.stringify(result));
const lines = result.value.getScore()[0][0][0].getLines();
if (lines.length !== 2 || lines[0].varName !== 'gain' || lines[1].varName !== 'pan')
  throw new Error('Expected gain and pan');
const editor = {kind:'structured',editorFamily:'LineObject',payload:{lines}};
const unexpected = () => { throw new Error('Traversal edited the lines'); };
createRoot(document.getElementById('root')).render(
  <div style={{height:'100vh'}}><LineObjectEditor document={{editor}} onPatch={unexpected}/></div>
);
`,
  async (page, dir) => {
    await page.getByText('gain', { exact: true }).waitFor();
    await page.getByLabel('gain maximum', { exact: true }).focus();
    await page.keyboard.press('Tab'); // Link first/last points.
    await page.keyboard.press('Tab');
    const color = page.getByRole('button', { name: 'Line 2 color' });
    assert(await color.evaluate((e) => e === document.activeElement));
    await page.getByText('pan', { exact: true }).waitFor();
    await page.evaluate(async () => {
      await document.fonts.ready;
    });
    await page.screenshot({ path: join(dir, 'Line.png'), animations: 'disabled' });
  },
  {
    fixture: xml,
    minify: false,
    scenarios: [
      ['wide', 1200, 768, 100],
      ['small', 900, 650, 120],
    ],
  },
);
