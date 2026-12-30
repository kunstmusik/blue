// The privileged listener uses default-branch code and GitHub metadata only.
// Do not check out the source run or download artifacts to make a retry decision.
import { execFileSync } from 'node:child_process';
import { appendFileSync } from 'node:fs';
import { setTimeout as sleep } from 'node:timers/promises';
import { macosSummary } from './macos-runner-metrics.mjs';

const repo = 'kunstmusik/blue';
const branches = new Set(['develop', 'main', 'codex/rust-gpui']);
const targets = new Map([
  ['checks / gpui', 'macos-26'],
  ['checks / Reference workspace (macos-26)', 'macos-26'],
  ['installers / macos-arm64', 'macos-26'],
  ['audio / Stock Csound (darwin-arm64)', 'macos-15'],
]);

function github(path, method = 'GET') {
  const output = execFileSync(
    'gh',
    ['api', '--hostname', 'github.com', '--method', method, 'repos/' + repo + '/' + path],
    {
      encoding: 'utf8',
      timeout: 30000,
      maxBuffer: 4 * 1024 * 1024,
    },
  );
  return method === 'GET' ? JSON.parse(output) : undefined;
}

function id(value) {
  const number = Number(value);
  if (!Number.isSafeInteger(number) || number < 1) throw new Error('Expected a positive integer');
  return number;
}

function acquisitionMiss(job, api) {
  if (
    job.conclusion !== 'cancelled' ||
    job.runner_id !== 0 ||
    job.runner_name ||
    !Array.isArray(job.steps) ||
    job.steps.length !== 0
  )
    return false;
  const annotations = api(`check-runs/${id(job.id)}/annotations?per_page=100`);
  if (!Array.isArray(annotations) || annotations.length >= 100) return false;
  let failures = 0;
  for (const note of annotations) {
    if (note.path !== '.github') return false;
    if (
      note.annotation_level === 'failure' &&
      note.message ===
        'The job was not acquired by Runner of type hosted even after multiple attempts'
    ) {
      failures++;
    } else if (
      note.annotation_level !== 'notice' ||
      note.message !==
        'Due to capacity constraints, jobs targeting macOS arm64 runners may experience longer queue times.'
    ) {
      return false;
    }
  }
  return failures === 1;
}

export function inspectAttempt(run, api = github) {
  const runId = id(run.id);
  const attempt = id(run.run_attempt);
  const result = api(`actions/runs/${runId}/attempts/${attempt}/jobs?per_page=100`);
  if (!Array.isArray(result.jobs) || result.jobs.length !== result.total_count) {
    throw new Error('Incomplete job list, refusing recovery');
  }
  const jobs = result.jobs
    .filter((job) => job.labels?.some((label) => label.startsWith('macos-')))
    .map((job) => ({ ...job, acquisitionMiss: acquisitionMiss(job, api) }));
  const failed = result.jobs.filter((job) => !['success', 'skipped'].includes(job.conclusion));
  const eligible = jobs.filter(
    (job) =>
      job.acquisitionMiss &&
      job.run_id === runId &&
      job.run_attempt === attempt &&
      job.head_sha === run.head_sha &&
      job.status === 'completed' &&
      job.labels.length === 1 &&
      targets.get(job.name) === job.labels[0] &&
      Date.parse(job.created_at) >= Date.parse(run.run_started_at) &&
      Date.parse(job.completed_at) >= Date.parse(job.created_at),
  );
  return {
    runId,
    attempt,
    startedAt: run.run_started_at,
    jobs,
    retryable:
      failed.length > 0 &&
      failed.length === eligible.length &&
      result.jobs.every((job) => job.status === 'completed'),
  };
}

function currentSource(run, api) {
  if (run.repository?.full_name !== repo) return false;
  if (run.path === '.github/workflows/develop.yml' && run.event === 'push') {
    return branches.has(run.head_branch);
  }
  if (
    run.path !== '.github/workflows/pr.yml' ||
    run.event !== 'pull_request' ||
    run.pull_requests?.length !== 1
  )
    return false;
  const pr = api('pulls/' + id(run.pull_requests[0].number));
  if (pr.state !== 'open' || !branches.has(pr.base.ref) || pr.head.sha !== run.head_sha)
    return false;
  // Reopening a PR can start a replacement run on the same commit. An old
  // rerun would compete for its concurrency group and cancel the newer run.
  const latest = api(
    `actions/workflows/pr.yml/runs?event=pull_request&head_sha=${encodeURIComponent(run.head_sha)}&per_page=1`,
  );
  return latest.workflow_runs[0]?.id === run.id;
}

function report(message) {
  console.log(message);
  if (process.env.GITHUB_STEP_SUMMARY)
    appendFileSync(process.env.GITHUB_STEP_SUMMARY, message + '\n');
}

// One completed event can request at most one retry. Counting every attempt,
// including manual reruns, gives GitHub a durable upper bound across listeners.
export async function recover(runId, attempt, { api = github, wait = sleep, write = report } = {}) {
  const path = 'actions/runs/' + id(runId);
  const run = api(path);
  if (run.id !== runId || run.status !== 'completed' || run.run_attempt !== id(attempt))
    return write('Stale completion.');
  const snapshot = inspectAttempt(run, api);
  write(macosSummary([snapshot]));
  if (run.conclusion !== 'failure') return write('No retry for this conclusion.');
  if (attempt > 2) return write('Retry budget exhausted.');
  if (!snapshot.retryable)
    return write(
      'Failures include more than unassigned Mac jobs, or acquisition evidence is missing.',
    );
  if (!currentSource(run, api)) return write('Source is ineligible or superseded.');
  await wait(attempt * 60_000);
  const confirmed = inspectAttempt(run, api);
  if (!confirmed.retryable || !currentSource(run, api)) return write('Recovery evidence changed.');
  const latest = api(path);
  if (
    latest.id !== run.id ||
    latest.head_sha !== run.head_sha ||
    latest.run_attempt !== attempt ||
    latest.status !== 'completed' ||
    latest.conclusion !== 'failure'
  )
    return write('Stale completion.');
  // Multiple unassigned jobs can share a run. The endpoint retries them in
  // one request. Never submit it on mixed or ambiguous failures.
  api(path + '/rerun-failed-jobs', 'POST');
  write(`Requested retry ${attempt} of 2 for run ${runId}.`);
  return true;
}

// Use from a trusted checkout until the listener reaches the default branch.
// Follow only this run and the retries we request. Stop if the attempt changes
// independently or GitHub never acknowledges a request.
export async function watch(runId, { api = github, wait = sleep, write = report } = {}) {
  const path = 'actions/runs/' + id(runId);
  let expected;
  let pending = 0;
  for (;;) {
    const run = api(path);
    expected ??= id(run.run_attempt);
    if (run.run_attempt === expected - 1 && pending > 0) {
      pending--;
    } else if (run.run_attempt !== expected) {
      throw new Error('The expected attempt is no longer current or was not acknowledged');
    } else if (run.status === 'completed') {
      if (!(await recover(runId, expected, { api, wait, write }))) return;
      expected++;
      pending = 4;
    }
    await wait(30_000);
  }
}

if (import.meta.main) {
  const args = process.argv.slice(2);
  if (args[0] === '--watch' && args.length === 2) {
    await watch(id(args[1]));
  } else if (args[0] === '--recover' && args.length === 3) {
    await recover(id(args[1]), id(args[2]));
  } else {
    const firstOnly = args[0] === '--first';
    if (firstOnly) args.shift();
    if (!args.length) throw new Error('Supply one or more GitHub run IDs');
    const attempts = [];
    for (const runId of new Set(args.map(id))) {
      const path = 'actions/runs/' + runId;
      const count = firstOnly ? 1 : id(github(path).run_attempt);
      for (let n = 1; n <= count; n++)
        attempts.push(inspectAttempt(github(path + '/attempts/' + n)));
    }
    report(macosSummary(attempts));
  }
}
