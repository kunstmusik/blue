// SPDX-License-Identifier: MIT
const { execFileSync } = require('node:child_process');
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

function runExternalScoreCommand(commandLine, text, directory, env = process.env) {
  if (!commandLine.trim() && !text.trim()) throw new Error('No command line or text to execute.');
  const cwd = directory || os.tmpdir();
  let input;
  let output;
  let initialOutput;
  try {
    try {
      input = createTempFile(cwd, 'blue-ext-in-', '.txt', text);
      if (shouldUseOutFile(commandLine)) {
        output = createTempFile(cwd, 'blue-ext-out-', '.sco', '');
        // Keep the private basename reserved. Backdate it so an empty truncation is observable
        // even on filesystems with coarse timestamps, then read back the stored value.
        const markerTime = new Date('2000-01-01T00:00:00Z');
        fs.utimesSync(output.fullPath, markerTime, markerTime);
        initialOutput = fs.statSync(output.fullPath, { bigint: true });
      }
    } catch (cause) {
      throw new Error('Failed to create temp file: ' + formatExternalExecutionError(cause), {
        cause,
      });
    }
    const command = prepareCommandLine(commandLine, input.name, output?.name);
    const windows = process.platform === 'win32';
    const stdout = execFileSync(
      windows ? 'powershell.exe' : '/bin/sh',
      windows ? ['-NoProfile', '-Command', command] : ['-c', command],
      { cwd, env, encoding: 'utf8', timeout: 30_000, maxBuffer: 1024 * 1024, windowsHide: true },
    );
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
  } finally {
    for (const file of [input, output]) {
      if (file) {
        try {
          fs.rmSync(file.fullPath, { force: true });
        } catch {
          /* best-effort cleanup */
        }
      }
    }
  }
}

module.exports = {
  STOCK_CSOUND_FILENAME_LIMIT,
  WINDOWS_AUDIO_PATH_CHARACTER_LIMIT,
  resolveStockWindowsAudioPaths,
  resolveWindowsUtf8AudioPaths,
  runExternalScoreCommand,
  formatExternalExecutionError,
  prepareCommandLine,
  shouldUseOutFile,
};
