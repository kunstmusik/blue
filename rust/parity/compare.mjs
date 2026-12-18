import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync, statSync } from 'node:fs';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import timing from './vectors.mjs';
import { selection, checkCounts } from './selection.mjs';
import { exerciseSelected, measureCalls } from './exercise.mjs';

const start = performance.now();
const options = selection(process.argv.slice(2));
const measuring = options.measure;
const target = new URL('../target/', import.meta.url);
const vectors = options.timing ? timing.filter(({ name }) => options.matches('timing', name)) : [];
const cases = vectors.map(({ settings, input, rate, atBeat }) => ({
  settings,
  input,
  rate,
  atBeat,
}));

function verify(host, results) {
  assert.equal(results.length, vectors.length, host);
  for (const [i, { name, expected }] of vectors.entries()) {
    const label = host + ' / ' + name;
    const { Ok: actual, Err: error } = results[i];
    if (expected === null) {
      assert.ok(error && !actual, label + ' should reject input');
      continue;
    }
    assert.ok(actual && !error, label + ' ' + error);
    if (expected.bbt) {
      assert.deepEqual(actual, expected, label);
      continue;
    }
    for (const key of ['beats', 'seconds']) {
      const tolerance = 1e-12 * Math.max(1, Math.abs(expected[key]));
      assert.ok(
        Number.isFinite(actual[key]) && Math.abs(actual[key] - expected[key]) <= tolerance,
        label + ' ' + key + ' expected ' + expected[key] + ', received ' + actual[key],
      );
    }
    assert.equal(actual.frames, expected.frames, label + ' frames');
    assert.equal(actual.smpte, expected.smpte, label + ' SMPTE');
  }
  console.log(host + ' passed ' + results.length + ' cases');
}

function report(host, dir, initMs, callUs) {
  const bytes = statSync(new URL(dir + '/blue_data_wasm_bg.wasm', target)).size;
  console.log(host, { bytes, initMs, callUs });
}

if (cases.length) {
  const { reference } = await import('./reference.mjs');
  verify('TypeScript', cases.map(reference));
}
const projectModule = options.projects ? await import('./project-suite.mjs') : null;
const projects = projectModule?.projectSuite(options.matches);
const standalone = options.resources
  ? (await import('./resources.mjs')).resourceSuite(options.matches)
  : null;
const projectCases = projects?.cases ?? [];
const resources = standalone?.resources ?? [];
const input = { cases, projectCases, setup: projects?.setup, resources };
const counts = {
  timing: cases.length,
  projects: projects?.matched ?? 0,
  resources: resources.length,
};
checkCounts(counts);
console.log(
  'Selected',
  counts,
  'additional setup projects',
  projectCases.length - counts.projects,
  'targets',
  options.targets,
);
function elapsed(stage, since) {
  console.log(stage, (performance.now() - since).toFixed(1) + ' ms');
}
elapsed('Reference', start);

function verifySelected(host, result) {
  if (cases.length) verify(host, result.results);
  if (projectCases.length) projects.verifyProjects(host, result.projects);
  if (resources.length) standalone.verifyResources(host, result.resources);
}

function native() {
  function run(example, fixtures) {
    if (!fixtures.length) return [];
    const suffix = process.platform === 'win32' ? '.exe' : '';
    const path = new URL('debug/examples/' + example + suffix, target);
    return JSON.parse(
      execFileSync(fileURLToPath(path), [], {
        input: JSON.stringify(fixtures),
        encoding: 'utf8',
        maxBuffer: 64 * 1024 * 1024,
      }),
    );
  }
  verifySelected('Native Rust', {
    results: run('resolve', cases),
    projects: run('project_xml', projectCases),
    resources: run('resources', resources),
  });
}

function node() {
  const dir = options.dev ? 'node-dev' : 'node';
  const require = createRequire(import.meta.url);
  const since = performance.now();
  const wasm = require('../target/' + dir + '/blue_data_wasm.js');
  const initMs = performance.now() - since;
  const host = options.dev ? 'Node WASM (development)' : 'Node WASM';
  const result = exerciseSelected(wasm, input);
  verifySelected(host, result);
  if (options.full) {
    // Repeat a real filtered run with the same identity seeds. This checks
    // independence from omitted projects, including replacement recovery.
    const byName = new Map(projectCases.map((c, i) => [c.name, i]));
    assert.equal(byName.size, projectCases.length, 'unique project fixture names');
    const prefixes = new Map(projectCases.map((c) => [c.name, c.prefix]));
    const focused = projectModule.projectSuite(selection(['--category', 'midi']).matches, prefixes);
    assert.ok(focused.matched > 0 && focused.cases.length < projectCases.length);
    const projects = exerciseSelected(wasm, {
      cases: [],
      resources: [],
      projectCases: focused.cases,
      setup: focused.setup,
    }).projects;
    focused.verifyProjects('Focused Node WASM', projects);
    assert.deepEqual(
      projects,
      focused.cases.map((c) => result.projects[byName.get(c.name)]),
    );
  }
  if (measuring) report(host, dir, initMs, measureCalls(wasm.TimingContext));
}

async function chromiumHost() {
  const { chromium } = await import('playwright');
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage();
    // Serve exactly the generated ES module, its WASM and the shared test driver.
    // Playwright fulfills these requests in memory. No local server or file URLs.
    const files = new Map([
      ['/exercise.mjs', new URL('exercise.mjs', import.meta.url)],
      ['/blue_data_wasm.js', new URL('web/blue_data_wasm.js', target)],
      ['/blue_data_wasm_bg.wasm', new URL('web/blue_data_wasm_bg.wasm', target)],
    ]);
    await page.route('**/*', (route) => {
      const path = new URL(route.request().url()).pathname;
      if (path === '/')
        return route.fulfill({
          contentType: 'text/html',
          body: '<!doctype html><title>Blue data parity</title>',
        });
      const file = files.get(path);
      if (!file) return route.abort();
      return route.fulfill({
        contentType: path.endsWith('.wasm') ? 'application/wasm' : 'text/javascript',
        body: readFileSync(file),
      });
    });
    await page.goto('https://blue.test/');
    const result = await page.evaluate(
      async ({ input, measuring }) => {
        const driver = await import('/exercise.mjs');
        const start = performance.now();
        const wasm = await import('/blue_data_wasm.js');
        await wasm.default();
        const initMs = performance.now() - start;
        return {
          ...driver.exerciseSelected(wasm, input),
          initMs,
          callUs: measuring ? driver.measureCalls(wasm.TimingContext) : null,
        };
      },
      { input, measuring },
    );
    verifySelected('Chromium WASM', result);
    if (measuring) report('Chromium', 'web', result.initMs, result.callUs);
  } finally {
    await browser.close();
  }
}
for (const name of options.targets) {
  const since = performance.now();
  await { native, node, chromium: chromiumHost }[name]();
  elapsed(name, since);
}
elapsed(options.full ? 'All parity comparisons passed' : 'Focused diagnostic passed', start);
