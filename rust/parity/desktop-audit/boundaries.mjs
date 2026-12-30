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
import BlueLivePanel from './components/workbench/panels/BlueLivePanel';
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
window.showLive = () => root.render(<div style={{height:'100vh'}}><BlueLivePanel/></div>);
root.render(<div style={{height:'100vh'}}><ScorePanel/></div>);
`,
  async (page, dir) => {
    await page.getByText('Layer 1', { exact: true }).waitFor();
    await page.getByText('Use Tempo', { exact: true }).waitFor();
    await page.evaluate(async () => {
      await document.fonts.ready;
    });
    await page.screenshot({ path: join(dir, 'Score.png'), animations: 'disabled' });
    await page.evaluate(() => window.showLive());
    await page.getByRole('button', { name: 'Live Space', pressed: true }).waitFor();
    assert.equal(await page.getByLabel('Tempo', { exact: true }).inputValue(), '60');
    assert.equal(await page.getByLabel('Repeat every (quarter-note beats)').inputValue(), '4');
    await page.getByRole('button', { name: 'Repeat', exact: true, pressed: false }).waitFor();
    assert(await page.getByRole('button', { name: 'Trigger Selected', exact: true }).isDisabled());
    assert.equal(await page.locator('[data-blue-live-cell]').count(), 8);
    await page.evaluate(async () => {
      await document.fonts.ready;
    });
    await page.screenshot({ path: join(dir, 'BlueLive.png'), animations: 'disabled' });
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
