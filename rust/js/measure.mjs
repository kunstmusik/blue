// Opt-in local diagnostic. Build optimized bindings before running.
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { measure } from './measure-exercise.mjs';

function count(name, fallback, min = 1) {
  const value = Number(process.env[name] ?? fallback);
  if (!Number.isSafeInteger(value) || value < min || value > 10000)
    throw new Error('Invalid ' + name);
  return value;
}
const counts = {
  warmups: count('BLUE_MEASURE_WARMUPS', 3, 0),
  runs: count('BLUE_MEASURE_RUNS', 20),
  copies: count('BLUE_MEASURE_COPIES', 100),
  cycles: count('BLUE_MEASURE_CYCLES', 20),
};
const sine = readFileSync(
  new URL('../../skills/blue-projects/assets/example.blue', import.meta.url),
  'utf8',
);
const input = { sine, ...counts };

async function browserRun() {
  const { chromium } = await import('playwright');
  const browser = await chromium.launch({ args: ['--enable-precise-memory-info'] });
  try {
    const page = await browser.newPage();
    const files = new Map([
      ['/index.mjs', './index.mjs'],
      ['/measure-exercise.mjs', './measure-exercise.mjs'],
      ['/blue_data_wasm.js', '../target/web/blue_data_wasm.js'],
      ['/blue_data_wasm_bg.wasm', '../target/web/blue_data_wasm_bg.wasm'],
    ]);
    await page.route('**/*', (route) => {
      const path = new URL(route.request().url()).pathname;
      if (path === '/')
        return route.fulfill({
          contentType: 'text/html',
          headers: {
            'Cross-Origin-Opener-Policy': 'same-origin',
            'Cross-Origin-Embedder-Policy': 'require-corp',
          },
          body: '<!doctype html><title>Blue WASM measurements</title>',
        });
      const file = files.get(path);
      if (!file) return route.abort();
      return route.fulfill({
        contentType: path.endsWith('.wasm') ? 'application/wasm' : 'text/javascript',
        body: readFileSync(new URL(file, import.meta.url)),
      });
    });
    await page.goto('https://blue.test/');
    const result = await page.evaluate(async (input) => {
      const { measure } = await import('/measure-exercise.mjs');
      const bindings = await import('/blue_data_wasm.js');
      await bindings.default();
      const fixtures = await measure(bindings, input, () =>
        performance.memory ? { jsHeap: performance.memory.usedJSHeapSize } : {},
      );
      return { crossOriginIsolated, fixtures };
    }, input);
    return { version: browser.version(), ...result };
  } finally {
    await browser.close();
  }
}

const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
const fixtures = await measure(bindings, input, () => {
  const { heapUsed, rss } = process.memoryUsage();
  return { jsHeap: heapUsed, rss };
});
const chromium = await browserRun();
console.log(
  JSON.stringify(
    {
      platform: process.platform,
      arch: process.arch,
      counts,
      notes: [
        'Raw milliseconds per public call, including JS serialization and async delivery. Excludes initialization, playback, rendering and file I/O.',
        'Divide copyBatch by counts.copies for one canonical XML round trip including UTF-8 conversions. Divide openLoadCloseBatch by counts.cycles for one handle allocation, load and close.',
        'Memory is in bytes sampled between operations including warmups. Peak is a per-field observed maximum and can miss transient allocations.',
        'WASM linear capacity includes reusable pages. Node RSS covers the process. Chromium JS heap, when available, is an estimate. Measurements overlap and are not additive. No forced GC or leak inference.',
      ],
      node: { version: process.version, fixtures },
      chromium,
    },
    null,
    2,
  ),
);
