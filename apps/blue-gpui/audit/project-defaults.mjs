import assert from 'node:assert/strict';
import { join } from 'node:path';
import { captureRenderer } from './renderer.mjs';

await captureRenderer(
  (code) =>
    `import {createDefaultProgramSettings} from '../shared/program-settings';
        const snapshot = createDefaultProgramSettings('darwin');
        window.blueAPI = {getProgramSettings: async () => snapshot};
        ` + code,
  async (page, dir) => {
    await page.getByText('Project Defaults', { exact: true }).first().click();
    await page.getByText('SMPTE Format', { exact: true }).waitFor();
    for (const enabled of [false, true]) {
      if (enabled) {
        for (const name of ['Secondary Ruler Enabled', 'Snap Enabled']) {
          await page.getByRole('checkbox', { name, exact: true }).check();
        }
        await page.mouse.move(0, 0);
      }
      assert.equal(
        await page.getByRole('button', { name: 'Apply', exact: true }).isEnabled(),
        enabled,
      );
      for (const label of ['Secondary Ruler', 'Snap Value']) {
        assert.equal(await page.getByLabel(label, { exact: true }).isEnabled(), enabled);
      }
      await page.evaluate(async () => {
        await document.fonts.ready;
      });

      await page.screenshot({
        path: join(dir, enabled ? 'Enabled.png' : 'Defaults.png'),
        animations: 'disabled',
      });
    }
  },
);
