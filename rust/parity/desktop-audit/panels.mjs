// SPDX-License-Identifier: GPL-3.0-or-later
// Isolated panels at their nominal dock width or height, with no device or interpreter.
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
import Clips from './components/workbench/panels/ClipsPanel';
import Orchestra from './components/workbench/panels/OrchestraPanel';
import History from './components/workbench/panels/UndoHistoryPanel';
import Midi from './components/workbench/panels/MidiInputPanel';
import SoundFont from './components/workbench/panels/tools/SoundFontViewerPanel';
import Console from './components/workbench/panels/repl-console/ReplConsolePanel';
const result=readProjectXml(${JSON.stringify(xml)});
if (!result.ok) throw new Error(JSON.stringify(result));
const snapshot=createProjectEditorSnapshot(result.value,null,23,'sine');
useProjectStore.getState().setProjectInfo(snapshot);
acceptProjectDocumentRevision(23,0);
useProjectStore.getState().refreshFromCanonical(snapshot,false);
const panels={Clips,Orchestra,History,Midi,SoundFont,Console};
const root=createRoot(document.getElementById('root'));
window.showPanel=(name)=>{
 const Panel=panels[name];
 const width=['History','Midi','SoundFont'].includes(name)?310:'100%';
 const height=name==='Console'?245:'100vh';
 root.render(<div style={{width,height}}>{name==='Console'?<Console language="python"/>:<Panel/>}</div>);
};
`,
  async (page, dir) => {
    for (const [panel, text] of [
      ['SoundFont', 'No SoundFont selected'],
      ['History', 'No edits yet.'],
      ['Midi', 'Key Mapping'],
      ['Console', '>>>'],
      ['Clips', 'Create Scene'],
      ['Orchestra', '1 instruments'],
    ]) {
      await page.evaluate((name) => window.showPanel(name), panel);
      await page.getByText(text, { exact: true }).first().waitFor();
      if (panel === 'History') {
        for (const name of ['Undo', 'Redo'])
          assert(await page.getByRole('button', { name, exact: true }).isDisabled());
      }
      if (panel === 'Midi') await page.getByText('Vel Mapping', { exact: true }).waitFor();
      if (panel === 'SoundFont')
        await page.getByText('Choose or drop an .sf2 file to inspect', { exact: true }).waitFor();
      if (panel === 'Console') assert(await page.getByRole('textbox').isDisabled());
      await page.evaluate(async () => {
        await document.fonts.ready;
      });
      await page.screenshot({ path: join(dir, panel + '.png'), animations: 'disabled' });
    }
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
