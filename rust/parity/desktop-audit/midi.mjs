// Renderer-only reference for --midi-import-audit. No devices or picker. A sentinel rejects any commit attempt.
import assert from 'node:assert/strict';
import { join } from 'node:path';
import { captureRenderer } from './renderer.mjs';

await captureRenderer(
  () => `
import React, {useEffect} from 'react';
import {createRoot} from 'react-dom/client';
import '@fontsource/roboto/400.css';
import '@fontsource/roboto/500.css';
import '@fontsource/roboto/700.css';
import './styles/index.css';
import SettingsApp from './components/settings/SettingsApp';
import MidiImportDialog from './components/workbench/panels/MidiImportDialog';
import {createDefaultProgramSettings} from '../shared/program-settings';
import {MIDI_IMPORT_DEFAULT_NOTE_TEMPLATE} from '@blue/data';

const settings=createDefaultProgramSettings('darwin');
if(location.hash==='#sound') settings.projectDefaults.defaultLayerGroupType='SOUND_OBJECT';
// Both channels report their track's final beat, as in midi-import-parser.ts.
const preview={fileName:'duet.mid',format:0,ticksPerBeat:96,streams:[0,1].map(channel=>{
  const streamKey='0:'+channel;
  return {channel,streamKey,trackIndex:0,trackName:'Duet',noteCount:1,firstBeat:channel,lastBeat:2,warnings:[],
    defaults:{streamKey,instrumentId:'1',trimTime:false,noteTemplate:MIDI_IMPORT_DEFAULT_NOTE_TEMPLATE}};
})};
window.blueAPI={
  getProgramSettings: async()=>settings,
  commitMidiImport:async()=>{window.unexpectedCommit=true; throw Error('Invalid mapping reached commit')},
  startMidiImport:async()=>({status:'ready',token:'preview',preview}),
};
function Preview(){
  useEffect(()=>{window.dispatchEvent(new Event('blue-open-midi-import'))},[]);
  return <MidiImportDialog/>;
}
createRoot(document.getElementById('root')).render(location.hash==='#import'?<Preview/>:<SettingsApp/>);
`,
  async (page, dir) => {
    async function shot(name) {
      await page.evaluate(async () => {
        await document.fonts.ready;
      });
      await page.screenshot({ path: join(dir, name + '.png'), animations: 'disabled' });
    }
    async function navigate(hash) {
      await page.evaluate((value) => {
        location.hash = value;
      }, hash);
      await page.reload();
    }
    await page.getByText('MIDI', { exact: true }).first().click();
    await page.getByRole('button', { name: 'Rescan', exact: true }).waitFor();
    await shot('Midi');
    for (const [name, label] of [
      ['Track', 'Track Layer'],
      ['SoundObject', 'SoundObject Layer'],
    ]) {
      if (name === 'SoundObject') await navigate('sound');
      await page.getByText('Project Defaults', { exact: true }).first().click();
      const group = page.getByLabel('Default Layer Group', { exact: true });
      assert.equal(await group.innerText(), label);
      await shot('Project' + name);
    }
    await navigate('import');
    const dialog = page.getByRole('dialog', { name: 'MIDI Import Settings' });
    await dialog.getByRole('button', { name: 'Import', exact: true }).waitFor();
    assert.equal(await dialog.getByText('Duet', { exact: true }).count(), 2);
    await shot('Import');
    const instrument = dialog.getByLabel('Instrument ID for 0:0', { exact: true });
    await instrument.fill('0');
    await dialog.getByRole('button', { name: 'Import', exact: true }).click();
    await page.mouse.move(1, 1);
    await dialog.getByText('Instrument ID must not be zero for 0:0.', { exact: true }).waitFor();
    assert.equal(await instrument.inputValue(), '0');
    assert.equal(await page.evaluate(() => window.unexpectedCommit), undefined);
    await shot('InvalidInstrument');
  },
);
