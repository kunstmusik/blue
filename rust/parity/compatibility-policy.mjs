import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { csdDigest, requiresUnavailableRuntime } from './generation-policy.mjs';

export const sha256 = (input) => createHash('sha256').update(input).digest('hex');
export const notRun = Object.freeze({ status: 'not-run' });

function probe(render) {
  let csd;
  try {
    csd = render();
  } catch (error) {
    const diagnostic = error instanceof Error ? error.message : String(error);
    return {
      status: requiresUnavailableRuntime(diagnostic) ? 'unavailable' : 'failed',
      diagnostic,
    };
  }
  return { status: 'generated', sha256: csdDigest(csd) };
}

export function probePortable(doc) {
  return { realtime: probe(() => doc.toCSD()), disk: probe(() => doc.toDiskCSD()) };
}

// Keep the legacy baseline format and comparison independent of this report.
export function manifestRows(rows) {
  return rows.map(({ path, sha256, portableGeneration }) => {
    assert.ok(portableGeneration, path + ': XML must load before checking generation');
    const { original, canonicalReload } = portableGeneration;
    assert.deepEqual(canonicalReload, original, path + ': CSD generation changed after reload');
    assert.notEqual(original.disk.status, 'failed', path + ': ' + original.disk.diagnostic);
    if (original.realtime.status === 'unavailable') {
      return { path, sha256, diagnostic: original.realtime.diagnostic };
    }
    assert.equal(original.realtime.status, 'generated', path + ': ' + original.realtime.diagnostic);
    assert.equal(original.disk.status, 'generated', path + ': ' + original.disk.diagnostic);
    return { path, sha256, realtime: original.realtime.sha256, disk: original.disk.sha256 };
  });
}

// The legacy --out report retains full XML diagnostics. This inventory only
// needs counts and the first error to keep the joined report easy to review.
export function xmlOutcome(ok, diagnostics) {
  const warningCounts = new Map();
  for (const { severity, code } of diagnostics) {
    if (severity === 'warning') warningCounts.set(code, 1 + (warningCounts.get(code) ?? 0));
  }
  const firstError = diagnostics.find(({ severity }) => severity === 'error');
  return {
    status: ok ? 'verified' : 'failed',
    warningCounts: Object.fromEntries(warningCounts),
    ...(firstError && { firstError }),
  };
}

const desktopStages = ['compile', 'playback', 'offlineAudio'];

function checkFields(value, allowed, label) {
  assert.ok(value !== null && typeof value === 'object' && !Array.isArray(value), label);
  for (const key of Object.keys(value)) {
    assert.ok(allowed.includes(key), label + ': unknown field ' + key);
  }
}

function checkObservation(observation, label) {
  checkFields(observation, ['status', 'evidence', 'diagnostic'], label);
  assert.ok(
    ['verified', 'failed', 'unavailable'].includes(observation.status),
    label + ': expected verified, failed or unavailable',
  );
  assert.ok(
    typeof observation.evidence === 'string' && observation.evidence.trim(),
    label + ': missing evidence reference',
  );
  if (observation.status !== 'verified' || Object.hasOwn(observation, 'diagnostic')) {
    assert.ok(
      typeof observation.diagnostic === 'string' && observation.diagnostic.trim(),
      label + ': missing diagnostic',
    );
  }
}

export function desktopObservations(rows, input = { schemaVersion: 1, projects: [] }) {
  checkFields(input, ['schemaVersion', 'projects'], 'Desktop evidence');
  assert.equal(input.schemaVersion, 1, 'Unsupported desktop evidence schema');
  assert.ok(Array.isArray(input.projects), 'Desktop evidence needs a projects array');
  const sources = new Map(rows.map(({ path, sha256 }) => [path, sha256]));
  const result = new Map();
  for (const row of input.projects) {
    checkFields(row, ['path', 'sha256', ...desktopStages], 'Desktop observation');
    const { path, sha256, ...stages } = row;
    assert.ok(sources.has(path), 'Desktop evidence names an unknown path: ' + path);
    assert.equal(sha256, sources.get(path), path + ': desktop evidence source SHA-256 mismatch');
    assert.ok(!result.has(path), path + ': duplicate desktop evidence');
    assert.ok(Object.keys(stages).length, path + ': no desktop observations supplied');
    for (const [stage, observation] of Object.entries(stages)) {
      checkObservation(observation, path + ' ' + stage);
    }
    result.set(path, stages);
  }
  return new Map(
    rows.map(({ path }) => [
      path,
      Object.fromEntries(
        desktopStages.map((stage) => [stage, result.get(path)?.[stage] ?? notRun]),
      ),
    ]),
  );
}
