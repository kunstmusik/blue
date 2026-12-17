// SPDX-License-Identifier: MIT
const { execFileSync, spawn } = require('node:child_process');
const { randomBytes } = require('node:crypto');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const {
  STOCK_CSOUND_FILENAME_LIMIT,
  WINDOWS_AUDIO_PATH_CHARACTER_LIMIT,
  resolveStockWindowsAudioPaths,
  resolveWindowsUtf8AudioPaths,
} = require('./windows-audio-path.cjs');

function createTempFile(directory, prefix, suffix, text) {
  for (let attempt = 0; attempt < 16; attempt++) {
    const name = prefix + randomBytes(6).toString('hex') + suffix;
    const fullPath = path.join(directory, name);
    try {
      fs.writeFileSync(fullPath, text, { flag: 'wx', encoding: 'utf8', mode: 0o600 });
      return { name, fullPath };
    } catch (error) {
      if (error.code !== 'EEXIST') throw error;
    }
  }
  throw new Error('Failed to allocate unique temporary file');
}

function prepareCommandLine(commandLine, inputName, outputName) {
  const template = commandLine.includes('$infile') ? commandLine : commandLine + ' $infile';
  const command = template.replaceAll('$infile', () => inputName);
  return (
    outputName === undefined ? command : command.replaceAll('$outfile', () => outputName)
  ).trim();
}

function shouldUseOutFile(commandLine) {
  return commandLine.includes('$outfile');
}

function formatExternalExecutionError(error) {
  const message = (error instanceof Error ? error.message : String(error)).trim();
  const parts = [message];
  for (const stream of ['stderr', 'stdout']) {
    const value = error?.[stream];
    if (typeof value !== 'string' && !Buffer.isBuffer(value)) continue;
    const output = value.toString().trim();
    if (output && !message.includes(output)) parts.push(`${stream}:\n${output}`);
  }
  return parts.join('\n');
}

const SCORE_COMMAND_TIMEOUT = 30_000;
const SCORE_COMMAND_MAX_BUFFER = 1024 * 1024;

function prepareExternalScoreCommand(commandLine, text, directory) {
  if (!commandLine.trim() && !text.trim()) throw new Error('No command line or text to execute.');
  const cwd = directory || os.tmpdir();
  const files = [];
  const cleanup = () => {
    for (const file of files) {
      try {
        fs.rmSync(file.fullPath, { force: true });
      } catch {
        /* best-effort cleanup */
      }
    }
  };

  let input;
  let output;
  let initialOutput;
  try {
    input = createTempFile(cwd, 'blue-ext-in-', '.txt', text);
    files.push(input);
    if (shouldUseOutFile(commandLine)) {
      output = createTempFile(cwd, 'blue-ext-out-', '.sco', '');
      files.push(output);
      // Backdate the reserved file so an empty truncation is visible even with coarse timestamps.
      const markerTime = new Date('2000-01-01T00:00:00Z');
      fs.utimesSync(output.fullPath, markerTime, markerTime);
      initialOutput = fs.statSync(output.fullPath, { bigint: true });
    }
  } catch (cause) {
    cleanup();
    throw new Error('Failed to create temp file: ' + formatExternalExecutionError(cause), {
      cause,
    });
  }

  const command = prepareCommandLine(commandLine, input.name, output?.name);
  const windows = process.platform === 'win32';
  return {
    cwd,
    shell: windows ? 'powershell.exe' : '/bin/sh',
    args: windows ? ['-NoProfile', '-Command', command] : ['-c', command],
    cleanup,
    read(stdout) {
      if (!output) return stdout;
      const score = fs.readFileSync(output.fullPath, 'utf8');
      if (score === '') {
        const current = fs.statSync(output.fullPath, { bigint: true });
        if (
          current.dev === initialOutput.dev &&
          current.ino === initialOutput.ino &&
          current.mtimeNs === initialOutput.mtimeNs
        ) {
          throw new Error('External score generator did not write $outfile.');
        }
      }
      return score;
    },
  };
}

function runExternalScoreCommand(commandLine, text, directory, env = process.env) {
  const command = prepareExternalScoreCommand(commandLine, text, directory);
  try {
    const stdout = execFileSync(command.shell, command.args, {
      cwd: command.cwd,
      env,
      encoding: 'utf8',
      timeout: SCORE_COMMAND_TIMEOUT,
      maxBuffer: SCORE_COMMAND_MAX_BUFFER,
      windowsHide: true,
    });
    return command.read(stdout);
  } finally {
    command.cleanup();
  }
}

function terminateCommandTree(child, windows) {
  if (!child.pid) return;
  if (windows) {
    const systemRoot = process.env.SystemRoot || 'C:\\Windows';
    const taskkill = spawn(
      path.join(systemRoot, 'System32', 'taskkill.exe'),
      ['/pid', String(child.pid), '/T', '/F'],
      { stdio: 'ignore', windowsHide: true },
    );
    return new Promise((resolve) => {
      // A failed spawn can emit both error and close. Fall back only once.
      let settled = false;
      const finish = (status) => {
        if (settled) return;
        settled = true;
        if (status !== 0) child.kill('SIGKILL');
        resolve();
      };
      taskkill.once('error', () => finish(null));
      taskkill.once('close', finish);
    });
  }
  try {
    process.kill(-child.pid, 'SIGKILL');
  } catch (error) {
    if (error.code !== 'ESRCH') child.kill('SIGKILL');
  }
}

function collectExternalOutput(command, env, signal, timeoutMs) {
  return new Promise((resolve, reject) => {
    const windows = process.platform === 'win32';
    const child = spawn(command.shell, command.args, {
      cwd: command.cwd,
      env,
      detached: !windows,
      stdio: ['ignore', 'pipe', 'pipe'],
      windowsHide: true,
    });
    const stdout = [];
    const stderr = [];
    let failure;
    let retirement;

    const terminate = (error) => {
      if (failure) return;
      failure = error;
      retirement = terminateCommandTree(child, windows);
      child.stdout.destroy();
      child.stderr.destroy();
    };
    const cancelled = () => terminate(new Error('External score generation was cancelled.'));
    const timer = setTimeout(
      () => terminate(new Error(`External score generation timed out after ${timeoutMs} ms.`)),
      timeoutMs,
    );
    const collect = (stream, buffers) => {
      let length = 0;
      stream.on('data', (data) => {
        length += data.length;
        if (length > SCORE_COMMAND_MAX_BUFFER)
          terminate(new Error('External score generator exceeded the process output limit.'));
        else buffers.push(data);
      });
    };
    collect(child.stdout, stdout);
    collect(child.stderr, stderr);
    let settled = false;
    const finish = async (status, terminatedBy) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      signal?.removeEventListener('abort', cancelled);
      await retirement;
      if (failure) {
        reject(failure);
      } else if (status !== 0) {
        const error = new Error(
          `External score generator exited with ${terminatedBy || 'status ' + status}.`,
        );
        error.stderr = Buffer.concat(stderr).toString('utf8');
        error.stdout = Buffer.concat(stdout).toString('utf8');
        reject(error);
      } else {
        resolve(Buffer.concat(stdout).toString('utf8'));
      }
    };
    child.once('error', (error) => {
      failure ??= error;
      // No process exists on spawn failure. Running processes still own
      // their streams and temporary files until the close notification.
      if (!child.pid) void finish();
    });
    child.once('close', finish);
    signal?.addEventListener('abort', cancelled, { once: true });
    if (signal?.aborted) cancelled();
  });
}

async function runExternalScoreCommandAsync(commandLine, text, directory, options = {}) {
  const { env = process.env, signal, timeoutMs = SCORE_COMMAND_TIMEOUT } = options;
  if (!Number.isSafeInteger(timeoutMs) || timeoutMs < 1 || timeoutMs > 2_147_483_647)
    throw new RangeError('Invalid external score command timeout.');
  if (signal?.aborted) throw new Error('External score generation was cancelled.');
  const command = prepareExternalScoreCommand(commandLine, text, directory);
  try {
    const stdout = await collectExternalOutput(command, env, signal, timeoutMs);
    if (signal?.aborted) throw new Error('External score generation was cancelled.');
    return command.read(stdout);
  } finally {
    command.cleanup();
  }
}

module.exports = {
  STOCK_CSOUND_FILENAME_LIMIT,
  WINDOWS_AUDIO_PATH_CHARACTER_LIMIT,
  resolveStockWindowsAudioPaths,
  resolveWindowsUtf8AudioPaths,
  runExternalScoreCommand,
  runExternalScoreCommandAsync,
  formatExternalExecutionError,
  prepareCommandLine,
  shouldUseOutFile,
};
