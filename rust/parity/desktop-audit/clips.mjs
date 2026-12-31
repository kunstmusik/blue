// Controlled playback observations around a real in-memory loop edit. No engine or file bridge.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { captureRenderer } from './renderer.mjs';
const xml = readFileSync(
  new URL('../../fixtures/clips-repeat-audit.blue', import.meta.url),
  'utf8',
);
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
import {acceptProjectDocumentRevision,useProjectStore} from './stores/project-store';
import ClipsPanel from './components/workbench/panels/ClipsPanel';
const result=readProjectXml(${JSON.stringify(xml)});
if (!result.ok) throw new Error(JSON.stringify(result));
const data=result.value;
const cell=()=>data.getClips().getCell('s1','group','t1');
const loop=cell();
window.mountPlayingLoop=()=>{
const playing={
  documentId:'band',sessionId:23,performanceId:'run-1',sequence:1,playingClipIds:['c1'],
  timing:{mode:'precise',sampleRate:48000,observationFrame:24000,
    observedAtMonotonicMs:performance.timeOrigin+performance.now()},
  clockRunning:true,sceneFeedback:{mode:'single',contributingSceneIds:['s1']},
  instances:[{instanceId:'11',sceneId:'s1',groupId:'group',trackId:'t1',clipId:'c1',
    state:'active',phaseFrames:24000,cycleFrames:48000}],
};
window.blueAPI={getClipPlaybackStatus:async()=>playing,onClipPlaybackStatus:()=>()=>{}};
function publish(revision,pitch){
  if(cell()!==loop||loop.id!=='c1'||loop.mode!=='loop'||loop.item.getScoreText()!=='i1 0 1 '+pitch) throw new Error('Unexpected clip');
  const snapshot=createProjectEditorSnapshot(data,null,23,'band');
  const store=useProjectStore.getState();
  if(!revision) store.setProjectInfo(snapshot);
  acceptProjectDocumentRevision(23,revision);
  useProjectStore.getState().refreshFromCanonical(snapshot,revision!==0);
}
publish(0,440);
window.editLoop=()=>{
  loop.item.setScoreText('i1 0 1 880');
  loop.item.setName('Loop 880');
  publish(1,880);
};
createRoot(document.getElementById('root')).render(<div style={{height:'100vh'}}><ClipsPanel/></div>);
};
`,
  async (page, dir) => {
    // Mount after pausing so the initial observation and every draw share the same clock.
    await page.clock.install({ time: new Date('2026-01-01T00:00:00Z') });
    await page.clock.pauseAt(new Date('2026-01-01T00:01:00Z'));
    await page.evaluate(() => window.mountPlayingLoop());
    for (const [name, pitch] of [
      ['Playing', 440],
      ['Edited', 880],
    ]) {
      if (pitch === 880) await page.evaluate(() => window.editLoop());
      await page
        .getByRole('button', { name: 'Stop Loop ' + pitch + ' in Verse on Lead', exact: true })
        .waitFor();
      await page.evaluate(async () => {
        await document.fonts.ready;
      });
      const progress = page.locator('[data-clip-progress="active"]');
      await progress.waitFor({ state: 'visible' });
      const ratio = await progress.evaluate(
        (bar) =>
          bar.getBoundingClientRect().width / bar.parentElement.getBoundingClientRect().width,
      );
      assert.equal(ratio, 0.5, name + ' active loop phase');
      await page.screenshot({ path: join(dir, name + '.png'), animations: 'disabled' });
    }
  },
  // Track placement resolves SoundObjects by class name.
  {
    minify: false,
  },
);
