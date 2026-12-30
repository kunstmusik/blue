import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { parse } from 'yaml';
import { recover, watch } from './macos-runners.mjs';

const run = {
  id: 100,
  run_attempt: 1,
  status: 'completed',
  conclusion: 'failure',
  run_started_at: '2026-12-30T07:40:35Z',
  head_sha: 'a'.repeat(40),
  repository: { full_name: 'kunstmusik/blue' },
  path: '.github/workflows/develop.yml',
  event: 'push',
  head_branch: 'codex/rust-gpui',
};
const job = {
  id: 123,
  run_id: run.id,
  run_attempt: 1,
  head_sha: run.head_sha,
  status: 'completed',
  conclusion: 'cancelled',
  runner_id: 0,
  runner_name: '',
  steps: [],
  name: 'installers / macos-arm64',
  labels: ['macos-26'],
  created_at: '2026-12-30T07:40:36Z',
  completed_at: '2026-12-30T07:55:38Z',
};
const note = {
  path: '.github',
  annotation_level: 'failure',
  message: 'The job was not acquired by Runner of type hosted even after multiple attempts',
};

const capacity = {
  path: '.github',
  annotation_level: 'notice',
  message:
    'Due to capacity constraints, jobs targeting macOS arm64 runners may experience longer queue times.',
};

function fixture() {
  const posts = [],
    waits = [],
    messages = [];
  const data = structuredClone({
    run,
    jobs: [job],
    annotations: [note, capacity],
    pr: { state: 'open', head: { sha: run.head_sha }, base: { ref: 'develop' } },
  });
  function api(path, method = 'GET') {
    if (method === 'POST') {
      posts.push(path);
      return;
    }
    if (path === 'actions/runs/100') return structuredClone(data.run);
    if (path === 'pulls/23') return structuredClone(data.pr);
    if (
      path ===
      'actions/workflows/pr.yml/runs?event=pull_request&head_sha=' + run.head_sha + '&per_page=1'
    )
      return { workflow_runs: [{ id: data.latest ?? run.id }] };
    if (/^actions\/runs\/100\/attempts\/[1-3]\/jobs\?per_page=100$/.test(path))
      return { total_count: data.count ?? data.jobs.length, jobs: structuredClone(data.jobs) };
    if (/^check-runs\/\d+\/annotations\?per_page=100$/.test(path)) return data.annotations;
    assert.fail('Unexpected request ' + path);
  }
  const hooks = {
    api,
    wait: async (ms) => {
      waits.push(ms);
    },
    write: (value) => {
      messages.push(value);
    },
  };
  return { data, posts, waits, messages, hooks };
}

test('a single delayed request recovers multiple confirmed misses and leaves passing jobs alone', async () => {
  const { data, posts, waits, messages, hooks } = fixture();
  data.jobs.push(
    { ...job, id: 124, name: 'audio / Stock Csound (darwin-arm64)', labels: ['macos-15'] },
    { ...job, id: 125, conclusion: 'success', runner_id: 43, steps: [{}] },
    { ...job, id: 126, conclusion: 'skipped', labels: [] },
  );
  await recover(100, 1, hooks);
  assert.deepEqual(waits, [60_000]);
  assert.deepEqual(posts, ['actions/runs/100/rerun-failed-jobs']);
  assert.match(messages[0], /2 cancelled/);
});

test('run identity, conclusion, attribution, target and absence of execution are mandatory', async () => {
  for (const [name, mutate] of Object.entries({
    cancelled: (d) => (d.run.conclusion = 'cancelled'),
    successful: (d) => (d.run.conclusion = 'success'),
    running: (d) => (d.run.status = 'in_progress'),
    unrelated: (d) => (d.run.path = '.github/workflows/release.yml'),
    branch: (d) => (d.run.head_branch = 'elsewhere'),
    fork: (d) => (d.run.repository.full_name = 'other/blue'),
    dispatch: (d) => (d.run.event = 'workflow_dispatch'),
    wrongRun: (d) => d.jobs[0].run_id++,
    stale: (d) => d.jobs[0].run_attempt++,
    changed: (d) => (d.jobs[0].head_sha = 'b'.repeat(40)),
    carried: (d) => (d.jobs[0].created_at = '2026-12-29T00:00:00Z'),
    windows: (d) => (d.jobs[0].labels = ['windows-2022']),
    intel: (d) => (d.jobs[0].labels = ['macos-26-intel']),
    custom: (d) => d.jobs[0].labels.push('self-hosted'),
    unknown: (d) => (d.jobs[0].name = 'other'),
    started: (d) => d.jobs[0].steps.push({}),
    missing: (d) => delete d.jobs[0].steps,
    assigned: (d) => (d.jobs[0].runner_id = 1),
    runner: (d) => (d.jobs[0].runner_name = 'mac'),
    execution: (d) => (d.jobs[0].conclusion = 'failure'),
    timeout: (d) => (d.jobs[0].conclusion = 'timed_out'),
    mixed: (d) => d.jobs.push({ ...job, id: 42, labels: ['ubuntu-24.04'], conclusion: 'failure' }),
    ambiguous: (d) => d.jobs.push({ ...job, id: 43, runner_id: 12 }),
    missingNote: (d) => (d.annotations = []),
    conflicting: (d) => d.annotations.push({ ...note, message: 'Cancelled by user' }),
    truncated: (d) => d.annotations.push(...Array(98).fill(capacity)),
    notice: (d) => (d.annotations[0].annotation_level = 'notice'),
    unrelatedNote: (d) => (d.annotations[0].message = 'Cancelled by user'),
  })) {
    const { data, posts, waits, hooks } = fixture();
    mutate(data);
    await recover(100, 1, hooks);
    assert.deepEqual(posts, [], name);
    assert.deepEqual(waits, [], name);
  }
});

test('a PR awaiting approval has no jobs to recover or charge', async () => {
  const { data, posts, messages, hooks } = fixture();
  data.run.conclusion = 'action_required';
  data.jobs = [];
  await recover(100, 1, hooks);
  assert.match(messages[0], /No new macOS jobs/);
  assert.deepEqual(posts, []);
});

test('a truncated jobs response cannot conceal a test failure', async () => {
  const { data, posts, hooks } = fixture();
  data.count = 101;
  await assert.rejects(recover(100, 1, hooks), /Incomplete/);
  assert.deepEqual(posts, []);
});

test('a new attempt, cancellation, or superseded pull request during backoff vetoes recovery', async () => {
  for (const change of [
    (d) => d.run.run_attempt++,
    (d) => d.jobs.push({ ...job, id: 44, conclusion: 'failure', steps: [{}] }),
    (d) => d.annotations.push({ ...note, message: 'Conflicting annotation' }),
    (d) => (d.run.conclusion = 'cancelled'),
    (d) => (d.run.status = 'queued'),
    (d) => (d.pr.state = 'closed'),
    (d) => (d.latest = 101),
    (d) => (d.pr.head.sha = 'b'.repeat(40)),
    (d) => (d.pr.base.ref = 'other'),
    null,
  ]) {
    const { data, posts, hooks } = fixture();
    Object.assign(data.run, {
      path: '.github/workflows/pr.yml',
      event: 'pull_request',
      pull_requests: [{ number: 23 }],
    });
    hooks.wait = async () => {
      change?.(data);
    };
    await recover(100, 1, hooks);
    assert.equal(posts.length, change ? 0 : 1);
  }
});

test('watch tolerates delayed acknowledgement and stops after two retries even if every attempt fails', async () => {
  const { data, hooks, posts, waits } = fixture();
  let queries = 0;
  hooks.wait = async (ms) => {
    waits.push(ms);
    if (ms === 30000 && ++queries % 2 === 0) {
      data.run.run_attempt++;
      data.jobs[0].run_attempt++;
    }
    assert.ok(waits.length < 10);
  };
  await watch(100, hooks);
  assert.deepEqual(waits, [60000, 30000, 30000, 120000, 30000, 30000]);
  assert.equal(posts.length, 2);
  await recover(100, 1, hooks);
  assert.equal(posts.length, 2);
});

test('the listener uses only the default branch and has no access to contributor code or caches', () => {
  const workflow = parse(
    readFileSync(new URL('../.github/workflows/macos-recovery.yml', import.meta.url), 'utf8'),
  );
  assert.deepEqual(workflow.on, {
    workflow_run: { workflows: ['Develop', 'PR'], types: ['completed'] },
  });
  assert.deepEqual(workflow.permissions, {});
  assert.deepEqual(Object.keys(workflow.jobs), ['macos-report']);
  const listener = workflow.jobs['macos-report'];
  assert.equal(listener['runs-on'], 'ubuntu-24.04');
  assert.deepEqual(listener.permissions, {
    actions: 'write',
    checks: 'read',
    contents: 'read',
    'pull-requests': 'read',
  });
  assert.deepEqual(
    listener.steps.map((step) => step.uses),
    ['actions/checkout@v5', 'actions/setup-node@v5', undefined],
  );
  assert.equal(listener.steps[0].with.ref, '${{ github.sha }}');
  assert.equal(listener.steps[0].with['persist-credentials'], false);
  assert.equal(listener.steps[1].with['package-manager-cache'], false);
  assert.equal(
    listener.steps[2].run,
    'node scripts/macos-runners.mjs --recover "$SOURCE_ID" "$SOURCE_ATTEMPT"',
  );
  assert.equal(
    listener.steps[2].env.SOURCE_ATTEMPT,
    '${{ github.event.workflow_run.run_attempt }}',
  );
});
