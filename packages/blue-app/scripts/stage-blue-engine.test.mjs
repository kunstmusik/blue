import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { mkdtemp, readFile, readdir, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { stageBlueEngine } from './stage-blue-engine.mjs';

test('stages exactly one verified engine and its manifest', async () => {
  const root = await mkdtemp(join(tmpdir(), 'blue-engine-stage-'));
  const source = join(root, 'source-engine');
  const manifestPath = join(root, 'artifact.json');
  const destination = join(root, 'stage');
  await writeFile(source, 'engine');
  await writeFile(manifestPath, '{"schemaVersion":1}\n');
  await writeFile(join(root, 'stale'), 'stale');

  await stageBlueEngine({
    target: {
      platform: 'darwin',
      arch: 'arm64',
      key: 'darwin-arm64',
      executableName: 'blue-engine',
      triplet: 'blue-arm64-osx',
    },
    destination,
    requireRuntimeScoreHost: false,
    verify: async () => ({
      executablePath: source,
      manifestPath,
      manifest: { executableName: 'blue-engine' },
    }),
  });

  assert.deepEqual((await readdir(destination)).sort(), ['artifact.json', 'blue-engine']);
  assert.equal(await readFile(join(destination, 'blue-engine'), 'utf8'), 'engine');
});

test('does not stage an artifact that fails verification', async () => {
  const root = await mkdtemp(join(tmpdir(), 'blue-engine-stage-reject-'));
  await assert.rejects(
    stageBlueEngine({
      destination: join(root, 'stage'),
      verify: async () => {
        throw new Error('BLUE_ENGINE_HASH_MISMATCH');
      },
    }),
    /BLUE_ENGINE_HASH_MISMATCH/,
  );
});

test('requires an available Csound voice host from the executable copied into the package stage', async () => {
  const root = await mkdtemp(join(tmpdir(), 'blue-engine-stage-csound-'));
  const source = join(root, 'source-engine');
  const manifestPath = join(root, 'artifact.json');
  const destination = join(root, 'stage');
  const executableName = process.platform === 'win32' ? 'blue-engine.exe' : 'blue-engine';
  await writeFile(source, 'engine');
  await writeFile(manifestPath, '{}');

  const required = [
    'runtime-score-shared-v1',
    'runtime-score-shared-stock-v1',
    'live-mixer-v2',
    'live-mixer-instr-v1',
    'live-mixer-routing-v1',
    'live-orchestra-v1',
    'live-orchestra-structural-v1',
  ];
  for (const [runtimeScoreHost, missing] of [
    ['unsupported-mode'],
    [undefined],
    ['available'],
    ...required.map((feature) => ['available', feature]),
  ]) {
    const staging = stageBlueEngine({
      destination,
      verify: async () => ({ executablePath: source, manifestPath, manifest: { executableName } }),
      probeRuntimeScoreHost(executable, args) {
        assert.equal(executable, join(destination, executableName));
        assert.deepEqual(args, ['--probe-csound', '--json']);
        assert.equal(readFileSync(executable, 'utf8'), 'engine');
        return JSON.stringify({
          ready: true,
          engine: { features: required.filter((feature) => feature !== missing) },
          csound: { runtimeScoreHost },
        });
      },
    });
    if (missing) {
      await assert.rejects(staging, new RegExp(`BLUE_ENGINE_PLAYBACK_FEATURE_MISSING.*${missing}`));
    } else if (runtimeScoreHost === 'available') {
      assert.equal((await staging).executablePath, join(destination, executableName));
    } else {
      await assert.rejects(staging, /BLUE_ENGINE_RUNTIME_SCORE_HOST_UNAVAILABLE/);
    }
  }
});
