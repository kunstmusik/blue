import assert from 'node:assert/strict';
import test from 'node:test';
import { macosSummary } from './macos-runner-metrics.mjs';

const at = (seconds) => new Date(seconds * 1000).toISOString();
const job = {
  id: 9,
  name: 'checks / gpui',
  labels: ['macos-26'],
  created_at: at(0),
  started_at: at(2),
  completed_at: at(30),
  steps: [{ number: 1 }],
  conclusion: 'success',
  runner_id: 7,
};
const attempt = { runId: 1, attempt: 1, startedAt: at(0), jobs: [job] };

test('no assignment uses the entire wait, independently of a confirmed acquisition miss', () => {
  const cancelled = { ...job, conclusion: 'cancelled', steps: [], started_at: at(0), runner_id: 0 };
  const summary = macosSummary([
    {
      ...attempt,
      jobs: [
        { ...cancelled, acquisitionMiss: true },
        { ...cancelled, id: 10, runner_id: null, started_at: null },
        { ...cancelled, id: 11, runner_id: 5, started_at: at(10) },
        { ...job, id: 12, conclusion: 'cancelled' },
      ],
    },
  ]);
  assert.ok(summary.includes('| 1 / 1 | GPUI 9 | macos-26 | cancelled | 30 | 0 | 1 | 1 |'));
  assert.ok(summary.includes('| 1 / 1 | GPUI 10 | macos-26 | cancelled | 30 | 0 | 1 | 0 |'));
  assert.ok(summary.includes('| Total | 4 | 4 cancelled | 72 | 48 | 3 | 1 |'));
});

test('new IDs for carried successes do not repeat elapsed time, including in a retry-only report', () => {
  const retry = {
    ...attempt,
    attempt: 2,
    startedAt: at(40),
    jobs: [
      { ...job, id: 11 },
      { ...job, id: 12, created_at: at(41) },
      { ...job, id: 13, run_attempt: 1, started_at: null },
      {
        ...job,
        id: 14,
        name: 'audio / Stock Csound (darwin-arm64)',
        labels: ['arm64', 'macos-15'],
        created_at: at(41),
        started_at: at(48),
        completed_at: at(60),
        conclusion: 'failure',
      },
    ],
  };
  const summary = macosSummary([attempt, retry, { ...attempt, runId: 2 }]);
  assert.ok(summary.includes('| 1 first | 1 | 1 success | 2 | 28 |'));
  assert.ok(summary.includes('| 1 / 2 | Csound 14 | macos-15 | failure | 7 | 12 |'));
  assert.ok(summary.includes('| 1 attempt 2 | 1 | 1 failure | 7 | 12 |'));
  assert.ok(summary.includes('| 2 first | 1 | 1 success | 2 | 28 |'));
  assert.ok(summary.includes('| First attempts | 2 | 2 success | 4 | 56 |'));
  assert.ok(summary.includes('| Retries | 1 | 1 failure | 7 | 12 |'));
  assert.ok(summary.includes('| Total | 3 | 2 success, 1 failure | 11 | 68 |'));
  assert.ok(macosSummary([retry]).includes('| Total | 1 | 1 failure | 7 | 12 |'));
});

test('missing or reversed timestamps stay unknown, including partial sums', () => {
  const summary = macosSummary([
    {
      ...attempt,
      jobs: [job, { ...job, started_at: null }, { ...job, created_at: at(8), completed_at: at(1) }],
    },
  ]);
  assert.ok(summary.includes('| Total | 3 | 3 success | 2 + ? | 28 + ? |'));
  assert.match(macosSummary([]), /No new macOS jobs/);
});

test('never emit arbitrary metadata in the Markdown report', () => {
  const raw = '\n| @someone <script> ::warning::';
  const summary = macosSummary([
    {
      ...attempt,
      runId: raw,
      attempt: raw,
      jobs: [{ ...job, name: raw, id: raw, conclusion: raw, labels: ['macos-26' + raw] }],
    },
  ]);
  assert.doesNotMatch(summary, /someone|script|warning/);
});
