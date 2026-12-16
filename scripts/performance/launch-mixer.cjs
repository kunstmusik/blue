// SPDX-License-Identifier: GPL-3.0-or-later
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

function readText(file) {
  try {
    return fs.readFileSync(file, 'utf8');
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
    return '';
  }
}

function masterFormat(file) {
  if (!fs.existsSync(file)) return null;
  const fd = fs.openSync(file, 'r');
  try {
    const header = Buffer.alloc(16);
    if (
      fs.readSync(fd, header, 0, header.length, 0) !== 16 ||
      header.toString('ascii', 0, 8) !== 'BLUEMAST'
    )
      return null;
    const sampleRate = header.readUInt32LE(8);
    const channels = header.readUInt32LE(12);
    const frames = (fs.fstatSync(fd).size - 16) / (8 * channels);
    return sampleRate && Number.isSafeInteger(frames) && frames > 0
      ? { frames, sampleRate, channels }
      : null;
  } finally {
    fs.closeSync(fd);
  }
}

function run() {
  const [playback = 'score', variant = 'interactive', executable, extra] = process.argv.slice(2);
  if (
    !['score', 'clips', 'shared'].includes(playback) ||
    !['interactive', 'direct'].includes(variant) ||
    extra ||
    (!executable && !process.versions.electron)
  )
    throw new Error(
      'Usage: launch-mixer.cjs [score|clips|shared] [interactive|direct] [installed Blue executable]',
    );
  const blue = path.resolve(executable ?? process.execPath);
  fs.accessSync(blue, fs.constants.X_OK);
  const inputs = ['fixture.blue', 'stem.wav', 'cold-crossfeed.xml', 'workload.json'];
  for (const name of inputs) fs.accessSync(path.join(__dirname, name), fs.constants.R_OK);

  const trial = fs.mkdtempSync(path.join(__dirname, `trial-${playback}-${variant}-`));
  const project = path.join(trial, 'project');
  const profile = path.join(trial, 'profile');
  fs.mkdirSync(project);
  fs.mkdirSync(profile);
  for (const name of inputs) fs.copyFileSync(path.join(__dirname, name), path.join(project, name));
  fs.writeFileSync(
    path.join(trial, 'listening.txt'),
    [
      'Blue build and Csound version:',
      'Playback mode and project audio lifetime:',
      'Physical output name and actual buffer, if reported:',
      'At each edit, what changed? Did the existing note/reverb continue?',
      'Click, silence, doubled audio, device reopen or warning (time and action):',
      '',
    ].join('\n'),
  );

  const masterPath = path.join(trial, 'master.bluemast');
  const cpuPath = path.join(trial, 'perform-cpu.json');
  const editsPath = path.join(trial, 'edits.jsonl');
  const env = {
    ...process.env,
    BLUE_VERIFY_USER_DATA_PATH: profile,
    BLUE_LIVE_MIXER_DEVICE_VARIANT: variant,
    BLUE_LIVE_MIXER_CAPTURE_PATH: masterPath,
    BLUE_LIVE_MIXER_CPU_PATH: cpuPath,
    BLUE_LIVE_MIXER_CPU_WINDOW: '24576:73728',
  };
  for (const key of [
    'ELECTRON_RUN_AS_NODE',
    'BLUE_VERIFY_MODE',
    'BLUE_ENGINE_PATH',
    'BLUE_SHARED_PLAYBACK_DEVICE_PROFILE',
    'BLUE_SHARED_PLAYBACK_TEST_PROFILE',
    'BLUE_RUNTIME_SCORE_TEST_PROFILE',
    'BLUE_LIVE_MIXER_EDITS_PATH',
  ])
    delete env[key];
  if (variant === 'interactive') env.BLUE_LIVE_MIXER_EDITS_PATH = editsPath;
  if (playback === 'shared') env.BLUE_SHARED_PLAYBACK_DEVICE_PROFILE = '1';

  console.log(`In Blue use File → Open to open ${path.join(project, 'fixture.blue')}`);
  console.log(`After closing Blue, find the trial files at ${trial}`);
  const log = fs.openSync(path.join(trial, 'blue.log'), 'w');
  let app;
  try {
    app = spawnSync(blue, [], { cwd: project, env, stdio: ['ignore', log, log] });
  } finally {
    fs.closeSync(log);
  }

  const settings = JSON.parse(readText(path.join(profile, 'program-settings.json')) || '{}');
  const configuredAudio = {};
  for (const key of [
    'audioDriver',
    'audioOutText',
    'audioOutEnabled',
    'softwareBufferEnabled',
    'softwareBufferSize',
    'hardwareBufferEnabled',
    'hardwareBufferSize',
  ]) {
    if (settings.realtimeRender?.[key] !== undefined)
      configuredAudio[key] = settings.realtimeRender[key];
  }
  const edits = [];
  for (const [index, line] of readText(editsPath).split(/\r?\n/).entries()) {
    if (!line.trim()) continue;
    try {
      edits.push(JSON.parse(line));
    } catch (error) {
      throw new Error(
        `Invalid edit receipt in ${editsPath} at line ${index + 1}. ${error.message}`,
      );
    }
  }
  const report = {
    scope: 'listening-and-application-evidence',
    requestedPlayback: playback,
    variant,
    blueExecutable: blue,
    platform: `${os.platform()} ${os.release()} ${os.arch()}`,
    cpu: os.cpus()[0]?.model,
    configuredAudio,
    master: masterFormat(masterPath),
    performingThreadCpuComplete: JSON.parse(readText(cpuPath) || '{}').complete === true,
    appExit: app.status,
    appSignal: app.signal,
    editReceipts: edits.map(({ outcome, engineGeneration, sampleFrame }) => ({
      outcome,
      engineGeneration,
      sampleFrame,
    })),
  };
  fs.writeFileSync(path.join(trial, 'run.json'), `${JSON.stringify(report, null, 2)}\n`);
  if (app.error) throw app.error;
  if (
    app.status !== 0 ||
    !report.master ||
    !report.performingThreadCpuComplete ||
    (variant === 'interactive' && edits.length === 0)
  )
    throw new Error(`Trial evidence is incomplete. See ${trial}`);
  console.log(
    `Captured ${report.master.frames} Master frames and ${edits.length} edit receipts. Fill in listening.txt.`,
  );
}

try {
  run();
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
