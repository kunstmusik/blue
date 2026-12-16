#!/usr/bin/env node
import { execFileSync } from 'node:child_process';
import { cp, mkdir, readdir, rm } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { verifyArtifact } from '../../../native/blue-engine/scripts/verify-artifact.mjs';
import { parseTargetArgs } from '../../../native/blue-engine/scripts/target.mjs';

const appRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const stageRoot = join(appRoot, '.engine-stage');

export async function stageBlueEngine({
  target = parseTargetArgs([]),
  destination = stageRoot,
  verify = verifyArtifact,
  requireRuntimeScoreHost = true,
  probeRuntimeScoreHost = execFileSync,
} = {}) {
  const verified = await verify({ target });
  await rm(destination, { recursive: true, force: true });
  await mkdir(destination, { recursive: true });
  const executablePath = join(destination, verified.manifest.executableName);
  await cp(verified.executablePath, executablePath);
  await cp(verified.manifestPath, join(destination, 'artifact.json'));

  const entries = (await readdir(destination)).sort();
  const expected = ['artifact.json', verified.manifest.executableName].sort();
  if (
    entries.length !== expected.length ||
    entries.some((entry, index) => entry !== expected[index])
  ) {
    throw new Error(
      `BLUE_ENGINE_STAGE_INVALID: expected ${expected.join(', ')}, found ${entries.join(', ')}`,
    );
  }
  if (requireRuntimeScoreHost) {
    const report = JSON.parse(
      probeRuntimeScoreHost(executablePath, ['--probe-csound', '--json'], {
        encoding: 'utf8',
        timeout: 10_000,
      }),
    );
    const status = report?.csound?.runtimeScoreHost;
    if (report?.ready !== true || status !== 'available') {
      throw new Error(
        `BLUE_ENGINE_RUNTIME_SCORE_HOST_UNAVAILABLE: staged engine reports ${status ?? 'no status'}. Build Blue Engine with the stock Csound 7 plugin SDK and probe it with the stock Csound 7 library.`,
      );
    }
    const features = report.engine?.features;
    for (const feature of [
      'runtime-score-shared-v1',
      'runtime-score-shared-stock-v1',
      'live-mixer-v2',
      'live-mixer-instr-v1',
      'live-mixer-routing-v1',
      'live-orchestra-v1',
      'live-orchestra-structural-v1',
    ]) {
      if (!Array.isArray(features) || !features.includes(feature)) {
        throw new Error(
          `BLUE_ENGINE_PLAYBACK_FEATURE_MISSING: staged engine lacks ${feature}. Rebuild with the Csound 7 plugin SDK and check the selected library.`,
        );
      }
    }
    process.stdout.write(
      '[blue-engine] staged shared playback, live Orchestra and mixer routing are available\n',
    );
  }
  return {
    destination,
    executablePath,
    manifestPath: join(destination, 'artifact.json'),
  };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const staged = await stageBlueEngine({
    target: parseTargetArgs(),
  });
  process.stdout.write(`${staged.executablePath}\n`);
}
