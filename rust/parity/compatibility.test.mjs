import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { approvedJavaInputs, javaProfileOutcome } from './compatibility-java.mjs';
import {
  desktopObservations,
  manifestRows,
  notRun,
  probePortable,
  sha256,
} from './compatibility-policy.mjs';

const source = { path: 'examples/piece.blue', sha256: sha256('piece') };
const alias = { ...source, path: 'packages/blue-app/assets/examples/piece.blue' };
const diagnostic =
  '/blueData/score/soundObject: blue.soundObject.PythonObject requires an external score runtime.';
const csd = '<CsScore>i1 0 2</CsScore>';
const generated = { status: 'generated', sha256: sha256(csd) };

test('host-free profiles are measured independently and canonical reload must agree', () => {
  const original = probePortable({
    toCSD() {
      throw new Error(diagnostic);
    },
    toDiskCSD: () => csd,
  });
  assert.deepEqual(original, { realtime: { status: 'unavailable', diagnostic }, disk: generated });
  const row = { ...source, portableGeneration: { original, canonicalReload: original } };
  assert.deepEqual(manifestRows([row]), [{ ...source, diagnostic }]);
  assert.throws(
    () => manifestRows([{ ...row, portableGeneration: { original, canonicalReload: {} } }]),
    /piece\.blue: CSD generation changed after reload/,
  );
  assert.throws(() => manifestRows([source]), /piece\.blue: XML must load/);
});

test('an unexpected disk failure stays visible even when realtime needs a runtime', () => {
  const original = probePortable({
    toCSD() {
      throw new Error(diagnostic);
    },
    toDiskCSD() {
      throw new Error('invalid score');
    },
  });
  assert.deepEqual(original.disk, { status: 'failed', diagnostic: 'invalid score' });
  assert.throws(
    () =>
      manifestRows([{ ...source, portableGeneration: { original, canonicalReload: original } }]),
    /piece\.blue: invalid score/,
  );
});

test('desktop evidence stays scoped to its exact path, digest, and workflow', () => {
  const compile = { status: 'verified', evidence: 'openspec/evidence.md#compile' };
  const offlineAudio = {
    status: 'unavailable',
    diagnostic: 'An audio fixture is missing',
    evidence: 'openspec/evidence.md#disk',
  };
  const row = { ...source, compile, offlineAudio };
  const observations = desktopObservations([source, alias], { schemaVersion: 1, projects: [row] });
  assert.deepEqual(observations.get(source.path), { compile, playback: notRun, offlineAudio });
  assert.deepEqual(observations.get(alias.path), {
    compile: notRun,
    playback: notRun,
    offlineAudio: notRun,
  });
  const rejects = (projects, error) =>
    assert.throws(() => desktopObservations([source], { schemaVersion: 1, projects }), error);
  rejects([{ ...row, sha256: sha256('changed') }], /source SHA-256 mismatch/);
  rejects([{ ...row, path: alias.path }], /unknown path/);
  rejects([row, row], /duplicate desktop evidence/);
  rejects([{ ...row, offlineAudio: { ...offlineAudio, diagnostic: '' } }], /missing diagnostic/);
  rejects([{ ...row, compile: { ...compile, evidence: '' } }], /missing evidence reference/);
  rejects([{ ...row, compile: { ...compile, status: 'generated' } }], /expected verified/);
  rejects([{ ...row, render: compile }], /unknown field render/);
});

test('Java runs can select only reviewed exact source bytes by case ID', (t) => {
  const root = mkdtempSync(join(tmpdir(), 'blue-approval-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const relative = 'rust/parity/fixtures/python-score.blue';
  const file = join(root, relative);
  mkdirSync(join(root, 'rust/parity/fixtures'), { recursive: true });
  const bytes = readFileSync(new URL('./fixtures/python-score.blue', import.meta.url));
  writeFileSync(file, bytes);
  const [approved] = approvedJavaInputs(['python-score'], root);
  assert.deepEqual(approved, { id: 'python-score', path: relative, sha256: sha256(bytes), bytes });
  assert.throws(() => approvedJavaInputs(['python-score', 'python-score'], root), /Duplicate/);
  assert.throws(() => approvedJavaInputs(['python-score', relative], root), /no reviewed approval/);
  writeFileSync(file, Buffer.concat([bytes, Buffer.from('\n')]));
  assert.throws(() => approvedJavaInputs(['python-score'], root), /approval SHA-256 mismatch/);
});

test('abnormal Java host output fails only the measured profile', () => {
  const profile = (result) => javaProfileOutcome(result, 'project.blue', 'helper.jar');
  assert.deepEqual(profile({ status: null, signal: 'SIGKILL', stderr: '' }), {
    status: 'failed',
    diagnostic: 'Native blue-host terminated by SIGKILL',
  });
  assert.deepEqual(profile({ status: 0, stdout: 'unstructured output' }), {
    status: 'failed',
    diagnostic: 'Native blue-host returned no Csound score',
  });
  assert.deepEqual(profile({ status: 0, stdout: csd }), generated);
});
