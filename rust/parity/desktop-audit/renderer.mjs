// Render an isolated component without Electron main, preload or a user profile.
// Run from the repo root with an empty absolute capture directory and optional scale (1 or 2).
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { lstat, mkdir, mkdtemp, readFile, readdir, rm, writeFile } from 'node:fs/promises';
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
export async function captureRenderer(
  entry,
  inspect,
  { minify = true, small = [900, 768], fixture, typography = false, scenarios } = {},
) {
  const { output } = await build({
    root,
    configFile: false,
    envDir: false,
    logLevel: 'warn',
    resolve: { alias: { '@': root } },
    plugins: [
      {
        name: 'renderer-snapshot',
        enforce: 'pre',
        transform(code, id) {
          if (id !== join(root, 'settings-main.tsx')) return;
          return entry(code);
        },
      },
      tailwind(),
      react(),
    ],
    build: { minify, write: false, rolldownOptions: { input: join(root, 'settings.html') } },
  });
  const assets = new Map(output.map((file) => ['/' + file.fileName, file]));
  const types = {
    '.js': 'text/javascript',
    '.html': 'text/html',
    '.css': 'text/css',
    '.woff2': 'font/woff2',
    '.woff': 'font/woff',
  };
  const home = await mkdtemp(join(tmpdir(), 'blue-renderer-'));
  const manifest = [
    'scenario\tpanel\troute\twidth\theight\tzoom_percent\tscale\tpng_width\tpng_height\tsha256\tfixture_sha256',
  ];
  let browser;
  try {
    browser = await chromium.launch({ env: { ...process.env, HOME: home } });
    scenarios ??= typography
      ? [
          ['wide', 1200, 768],
          ['small', 900, 650],
        ].flatMap(([size, width, height]) =>
          [50, 100, 200, 300].map((zoom) => [size + '-' + zoom, width, height, zoom]),
        )
      : [
          ['wide', 1200, 900, 100],
          ['small', ...small, 100],
        ];
    for (const [size, width, height, zoom] of scenarios) {
      // Model webContents zoom with a smaller CSS viewport and corresponding raster density.
      const factor = zoom / 100;
      const viewport = { width: Math.ceil(width / factor), height: Math.ceil(height / factor) };
      const dir = join(out, 'electron-' + size);
      await mkdir(dir);
      const page = await browser.newPage({
        viewport,
        deviceScaleFactor: Number(scale) * factor,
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
      await inspect(page, dir);
      assert.deepEqual(errors, []);
      const density = await page.evaluate(() => devicePixelRatio);
      assert.equal(density, Math.fround(Number(scale) * factor));
      assert.deepEqual(page.viewportSize(), viewport);
      for (const file of (await readdir(dir)).sort()) {
        assert.match(file, /^[A-Za-z0-9_-]+\.png$/);
        manifest.push(
          [
            size,
            file.slice(0, -4),
            'renderer',
            width,
            height,
            zoom,
            Number(scale),
            Math.round(viewport.width * density),
            Math.round(viewport.height * density),
            createHash('sha256')
              .update(await readFile(join(dir, file)))
              .digest('hex'),
            fixture === undefined ? '-' : createHash('sha256').update(fixture).digest('hex'),
          ].join('\t'),
        );
      }
      await page.close();
    }
    await writeFile(join(out, 'capture.tsv'), manifest.join('\n') + '\n', { flag: 'wx' });
  } finally {
    await browser?.close();
    await rm(home, { recursive: true, force: true });
  }
}
