// Opt-in Phase 215b diagnostic. Reuse only the private, already validated
// Welcome disk CSDs. Timings exclude project generation, UI and PCM comparison.
// Cancellation here is engine exit and harness staging, not app publication.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { existsSync, linkSync, readFileSync, rmSync, statSync } from 'node:fs';
import { arch, platform, release } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';

import { pcm } from './offline-pcm.mjs';

const seconds = 3.5;
const warmups = 3;
const recorded = 20;
const emit = (row) => console.log(JSON.stringify(row));
const now = () => performance.now();

async function run({ engine, dir, env, rate, sha }, input, path, expected, row, cancel) {
  const args = ['--run-csound', '--', '-W', '-s', '-o', path, input];
  const options = {
    cwd: dir,
    env: cancel ? { ...env, BLUE_ENGINE_REPORT_PROGRESS: '1' } : env,
    stdio: ['ignore', 'pipe', 'pipe'],
  };
  row.spawnMs = now();
  const child = spawn(engine, args, options);
  let diagnostics = '';
  child.stderr.on('data', (chunk) => {
    diagnostics = (diagnostics + chunk).slice(-1024);
  });
  const timeout = setTimeout(() => {
    row.timeout = true;
    child.kill('SIGKILL');
  }, 30000);
  if (cancel) {
    createInterface({ input: child.stdout }).on('line', (line) => {
      const report = /^BLUE_PROGRESS (\d+)$/.exec(line);
      if (!report || row.requestMs !== undefined) return;
      const ratio = Number(report[1]) / (seconds * 1e6);
      // A buffered report observes the engine at some earlier instant.
      // It does not establish how much was rendered by signal delivery.
      row.firstProgress ??= ratio;
      if (ratio < 0.05) return;
      row.progress = ratio;
      row.requestMs = now();
      row.sent = child.kill('SIGKILL');
    });
  } else child.stdout.resume();
  child.on('error', (error) => {
    row.processError = error.message;
  });
  child.on('exit', () => {
    row.exitMs = now();
  });
  await new Promise((resolve) =>
    child.on('close', (code, signal) => {
      row.closeMs = now();
      row.code = code;
      row.signal = signal;
      clearTimeout(timeout);
      resolve();
    }),
  );
  try {
    assert.ok(
      !row.timeout && !row.processError && row.exitMs !== undefined,
      'engine error or timeout',
    );
    if (cancel) {
      assert.ok(
        row.sent && row.progress < 1 && row.requestMs < row.exitMs,
        'no timely progress or cancellation',
      );
      assert.equal(row.code, null);
      assert.equal(row.signal, 'SIGKILL', 'engine was not terminated by cancellation');
    } else {
      assert.equal(row.code, 0);
      row.elapsedMs = row.exitMs - row.spawnMs;
      row.audioSecondsPerSecond = (seconds * 1000) / row.elapsedMs;
      row.pcm = sha(pcm(readFileSync(path), rate));
      assert.equal(row.pcm, expected, 'PCM differs from the verified baseline');
    }
  } catch (error) {
    row.diagnostics = diagnostics;
    throw error;
  }
}

// File length after process close is independent of the reported clock.
// Count only positive evidence of a partial audio payload, not a missing
// file, a header, or a completed output waiting on process teardown.
export function stageExtent(bytes, expected) {
  if (bytes === null) return 'missing';
  if (!expected) return 'unverified';
  if (bytes <= 44) return 'empty-or-header';
  if (bytes === expected) return 'full';
  return bytes < expected ? 'partial' : 'oversized';
}

function summarize(rows) {
  const times = rows
    .filter((row) => !row.error)
    .map((row) => row.elapsedMs)
    .sort((a, b) => a - b);
  const n = times.length;
  const medianMs = (times[Math.floor((n - 1) / 2)] + times[Math.floor(n / 2)]) / 2;
  const { study, producer, action } = rows[0];
  emit({
    study,
    producer,
    action,
    attempts: rows.length,
    successes: n,
    ...(action === 'cancel'
      ? {
          extents: rows.reduce((counts, row) => {
            const key = row.extent ?? 'unknown';
            counts[key] = (counts[key] ?? 0) + 1;
            return counts;
          }, {}),
        }
      : {}),
    rangeMs: n ? [times[0], times.at(-1)] : null,
    medianMs: n ? medianMs : null,
    p95Ms: n >= 20 ? times[Math.ceil(0.95 * n) - 1] : null,
    ...(action === 'render' && n
      ? { audioSecondsPerSecondAtMedian: (seconds * 1000) / medianMs }
      : {}),
  });
}

// This entry is called after all four pinned CSDs, the recording and
// independent audio checks have passed, in the same private directory.
export async function measureOffline(context) {
  const { dir, engine, sha, projects, approved, expected } = context;
  emit({
    kind: 'welcome-offline',
    clock: 'performance.now milliseconds',
    node: process.version,
    platform: platform(),
    release: release(),
    arch: arch(),
    engine: sha(readFileSync(engine)),
    recording: approved.recording,
    seconds,
    warmups,
    recorded,
    profile: 'WAV stereo PCM16 44100 Hz ksmps 64',
    cancel:
      'first received progress >=5%, SIGKILL through diagnostic cleanup, partial stage required',
  });
  let failed = false;
  for (const study of ['original', 'edited']) {
    const project = sha(projects[study]);
    const rows = [];
    for (let pair = 0; pair < warmups + recorded; pair++) {
      for (const order of [0, 1]) {
        const i = (order + pair) % 2;
        const producer = ['TypeScript', 'Rust'][i];
        const input = join(dir, study + '-' + i + '.csd');
        const csd = sha(readFileSync(input));
        assert.equal(csd, approved[study][i]);
        const common = { study, project, csd, pair, order, producer, warmup: pair < warmups };
        const prefix = join(dir, study + '-' + pair + '-' + i);
        const destination = prefix + '.wav';
        // Leave the first verified WAV published while cancelling the
        // replacement. Retry can claim that name only after the prior
        // file is checked and explicitly removed by this harness.
        let prior;
        const attempts = [];
        for (const action of ['render', 'cancel', 'retry']) {
          const row = { ...common, action };
          const cancel = action === 'cancel';
          const path = prefix + '-' + action + '.stage.wav';
          try {
            try {
              await run(context, input, path, expected[study][i], row, cancel);
              if (!cancel) {
                linkSync(path, destination);
                prior = sha(readFileSync(destination));
              }
            } finally {
              row.stagedBytes = statSync(path, { throwIfNoEntry: false })?.size ?? null;
              rmSync(path, { force: true });
              row.cleanupMs = now();
              row.removed = !existsSync(path);
              if (cancel) {
                row.elapsedMs = row.requestMs === undefined ? null : row.cleanupMs - row.requestMs;
                const [render] = attempts;
                row.expectedBytes = render.error ? null : render.stagedBytes;
                row.extent = stageExtent(row.stagedBytes, row.expectedBytes);
                row.protected = prior !== undefined && sha(readFileSync(destination)) === prior;
                rmSync(destination);
                assert.ok(row.protected);
                assert.equal(row.extent, 'partial', 'no confirmed interrupted WAV: ' + row.extent);
              }
              assert.ok(row.removed);
            }
          } catch (error) {
            row.error = String(error);
            failed = true;
          }
          attempts.push(row);
        }
        rmSync(destination, { force: true });
        const [, cancel, retry] = attempts;
        cancel.retryVerified = !retry.error;
        if (!cancel.retryVerified && !cancel.error) cancel.error = 'retry failed';
        rows.push(...attempts);
        attempts.forEach(emit);
      }
    }
    for (const producer of ['TypeScript', 'Rust'])
      for (const action of ['render', 'cancel', 'retry'])
        summarize(rows.filter((r) => !r.warmup && r.producer === producer && r.action === action));
  }
  if (failed) process.exitCode = 1;
}
