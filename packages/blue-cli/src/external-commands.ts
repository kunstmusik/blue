import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execSync } from 'node:child_process';
import type { ExternalCommandExecutor } from '@blue/data';

interface TempFileHandle {
  fileName: string;
  filePath: string;
}

const MAX_TEMP_FILE_ATTEMPTS = 16;

function createTempFileSync(
  directory: string,
  prefix: string,
  suffix: string,
  content: string,
): TempFileHandle {
  for (let attempt = 0; attempt < MAX_TEMP_FILE_ATTEMPTS; attempt++) {
    const fileName = `${prefix}${crypto.randomBytes(6).toString('hex')}${suffix}`;
    const filePath = path.join(directory, fileName);
    try {
      fs.writeFileSync(filePath, content, { flag: 'wx', encoding: 'utf8' });
      return { fileName, filePath };
    } catch (error) {
      if ((error as NodeJS.ErrnoException | null)?.code === 'EEXIST') {
        continue;
      }
      throw error;
    }
  }
  throw new Error('Failed to allocate unique temporary file');
}

function toTrimmedOutput(value: string | Buffer | undefined): string {
  if (typeof value === 'string') {
    return value.trim();
  }
  if (Buffer.isBuffer(value)) {
    return value.toString('utf8').trim();
  }
  return '';
}

function formatExecutionError(error: unknown): string {
  const baseMessage = (error instanceof Error ? error.message : String(error)).trim();
  const outputFields = error as { stdout?: string | Buffer; stderr?: string | Buffer } | null;
  const stderr = toTrimmedOutput(outputFields?.stderr);
  const stdout = toTrimmedOutput(outputFields?.stdout);

  const parts = [baseMessage];
  if (stderr && !baseMessage.includes(stderr)) {
    parts.push(`stderr:\n${stderr}`);
  }
  if (stdout && !baseMessage.includes(stdout)) {
    parts.push(`stdout:\n${stdout}`);
  }
  return parts.join('\n');
}

/** Each compilation owns its command failures, including errors caught by External. */
export class CliExternalCommands implements ExternalCommandExecutor {
  failure: Error | undefined;

  constructor(private readonly projectDirectory: string) {}

  execute(commandLine: string, text: string): string {
    try {
      return this.run(commandLine, text);
    } catch (error) {
      this.failure = new Error('External score generation failed: ' + formatExecutionError(error));
      throw this.failure;
    }
  }

  private run(commandLine: string, text: string): string {
    const workDir = this.projectDirectory || os.tmpdir();
    const useOutput = commandLine.includes('$outfile');
    let input: TempFileHandle | undefined;
    let output: TempFileHandle | undefined;

    try {
      input = createTempFileSync(workDir, 'blue-ext-in-', '.txt', text);
      if (useOutput) {
        output = createTempFileSync(workDir, 'blue-ext-out-', '.sco', '');
      }

      let command = commandLine.includes('$infile') ? commandLine : commandLine + ' $infile';
      command = command.replace(/\$infile/g, () => input!.fileName);
      if (output) {
        command = command.replace(/\$outfile/g, () => output!.fileName);
      }

      const stdout = execSync(command.trim(), {
        cwd: workDir,
        encoding: 'utf8',
        timeout: 30_000,
        maxBuffer: 1024 * 1024,
        ...(process.platform === 'win32' ? { shell: 'powershell.exe', windowsHide: true } : {}),
      });
      return useOutput && output ? fs.readFileSync(output.filePath, 'utf8') : stdout;
    } finally {
      if (input) {
        try {
          fs.rmSync(input.filePath, { force: true });
        } catch {
          /* ignore */
        }
      }
      if (output) {
        try {
          fs.rmSync(output.filePath, { force: true });
        } catch {
          /* ignore */
        }
      }
    }
  }
}
