// SPDX-License-Identifier: GPL-3.0-or-later
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { test } = require('node:test');

function fixture(t, { tornReceipt = false } = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'blue fixture '));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const launcher = path.join(dir, 'launch-mixer.cjs');
  fs.copyFileSync(path.join(__dirname, 'launch-mixer.cjs'), launcher);
  for (const name of ['fixture.blue', 'cold-crossfeed.xml', 'stem.wav', 'workload.json'])
    fs.writeFileSync(path.join(dir, name), `original ${name}`);
  const simulateBlue = path.join(dir, 'simulate.cjs');
  fs.writeFileSync(
    simulateBlue,
    `
    const fs = require('node:fs');
    const path = require('node:path');
    const env = process.env;
    if (!env.BLUE_VERIFY_USER_DATA_PATH) return;
    if (env.ELECTRON_RUN_AS_NODE || env.BLUE_ENGINE_PATH || env.BLUE_SHARED_PLAYBACK_TEST_PROFILE)
      throw new Error('Inherited a foreign runtime or fake audio profile');
    if ((env.BLUE_SHARED_PLAYBACK_DEVICE_PROFILE === '1') !== (env.BLUE_LIVE_MIXER_DEVICE_VARIANT === 'interactive'))
      throw new Error('Wrong physical shared profile');
    fs.writeFileSync('fixture.blue', 'edited copy');
    fs.writeFileSync(path.join(env.BLUE_VERIFY_USER_DATA_PATH, 'program-settings.json'), JSON.stringify({
      realtimeRender: { audioOutText: 'dac:2', audioDriver: 'alsa', privateSetting: 'excluded' },
    }));
    if (env.BLUE_LIVE_MIXER_DEVICE_VARIANT === 'interactive') {
      const rows = [10000, 20000, 30000, 40000, 50000].map((frame) => JSON.stringify({
        outcome: 'applied', sampleFrame: String(frame), engineGeneration: '4',
      }));
      if (${tornReceipt}) rows.push('{"outcome":');
      fs.writeFileSync(env.BLUE_LIVE_MIXER_EDITS_PATH, rows.join('\\n') + '\\n');
    } else if (env.BLUE_LIVE_MIXER_EDITS_PATH) {
      throw new Error('Direct trial unexpectedly has an edit recorder');
    }
    if (env.BLUE_LIVE_MIXER_CPU_WINDOW !== '24576:73728') throw new Error('Wrong steady window');
    fs.writeFileSync(env.BLUE_LIVE_MIXER_CPU_PATH, JSON.stringify({ complete: true }));
    const capture = Buffer.alloc(16 + 16 * 600000);
    capture.write('BLUEMAST');
    capture.writeUInt32LE(48000, 8);
    capture.writeUInt32LE(2, 12);
    fs.writeFileSync(env.BLUE_LIVE_MIXER_CAPTURE_PATH, capture);
    console.log('Csound fixture output');
    process.exit(0);
  `,
  );
  return {
    dir,
    run: (playback, variant) =>
      spawnSync(process.execPath, [launcher, playback, variant, process.execPath], {
        env: {
          ...process.env,
          BLUE_ENGINE_PATH: 'foreign-binary',
          BLUE_LIVE_MIXER_EDITS_PATH: 'foreign-trace',
          BLUE_SHARED_PLAYBACK_DEVICE_PROFILE: '1',
          BLUE_SHARED_PLAYBACK_TEST_PROFILE: '1',
          ELECTRON_RUN_AS_NODE: '1',
          NODE_OPTIONS: `--require ${JSON.stringify(simulateBlue)}`,
        },
        encoding: 'utf8',
      }),
  };
}

test('collects separate installed-app trials and preserves the extracted originals', (t) => {
  const { dir, run } = fixture(t);
  for (const [playback, variant] of [
    ['shared', 'interactive'],
    ['score', 'direct'],
  ]) {
    const result = run(playback, variant);
    assert.equal(result.status, 0, result.stderr);
    const trials = fs
      .readdirSync(dir)
      .filter((name) => name.startsWith(`trial-${playback}-${variant}-`));
    assert.equal(trials.length, 1);
    const trial = path.join(dir, trials[0]);
    assert.equal(
      fs.readFileSync(path.join(trial, 'project', 'fixture.blue'), 'utf8'),
      'edited copy',
    );
    assert.equal(fs.existsSync(path.join(trial, 'edits.jsonl')), variant === 'interactive');
    assert.match(fs.readFileSync(path.join(trial, 'blue.log'), 'utf8'), /Csound fixture output/);
    const resultJson = JSON.parse(fs.readFileSync(path.join(trial, 'run.json'), 'utf8'));
    assert.equal(resultJson.scope, 'listening-and-application-evidence');
    assert.equal(resultJson.requestedPlayback, playback);
    assert.deepEqual(resultJson.configuredAudio, { audioDriver: 'alsa', audioOutText: 'dac:2' });
    assert.deepEqual(resultJson.master, { frames: 600000, sampleRate: 48000, channels: 2 });
  }
  assert.equal(fs.readFileSync(path.join(dir, 'fixture.blue'), 'utf8'), 'original fixture.blue');
});

test('stops before creating a trial when a required specimen file is missing', (t) => {
  const { dir, run } = fixture(t);
  fs.unlinkSync(path.join(dir, 'stem.wav'));
  const result = run('score', 'interactive');
  assert.equal(result.status, 1);
  assert.match(result.stderr, /stem\.wav/);
  assert.equal(
    fs.readdirSync(dir).some((name) => name.startsWith('trial-')),
    false,
  );
});

test('identifies the trial file and line of an incomplete edit receipt', (t) => {
  const { dir, run } = fixture(t, { tornReceipt: true });
  const result = run('shared', 'interactive');
  assert.equal(result.status, 1);
  assert.ok(result.stderr.includes(path.join(dir, 'trial-shared-interactive-')), result.stderr);
  assert.match(result.stderr, /edits\.jsonl at line 6/);
});
