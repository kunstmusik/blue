import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { parse } from 'yaml';

const source = new URL('../../.github/workflows/performance.yml', import.meta.url);
const workflow = parse(readFileSync(source, 'utf8'));
const job = workflow.jobs['gpui-measurements'];
const step = (id) => job.steps.find((s) => s.id === id);

test('manual diagnostics default to Rust with independent reference jobs', () => {
  assert.deepEqual(Object.keys(workflow.on), ['workflow_dispatch']);
  const reference = workflow.on.workflow_dispatch.inputs.include_reference;
  assert.equal(reference.type, 'boolean');
  assert.equal(reference.default, false);
  for (const id of ['measurements', 'engine-measurements']) {
    assert.equal(
      workflow.jobs[id].if,
      'inputs.include_reference && !inputs.windows_render_cancellation',
    );
  }
  assert.deepEqual(workflow.permissions, { contents: 'read' });
  assert.equal(job.permissions, undefined);
  const comparison = workflow.on.workflow_dispatch.inputs.windows_score_comparison;
  assert.equal(comparison.type, 'boolean');
  assert.equal(comparison.default, false);
  assert.equal(
    job.if,
    '${{ !inputs.windows_score_comparison && !inputs.windows_render_cancellation }}',
  );
  assert.equal(
    workflow.jobs['windows-score-comparison'].if,
    'inputs.windows_score_comparison && !inputs.windows_render_cancellation',
  );
  assert.equal(job.needs, undefined);
  assert.equal(job.strategy['fail-fast'], false);
  assert.deepEqual(job.strategy.matrix, { os: ['macos-26', 'ubuntu-24.04', 'windows-2022'] });
  assert.equal(job['runs-on'], '${{ matrix.os }}');
  assert.equal(job.defaults.run['working-directory'], 'apps/blue');
  assert.equal(job.defaults.run.shell, 'bash');
  assert.equal(step('measure').if, undefined);
  assert.ok(!job['continue-on-error'] && !step('measure')['continue-on-error']);
  const upload = step('observations');
  assert.equal(upload.if, 'always()');
  assert.equal(upload.with['if-no-files-found'], 'error');
  assert.equal(upload.with['retention-days'], 14);
  assert.ok(upload.with.name.includes('${{ matrix.os }}'));
  assert.ok(upload.with.name.includes('${{ github.run_attempt }}'));
  assert.equal(upload.with.path, '${{ runner.temp }}/gpui-headless/');
});

test('Windows render cancellation runs only the fixed study against the verified native engine', () => {
  const input = workflow.on.workflow_dispatch.inputs.windows_render_cancellation;
  assert.equal(input.type, 'boolean');
  assert.equal(input.default, false);
  const render = workflow.jobs['windows-render-cancellation'];
  assert.equal(
    render.if,
    "inputs.windows_render_cancellation && github.repository == 'kunstmusik/blue' && github.ref == 'refs/heads/develop'",
  );
  assert.equal(render['runs-on'], 'windows-2022');
  assert.equal(render['timeout-minutes'], 110);
  assert.equal(render.permissions, undefined);
  assert.equal(render.needs, undefined);
  assert.equal(render.env, undefined);
  assert.equal(render.defaults, undefined);
  assert.ok(!render['continue-on-error']);
  assert.deepEqual(
    render.steps.map(({ name: _name, ...step }) => step),
    [
      {
        uses: 'actions/checkout@v5',
        with: { ref: '${{ github.workflow_sha }}', 'persist-credentials': false },
      },
      {
        uses: './.github/actions/setup-blue-build',
        with: {
          'require-runtime-score-host': 'true',
          'build-workspace': 'false',
          'rebuild-native': 'false',
          'build-java-runtime': 'false',
        },
      },
      {
        shell: 'bash',
        run: 'pnpm --filter @blue/engine-native build\npnpm --filter @blue/engine-native verify\n',
      },
      {
        shell: 'pwsh',
        run: [
          '$env:BLUE_ENGINE_PATH = (Resolve-Path -LiteralPath native/blue-engine/dist/win32-x64/blue-engine.exe).Path',
          '$env:CSOUND_LIBRARY_PATH = $env:LIBCSOUND_PATH',
          'python -B scripts/performance/render-cancellation.py',
          '',
        ].join('\n'),
      },
      {
        if: 'always()',
        uses: 'actions/upload-artifact@v7',
        with: {
          name: 'render-cancellation-windows-${{ github.run_id }}-${{ github.run_attempt }}',
          path: '${{ runner.temp }}/render-cancellation/',
          'if-no-files-found': 'error',
          'retention-days': 14,
        },
      },
    ],
  );
});

test('the Windows Score comparison keeps the driver and both pinned source trees separate', () => {
  const comparison = workflow.jobs['windows-score-comparison'];
  assert.equal(comparison['runs-on'], 'windows-2022');
  assert.equal(comparison['timeout-minutes'], 110);
  assert.deepEqual(comparison.defaults.run, { shell: 'bash' });
  assert.equal(comparison.permissions, undefined);
  assert.equal(comparison.needs, undefined);
  assert.equal(comparison.env, undefined);
  assert.ok(!comparison['continue-on-error']);
  const checkout = (ref, path) => ({
    uses: 'actions/checkout@v5',
    with: { ref, ...(path ? { path } : {}), 'persist-credentials': false },
  });
  // Run from the root, with no cache restore or subsequent checkout over either build.
  assert.deepEqual(
    comparison.steps.map(({ name: _name, ...step }) => step),
    [
      checkout('${{ github.workflow_sha }}'),
      checkout('da39aa7cc829a3cd72f64bca8a94cf87445bc75e', 'before'),
      checkout('522dcd1960f5a335eb7f38ceefb1f33c9bbbf9a5', 'after'),
      { run: 'python -B scripts/performance/test_score_comparison.py' },
      { run: 'python scripts/performance/score-comparison.py before after --panel-order' },
      {
        if: 'always()',
        uses: 'actions/upload-artifact@v7',
        with: {
          name: 'score-comparison-windows-${{ github.run_id }}-${{ github.run_attempt }}',
          path: '${{ runner.temp }}/score-comparison/',
          'if-no-files-found': 'error',
          'retention-days': 14,
        },
      },
    ],
  );
});

const samples = [];
const cases = [];
for (const project of ['dense', 'syzygyr', 'tapePiece']) {
  const suffix = project === 'tapePiece' ? 'tape_piece' : project;
  cases.push(
    'workbench::generated_test::desktop_generated_' + suffix,
    'workbench::timeline::tests::redraw::desktop_score_progress_' + suffix,
  );
  for (let i = 4; i <= 23; i++) {
    samples.push(project + ' step=' + i + ' us=43 x=1.5px Counts {}');
    for (const action of ['edit', 'undo', 'redo']) {
      samples.push(`${project} step=${i} ${action} bytes=Some(123) command_us=2 total_us=999999`);
    }
  }
  samples.push(project + ' progress p50=1ms p95=2ms');
}
const passed = cases
  .map((name) => 'test ' + name + ' ... ok')
  .concat(
    'test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 3012 filtered out; finished in 1.22s',
  );

// Exercise the workflow shell without opening a window or running any ignored tests.
test('only the six exact headless probes and complete samples count', (t) => {
  const cwd = mkdtempSync(join(tmpdir(), 'blue-perf-'));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  mkdirSync(join(cwd, 'gpui-headless'));
  function run(results, rows, status = 0) {
    writeFileSync(join(cwd, 'stdout'), results.join('\r\n') + '\r\n');
    writeFileSync(join(cwd, 'stderr'), rows.join('\r\n') + '\r\n');
    const stub =
      'cargo() { printf "%s\\n" "$@" > args; cat stdout; cat stderr >&2; return "$STATUS"; }\n';
    const result = spawnSync('bash', ['-eo', 'pipefail', '-c', stub + step('measure').run], {
      cwd,
      encoding: 'utf8',
      env: {
        PATH: process.env.PATH,
        HOME: cwd,
        RUNNER_TEMP: '.',
        GITHUB_STEP_SUMMARY: 'summary',
        STATUS: String(status),
      },
    });
    assert.ifError(result.error);
    return result;
  }
  const success = run(passed, samples);
  assert.equal(success.status, 0, success.stderr.slice(-500));
  const args = readFileSync(join(cwd, 'args'), 'utf8').trim().split('\n');
  const flags = [
    'test',
    '--locked',
    '--bin',
    'Blue',
    '--',
    '--ignored',
    '--exact',
    '--nocapture',
    '--test-threads=1',
  ];
  assert.deepEqual(args.slice(0, flags.length), flags);
  assert.deepEqual(args.slice(flags.length).sort(), [...cases].sort());
  assert.notEqual(run(passed, samples, 1).status, 0);
  assert.notEqual(run(passed.slice(1), samples).status, 0);
  assert.notEqual(run(passed, samples.slice(1)).status, 0);
  assert.notEqual(run(passed, [...samples, samples[0]]).status, 0);
  assert.notEqual(run(passed, [...samples, samples[1]]).status, 0);
  assert.notEqual(run(passed, [...samples, samples[1].replace('step=4', 'step=3')]).status, 0);
  for (const invalid of [
    samples[1].replace('Some(123)', 'Some(0)'),
    samples[1].replace('total_us=999999', 'total_us=1'),
    samples[1].replace('step=', 'visible=false step=').replace('total_us=', 'pane_us=3 total_us='),
  ]) {
    assert.notEqual(run(passed, [samples[0], invalid, ...samples.slice(2)]).status, 0);
  }
});
