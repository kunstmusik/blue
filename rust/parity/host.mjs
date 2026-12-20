// Compare opt-in host behavior on the same trusted project in all three consumers.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { audioCase, trackAudioCases, verifyTrackAudio } from './audio-host.mjs';
import { javaCases, replayNative } from './java-host.mjs';
import { exercise } from './host-exercise.mjs';
import { verifyTaps, withoutMetering } from './meters63.mjs';
import { scripted, executable, expected } from './host-reference.mjs';
import { referenceRequire } from './reference-build.mjs';

const data = createRequire(new URL('../../packages/blue-data/package.json', import.meta.url));
const example = readFileSync(
  new URL('../../skills/blue-projects/assets/example.blue', import.meta.url),
  'utf8',
);
function failingScript(source) {
  return scripted.replace(
    /<javaScriptCode>[\s\S]*?<\/javaScriptCode>/,
    '<javaScriptCode>' + source + '</javaScriptCode>',
  );
}

async function browserResults(input) {
  const { chromium } = await import('playwright');
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage();
    const files = new Map([
      ['/js/index.mjs', '../js/index.mjs'],
      ['/parity/host-exercise.mjs', './host-exercise.mjs'],
      ['/parity/quickjs-host.mjs', './quickjs-host.mjs'],
      ['/blue_data_wasm.js', '../target/web/blue_data_wasm.js'],
      ['/blue_data_wasm_bg.wasm', '../target/web/blue_data_wasm_bg.wasm'],
    ]);
    await page.route('**/*', (route) => {
      const path = new URL(route.request().url()).pathname;
      if (path === '/')
        return route.fulfill({
          contentType: 'text/html',
          body: '<!doctype html><title>Host parity</title>',
        });
      if (!files.has(path)) return route.abort();
      return route.fulfill({
        contentType: path.endsWith('.wasm') ? 'application/wasm' : 'text/javascript',
        body: readFileSync(new URL(files.get(path), import.meta.url)),
      });
    });
    await page.goto('https://blue.test/');
    await page.addScriptTag({
      path: join(dirname(data.resolve('quickjs-emscripten')), 'index.global.js'),
    });
    return await page.evaluate(async (input) => {
      const { exercise } = await import('/parity/host-exercise.mjs');
      const bindings = await import('/blue_data_wasm.js');
      await bindings.default();
      return exercise(bindings, await globalThis.QJS.getQuickJS(), input);
    }, input);
  } finally {
    await browser.close();
  }
}

const directory = mkdtempSync(join(tmpdir(), 'blue-host-'));
try {
  const file = join(directory, 'test.blue');
  const failure = failingScript("throw new Error('guest failed');");
  const loop = failingScript('while (true) {}');
  const fixtures = [
    { xml: scripted, log: ['onLoad', 'score', 'instrument'] },
    {
      xml: scripted.replace('onLoadProcessable="true"', 'onLoadProcessable="false"'),
      log: ['score', 'instrument'],
    },
    { ...audioCase(directory, example), log: ['audio'] },
    ...trackAudioCases(directory),
  ];
  const native = (...args) => {
    const result = spawnSync(executable, [...args, file], { encoding: 'utf8', timeout: 30_000 });
    if (result.error) throw result.error;
    return result;
  };
  function rejected(pattern, ...args) {
    const result = native(...args);
    assert.equal(result.status, 1);
    assert.equal(result.stdout, '');
    assert.match(result.stderr, pattern);
  }
  writeFileSync(file, failure);
  rejected(/guest failed/, '--javascript');
  const cases = [];
  const jsFixtures = [];
  for (const { prepareNative, ...fixture } of fixtures) {
    prepareNative?.();
    jsFixtures.push(fixture);
    const { xml, log, request, audio } = fixture;
    writeFileSync(file, xml);
    rejected(/disabled/);
    for (const disk of [false, true]) {
      const result = native(
        ...(request || audio ? ['--audio-root', directory] : ['--javascript']),
        ...(disk ? ['--disk'] : []),
      );
      assert.equal(result.status, 0, result.stderr);
      if (audio) verifyTrackAudio(referenceRequire('index.js'), fixture, disk, result.stdout);
      else assert.equal(result.stdout, await expected(xml, disk));
      cases.push({ csd: result.stdout, log: [...log, 'disposed'] });
    }
  }
  const java = await javaCases();
  replayNative(java);
  for (const { csd, requests } of java) cases.push({ csd, log: [...requests, 'disposed'] });
  console.log('Native Rust passed', cases.length, 'host CSD comparisons');
  const input = { fixtures: jsFixtures, failure, loop, java };
  const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
  const module = await data('quickjs-emscripten').getQuickJS();
  function verifyHosted(results) {
    const plain = results.map(({ metered, ...result }, index) => {
      const fixture = jsFixtures[Math.floor(index / 2)];
      if (!fixture?.audio) {
        assert.equal(metered, undefined);
      } else if (index % 2) {
        assert.deepEqual(metered, { csdText: result.csd }, fixture.name + ' disk');
      } else {
        const { csdText, meterBindingMap } = metered;
        assert.deepEqual(
          meterBindingMap,
          {
            nchnls: Number(result.csd.match(/^nchnls=(\d+)$/m)?.[1]),
            entries: [
              { kind: 'source', displayName: 'Mono', channelIndex: 0, csdKey: '0' },
              { kind: 'source', displayName: 'Stereo', channelIndex: 1, csdKey: '1' },
              { kind: 'master', displayName: 'Master', csdKey: 'sub_Master' },
            ],
          },
          fixture.name,
        );
        verifyTaps(csdText, meterBindingMap, fixture.name);
        assert.equal(withoutMetering(csdText), result.csd, fixture.name);
      }
      return result;
    });
    assert.deepEqual(plain, cases);
  }
  verifyHosted(await exercise(bindings, module, input));
  console.log('Node WASM passed', cases.length, 'host CSD comparisons and execution order');
  verifyHosted(await browserResults(input));
  console.log('Chromium WASM passed', cases.length, 'host CSD comparisons and execution order');
} finally {
  rmSync(directory, { recursive: true, force: true });
}
