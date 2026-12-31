// SPDX-License-Identifier: GPL-3.0-or-later
// Feed the same malformed saved layout to the historical workbench store as in GPUI.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { captureRenderer } from './renderer.mjs';

const xml = readFileSync(new URL('../../fixtures/sine.blue', import.meta.url), 'utf8');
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
import {acceptProjectDocumentRevision, useProjectStore} from './stores/project-store';

import 'dockview/dist/styles/dockview.css';
import {DockviewReact} from 'dockview';
import {useWorkbenchStore} from './stores/workbench-store';
import DockviewPanel from './components/workbench/DockviewPanel';
import AuxiliaryTab from './components/workbench/AuxiliaryTab';
const result=readProjectXml(${JSON.stringify(xml)});
if (!result.ok) throw new Error(JSON.stringify(result));
const snapshot=createProjectEditorSnapshot(result.value,null,23,'sine');
useProjectStore.getState().setProjectInfo(snapshot);
acceptProjectDocumentRevision(23,0);
useProjectStore.getState().refreshFromCanonical(snapshot,false);

async function ready({api}) {
  if (api.panels.length) throw Error("expected a clean Dockview");
  const store=useWorkbenchStore.getState();
  store.setApi(api);
  await store.loadLayout('{');
  window.recovered=api.panels.map(p=>p.id);
}
createRoot(document.getElementById('root')).render(
 <div style={{width:'100vw',height:'100vh'}} className="dv-dockview-theme-abyss">
  <DockviewReact onReady={ready} components={{default:DockviewPanel}} defaultTabComponent={AuxiliaryTab}/>
 </div>);
`,
  async (page, dir) => {
    await page.waitForFunction(() => window.recovered);
    const ids = await page.evaluate(() => window.recovered);
    assert.deepEqual(ids, ['ScoreTopComponent', 'ProjectPropertiesTopComponent']);
    await page.getByText('Layer 1', { exact: true }).first().waitFor();
    await page.evaluate(async () => {
      await document.fonts.ready;
    });
    await page.screenshot({ path: join(dir, 'Restored.png'), animations: 'disabled' });
  },
  {
    minify: false,
    fixture: xml,
    scenarios: [
      ['wide', 1200, 768, 100],
      ['small', 900, 650, 120],
    ],
  },
);
