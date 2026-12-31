// SPDX-License-Identifier: GPL-3.0-or-later
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { captureRenderer } from './renderer.mjs';

const xml = readFileSync(new URL('../../fixtures/sine.blue', import.meta.url), 'utf8');
await captureRenderer(
  () => `
import React from 'react';
import { createRoot } from 'react-dom/client';
import '@fontsource/roboto/400.css';
import '@fontsource/roboto/500.css';
import '@fontsource/roboto/700.css';
import './styles/index.css';
import { readProjectXml } from '@blue/data';
import { createProjectEditorSnapshot } from '../shared/project-editor';
import { acceptProjectDocumentRevision, useProjectStore } from './stores/project-store';
import ScorePanel from './components/workbench/panels/ScorePanel';
import { ColorPickerPopover } from './components/ColorPicker';
const result = readProjectXml(${JSON.stringify(xml)});
if (!result.ok) throw new Error(JSON.stringify(result));
const snapshot = createProjectEditorSnapshot(result.value, null, 23, 'sine');
useProjectStore.getState().setProjectInfo(snapshot);
acceptProjectDocumentRevision(23, 0);
useProjectStore.getState().refreshFromCanonical(snapshot, false);
const items = useProjectStore.getState().score.layerGroups[0].layers[0].items;
if (items.length !== 1 || items[0].name !== 'Sine Phrase' ||
    items[0].startBeats !== 0 || items[0].durationBeats !== 2) throw new Error('Unexpected score');
const root = createRoot(document.getElementById('root'));

const score = <div style={{height:'100vh'}}><ScorePanel/></div>;
window.showColor = () => {
  const x = innerWidth / 2, y = innerHeight / 2 - 140;
  const unexpected = () => { throw new Error('Color draft changed'); };
  root.render(<>{score}<ColorPickerPopover open focusOnOpen value="#467db6"
    anchor={{left:x,right:x,top:y,bottom:y}} onChange={unexpected} onClose={unexpected}/></>);
};
root.render(score);
`,
  async (page, dir) => {
    const save = async (panel) => {
      await page.evaluate(async () => {
        await document.fonts.ready;
      });
      await page.screenshot({ path: join(dir, panel + '.png'), animations: 'disabled' });
    };
    await page.getByText('Layer 1', { exact: true }).waitFor();
    await page.getByTitle('Ruler configuration', { exact: true }).click();
    const ruler = page.getByRole('dialog', { name: 'Ruler Configuration' });
    await ruler.waitFor();
    assert.equal(await ruler.getByRole('checkbox', { name: 'Enabled' }).isChecked(), false);
    await save('Ruler');
    await ruler.getByRole('button', { name: 'Cancel' }).click();
    await page.evaluate(() => window.dispatchEvent(new Event('blue-edit-tempo-map')));
    const tempo = page.getByRole('dialog', { name: 'Edit Tempo Map' });
    const bpm = tempo.getByLabel('Tempo BPM for tempo point 1', { exact: true });
    await bpm.fill('105');
    assert.equal(await bpm.inputValue(), '105');
    assert(await bpm.evaluate((e) => e === document.activeElement));
    await save('Tempo');
    await tempo.getByRole('button', { name: 'Cancel' }).click();
    await tempo.waitFor({ state: 'hidden' });
    await save('Closed');
    await page.evaluate(() => window.dispatchEvent(new Event('blue-edit-meter-map')));
    const meter = page.getByRole('dialog', { name: 'Edit Time Signature Map' });
    const signature = meter.getByLabel('Time signature for entry 1', { exact: true });
    await signature.fill('9/8');
    assert.equal(await signature.inputValue(), '9/8');
    assert(await signature.evaluate((e) => e === document.activeElement));
    await save('Meter');
    await meter.getByRole('button', { name: 'Cancel' }).click();
    await meter.waitFor({ state: 'hidden' });
    await page.evaluate(() => window.showColor());
    const focused = (color) =>
      page
        .getByRole('button', { name: 'Set color ' + color })
        .evaluate((e) => e === document.activeElement);
    await page.getByRole('button', { name: 'Set color #ef4444' }).waitFor();
    assert(await focused('#ef4444'));
    await page.keyboard.press('Tab');
    assert(await focused('#f97316'));
    await save('Color');
  },
  {
    fixture: xml,
    minify: false,
    scenarios: [
      ['wide', 1200, 768, 100],
      ['small', 900, 650, 120],
      ['small-100', 900, 650, 100],
    ],
  },
);
