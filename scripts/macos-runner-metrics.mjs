const conclusions = new Set([
  'success',
  'failure',
  'cancelled',
  'timed_out',
  'skipped',
  'neutral',
  'action_required',
  'stale',
  'startup_failure',
]);

function id(value) {
  return Number.isSafeInteger(value) && value > 0 ? value : '?';
}

function seconds(start, end) {
  return end >= start ? (end - start) / 1000 : null;
}

function measure({ runId, attempt, startedAt }, job) {
  const created = Date.parse(job.created_at);
  const started = Date.parse(job.started_at);
  const completed = Date.parse(job.completed_at);
  // A failed-jobs rerun can include earlier successes in the attempt response.
  if (
    attempt > 1 &&
    ((Number.isSafeInteger(job.run_attempt) && job.run_attempt < attempt) ||
      started < Date.parse(startedAt) ||
      created < Date.parse(startedAt) ||
      started < created)
  )
    return null;

  const result = conclusions.has(job.conclusion)
    ? job.conclusion
    : job.conclusion == null
      ? 'pending'
      : 'unknown';
  const cancelled = result === 'cancelled' && Array.isArray(job.steps) && job.steps.length === 0;
  // GitHub can report creation as the start even when no runner was assigned.
  const unassigned = cancelled && (job.runner_id === 0 || job.runner_id === null);
  const label =
    (Array.isArray(job.labels) ? job.labels : []).find(
      (value) => typeof value === 'string' && /^macos-(?:latest|\d+)(?:-[a-z0-9]+)*$/.test(value),
    ) ?? '?';
  const names = new Map([
    ['checks / gpui', 'GPUI'],
    ['audio / Stock Csound (darwin-arm64)', 'Csound'],
    ['installers / macos-arm64', 'Installer'],
    [`checks / physical-midi (${label})`, 'MIDI'],
    [`checks / Reference workspace (${label})`, 'Reference'],
  ]);
  return {
    run: id(runId),
    attempt: id(attempt),
    job: `${names.get(job.name) ?? 'Job'} ${id(job.id)}`,
    label,
    result,
    cancelled,
    miss: job.acquisitionMiss === true,
    queue: seconds(created, unassigned ? completed : started),
    runner: unassigned ? 0 : seconds(started, completed),
  };
}

function totals(title, rows) {
  function duration(field) {
    const known = rows.map((row) => row[field]).filter((value) => value !== null);
    return known.length === 0
      ? '?'
      : `${known.reduce((a, b) => a + b, 0)}${known.length < rows.length ? ' + ?' : ''}`;
  }
  const results = new Map();
  for (const { result } of rows) results.set(result, (results.get(result) ?? 0) + 1);
  const counts = Array.from(results, ([name, count]) => `${count} ${name}`).join(', ');
  return `| ${title} | ${rows.length} | ${counts} | ${duration('queue')} | ${duration('runner')} | ${rows.filter((row) => row.cancelled).length} | ${rows.filter((row) => row.miss).length} |`;
}

export function macosSummary(attempts) {
  const rows = attempts.flatMap((attempt) =>
    attempt.jobs.map((job) => measure(attempt, job)).filter(Boolean),
  );
  const lines = ['## macOS runner metrics', ''];
  if (!rows.length) return [...lines, 'No new macOS jobs in the supplied attempts.', ''].join('\n');
  lines.push(
    '| Run / attempt | Job | Label | Result | Queue (s) | Runner (s) | Zero-step cancellations | Confirmed acquisition misses |',
    '| --- | --- | --- | --- | ---: | ---: | ---: | ---: |',
    ...rows.map(
      (row) =>
        `| ${row.run} / ${row.attempt} | ${row.job} | ${row.label} | ${row.result} | ${row.queue ?? '?'} | ${row.runner ?? '?'} | ${Number(row.cancelled)} | ${Number(row.miss)} |`,
    ),
    '',
    '| Run | Jobs | Results | Queue (s) | Runner (s) | Zero-step cancellations | Confirmed acquisition misses |',
    '| --- | ---: | --- | ---: | ---: | ---: | ---: |',
  );
  const byAttempt = Map.groupBy(rows, (row) =>
    row.attempt === 1 ? `${row.run} first` : `${row.run} attempt ${row.attempt}`,
  );
  for (const [name, jobs] of byAttempt) lines.push(totals(name, jobs));
  const byKind = Map.groupBy(rows, (row) => (row.attempt === 1 ? 'First attempts' : 'Retries'));
  if (byKind.size > 1 && byAttempt.size > byKind.size) {
    for (const [name, jobs] of byKind) lines.push(totals(name, jobs));
  }
  lines.push(
    totals('Total', rows),
    '',
    'Times sum job intervals, including overlapping jobs. Runner seconds are elapsed estimates only. Billing may differ. ? means unavailable.',
    '',
  );
  return lines.join('\n');
}
