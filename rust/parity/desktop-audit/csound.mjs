// Isolate Live Code. No preload, engine, evaluation, manual or repository bridge.
import assert from 'node:assert/strict';
import { join } from 'node:path';
import { captureRenderer } from './renderer.mjs';

await captureRenderer(
  () => `
import React from 'react';
import { createRoot } from 'react-dom/client';
import '@fontsource/roboto/400.css';
import '@fontsource/roboto/500.css';
import '@fontsource/roboto/700.css';
import './styles/index.css';
import LiveCodeTab from './components/workbench/panels/blue-live/LiveCodeTab';
import {useProjectStore} from './stores/project-store';
useProjectStore.setState({loaded:true,blueLive:{liveCodeText: location.hash==='#help'?'oscili':'osc'}});
createRoot(document.getElementById('root')).render(<div style={{width:500,height:'100vh'}}><LiveCodeTab/></div>);
`,
  async (page, dir) => {
    const editor = page.locator('.cm-content');
    async function shot(name) {
      await page.evaluate(async () => {
        await document.fonts.ready;
      });
      await page.screenshot({ path: join(dir, name + '.png'), animations: 'disabled' });
    }
    await editor.click();
    await page.keyboard.press('Control+Space');
    await page.locator('.cm-tooltip-autocomplete').getByText('oscili', { exact: true }).waitFor();
    await shot('Completion');
    await page.evaluate(() => {
      location.hash = 'help';
    });
    await page.reload();
    const cursor = { x: 20, y: 8 };
    await editor.click({ position: cursor });
    await editor.click({ button: 'right', position: cursor });
    const row = (name) => page.getByRole('menuitem', { name, exact: true });
    await row('Open Manual').waitFor();
    await shot('Menu');
    for (const name of ['Blue Variables', 'Blue Opcodes', 'Opcodes']) {
      await row(name).press('ArrowRight');
      await page.getByRole('menu', { name, exact: true }).waitFor();
      await shot(name.replace(' ', ''));
      await page.keyboard.press('ArrowLeft');
    }
    await row('Open Manual').focus();
    await page.keyboard.press('Enter');
    await page.getByRole('dialog', { name: 'oscili help' }).waitFor();
    await shot('Help');
    const help = page.getByRole('dialog', { name: 'oscili help' });
    assert.match(await help.innerText(), /oscili/);
    const bounds = await help.boundingBox();
    assert(
      bounds &&
        bounds.x >= 0 &&
        bounds.y >= 0 &&
        bounds.x + bounds.width <= page.viewportSize().width &&
        bounds.y + bounds.height <= page.viewportSize().height,
    );
  },
);
