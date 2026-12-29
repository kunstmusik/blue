// Render the existing Settings entry point without Electron main, preload or a user profile.
// Run from the repo root with an empty absolute capture directory and optional scale (1 or 2).
import assert from 'node:assert/strict';
import { lstat, mkdir, mkdtemp, readdir, rm } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { extname, isAbsolute, join, resolve } from 'node:path';

const [out, scale = '2'] = process.argv.slice(2);
assert(out && isAbsolute(out) && (await lstat(out)).isDirectory() && !(await readdir(out)).length);
assert(['1', '2'].includes(scale));
const app = resolve(import.meta.dirname, '../../../packages/blue-app');
const require = createRequire(join(app, 'package.json'));
const { chromium } = require('playwright');
const { build } = await import(require.resolve('vite'));
const { default: tailwind } = await import(require.resolve('@tailwindcss/vite'));
const { default: react } = await import(require.resolve('@vitejs/plugin-react'));
const root = join(app, 'src/renderer');
const { output } = await build({
  root,
  configFile: false,
  envDir: false,
  logLevel: 'warn',
  resolve: { alias: { '@': root } },
  plugins: [
    {
      name: 'settings-snapshot',
      enforce: 'pre',
      transform(code, id) {
        if (id !== join(root, 'settings-main.tsx')) return;
        return (
          `import {createDefaultProgramSettings} from '../shared/program-settings';
        const snapshot = createDefaultProgramSettings('darwin');
        window.blueAPI = {getProgramSettings: async () => snapshot};
        ` + code
        );
      },
    },
    tailwind(),
    react(),
  ],
  build: { write: false, rolldownOptions: { input: join(root, 'settings.html') } },
});
const assets = new Map(output.map((file) => ['/' + file.fileName, file]));
const types = {
  '.js': 'text/javascript',
  '.html': 'text/html',
  '.css': 'text/css',
  '.woff2': 'font/woff2',
  '.woff': 'font/woff',
};
const home = await mkdtemp(join(tmpdir(), 'blue-settings-'));
let browser;
try {
  browser = await chromium.launch({ env: { ...process.env, HOME: home } });
  for (const [size, width, height] of [
    ['wide', 1200, 900],
    ['small', 900, 768],
  ]) {
    const dir = join(out, 'electron-' + size);
    await mkdir(dir);
    const page = await browser.newPage({
      viewport: { width, height },
      deviceScaleFactor: Number(scale),
      colorScheme: 'dark',
      offline: true,
      serviceWorkers: 'block',
    });
    page.setDefaultTimeout(5000);
    const errors = [];
    page.on('pageerror', (e) => errors.push(String(e)));
    const origin = 'https://audit.invalid';
    await page.route('**/*', (route) => {
      const url = new URL(route.request().url());
      const file = assets.get(url.pathname);
      if (url.origin !== origin || !file) {
        errors.push(url.href);
        return route.abort();
      }
      return route.fulfill({
        body: file.type === 'chunk' ? file.code : Buffer.from(file.source),
        contentType: types[extname(file.fileName)],
      });
    });
    await page.goto(origin + '/settings.html');
    assert.deepEqual(errors, []);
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
      assert.deepEqual(errors, []);
      await page.screenshot({
        path: join(dir, enabled ? 'Enabled.png' : 'Defaults.png'),
        animations: 'disabled',
      });
    }
    await page.close();
  }
} finally {
  await browser?.close();
  await rm(home, { recursive: true, force: true });
}
