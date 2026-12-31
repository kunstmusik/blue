// Compare script source presentation without a preload, project or interpreter.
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
import SelectedCodeEditor from './components/workbench/panels/editors/SelectedCodeEditor';
const python = location.hash === '#python';
const value = python ? "# café\\nlevel = 42\\nif level:\\n    name = '音'" : "// café\\nconst level = 42;\\nif (level) {\\n    const name = '音';\\n}";
createRoot(document.getElementById('root')).render(
  <div style={{width:500,height:'100vh'}}>
    <SelectedCodeEditor value={value} mode={python?'python':'javascript'} active readOnly={false} ariaLabel="Script" onChange={()=>{}}/>
  </div>
);
`,
  async (page, dir) => {
    for (const name of ['JavaScript', 'Python']) {
      if (name === 'Python') {
        await page.evaluate(() => {
          location.hash = 'python';
        });
        await page.reload();
      }
      await page.locator('.cm-content').getByText('音', { exact: false }).first().waitFor();
      await page.evaluate(async () => {
        await document.fonts.ready;
      });
      await page.screenshot({ path: join(dir, name + '.png'), animations: 'disabled' });
    }
  },
);
