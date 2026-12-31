// SPDX-License-Identifier: GPL-3.0-or-later
import assert from 'node:assert/strict';
import { join } from 'node:path';
import { captureRenderer } from './renderer.mjs';

await captureRenderer(
  () => `
import React, { useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import '@fontsource/roboto/400.css';
import '@fontsource/roboto/500.css';
import '@fontsource/roboto/700.css';
import './styles/index.css';
import FTableConverterModal from './components/workbench/panels/tools/FTableConverterModal';
function Fixture() {
  useEffect(() => { window.dispatchEvent(new Event('blue-open-ftable-converter')); }, []);
  return <FTableConverterModal/>;
}
createRoot(document.getElementById('root')).render(<Fixture/>);
`,
  async (page, dir) => {
    const dialog = page.getByRole('dialog', { name: 'FTable Converter' });
    await dialog.waitFor();
    assert.equal(await dialog.getByRole('textbox').count(), 2);
    assert.equal(await dialog.getByRole('button', { name: 'Close', exact: true }).count(), 2);
    await page.evaluate(async () => {
      await document.fonts.ready;
    });
    await page.screenshot({ path: join(dir, 'Dialog.png'), animations: 'disabled' });
    await page.keyboard.press('Escape');
    await dialog.waitFor({ state: 'detached' });
  },
  { typography: true },
);
