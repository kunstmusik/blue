// SPDX-License-Identifier: GPL-3.0-or-later
// Isolated historical panel. No file picker, preload, engine or live project.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { captureRenderer } from './renderer.mjs';

const xml = readFileSync(new URL('../../fixtures/properties-audit.blue', import.meta.url), 'utf8');

await captureRenderer(
  () => `
import React from 'react';
import {createRoot} from 'react-dom/client';
import '@fontsource/roboto/400.css';
import '@fontsource/roboto/500.css';
import '@fontsource/roboto/700.css';
import './styles/index.css';
import {readProjectXml} from '@blue/data';
import {createProjectEditorSnapshot} from '../shared/project-editor';
import {useProjectStore} from './stores/project-store';
import ProjectPropertiesPanel from './components/workbench/panels/ProjectPropertiesPanel';
const project = readProjectXml(${JSON.stringify(xml)});
if (!project.ok) throw new Error(JSON.stringify(project));
const snapshot = createProjectEditorSnapshot(project.value,'properties-audit.blue',23,'study');
useProjectStore.getState().setProjectInfo(snapshot);
createRoot(document.getElementById('root')).render(<div style={{height:'100vh'}}><ProjectPropertiesPanel/></div>);
`,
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
