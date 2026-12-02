import { execFileSync } from 'child_process';
import * as crypto from 'crypto';
import * as fs from 'fs';
import * as os from 'os';
import * as path from 'path';
import type { ExternalCommandExecutor } from '@blue/data';
import {
  prepareCommandLine,
  shouldUseOutFile,
  type ExternalTestRequest,
  type ExternalTestResult,
} from '../shared/external-executor';

interface TempFileHandle {
  fileName: string;
  filePath: string;
}

export interface ExternalProcessEnvOptions {
  baseEnv?: NodeJS.ProcessEnv;
  platform?: NodeJS.Platform;
  arch?: string;
  homeDir?: string;
  readSystemPaths?: () => string[];
}

const SYSTEM_PATH_ENTRIES = new Set(['/usr/bin', '/bin', '/usr/sbin', '/sbin']);
const MAX_TEMP_FILE_ATTEMPTS = 16;
const macOsSystemPathsCache = new Map<string, string[]>();

function createTempFileSync(
  dir: string,
  prefix: string,
  suffix: string,
  content: string,
): TempFileHandle {
  for (let attempt = 0; attempt < MAX_TEMP_FILE_ATTEMPTS; attempt++) {
    const fileName = `${prefix}${crypto.randomBytes(6).toString('hex')}${suffix}`;
    const filePath = path.join(dir, fileName);
    try {
      fs.writeFileSync(filePath, content, { flag: 'wx', encoding: 'utf-8' });
      return { fileName, filePath };
    } catch (err) {
      if ((err as NodeJS.ErrnoException | null)?.code === 'EEXIST') {
        continue;
      }
      throw err;
    }
  }
  throw new Error('Failed to allocate unique temporary file');
}

function parsePathEntriesFile(filePath: string, homeDir: string): string[] {
  let content: string;
  try {
    content = fs.readFileSync(filePath, 'utf-8');
  } catch {
    return [];
  }

  const entries: string[] = [];
  for (const rawLine of content.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith('#')) {
      continue;
    }
    if (line === '~') {
      if (homeDir) entries.push(homeDir);
    } else if (line.startsWith('~/')) {
      if (homeDir) entries.push(path.posix.join(homeDir, line.slice(2)));
    } else {
      entries.push(line);
    }
  }
  return entries;
}

function readMacOsSystemPaths(homeDir: string): string[] {
  const cached = macOsSystemPathsCache.get(homeDir);
  if (cached) {
    return cached;
  }

  const entries = [...parsePathEntriesFile('/etc/paths', homeDir)];
  try {
    const dirEntries = fs.readdirSync('/etc/paths.d', { withFileTypes: true });
    dirEntries
      .filter((entry) => entry.isFile() || entry.isSymbolicLink())
      .map((entry) => entry.name)
      .sort()
      .forEach((name) => {
        entries.push(...parsePathEntriesFile(path.join('/etc/paths.d', name), homeDir));
      });
  } catch {
    /* ignore missing or unreadable /etc/paths.d */
  }

  macOsSystemPathsCache.set(homeDir, entries);
  return entries;
}

function deduplicateNonEmpty(entries: Iterable<string>): string[] {
  const seen = new Set<string>();
  const result: string[] = [];
  for (const entry of entries) {
    if (!entry || seen.has(entry)) {
      continue;
    }
    seen.add(entry);
    result.push(entry);
  }
  return result;
}

/** Builds child-process environment variables, augmenting macOS GUI launch PATH without mutating process.env. */
export function buildExternalProcessEnv(options?: ExternalProcessEnvOptions): NodeJS.ProcessEnv {
  const baseEnv = options?.baseEnv ?? process.env;
  const platform = options?.platform ?? process.platform;

  if (platform !== 'darwin') {
    return { ...baseEnv };
  }

  const arch = options?.arch ?? process.arch;
  const homeDir = options?.homeDir ?? baseEnv.HOME ?? os.homedir();
  const systemPaths = options?.readSystemPaths
    ? options.readSystemPaths()
    : readMacOsSystemPaths(homeDir);

  const archPreferred =
    arch === 'arm64'
      ? [
          '/opt/homebrew/bin',
          '/opt/homebrew/sbin',
          '/usr/local/bin',
          '/usr/local/sbin',
          '/opt/local/bin',
          '/opt/local/sbin',
        ]
      : [
          '/usr/local/bin',
          '/usr/local/sbin',
          '/opt/homebrew/bin',
          '/opt/homebrew/sbin',
          '/opt/local/bin',
          '/opt/local/sbin',
        ];

  const userDirs = homeDir
    ? [path.posix.join(homeDir, '.local', 'bin'), path.posix.join(homeDir, 'bin')]
    : [];

  const candidates = [
    ...archPreferred,
    ...userDirs,
    ...systemPaths,
    '/usr/bin',
    '/bin',
    '/usr/sbin',
    '/sbin',
  ];

  const existing = deduplicateNonEmpty((baseEnv.PATH ?? '').split(':'));
  const existingSet = new Set(existing);

  const missingNonSystem: string[] = [];
  const missingSystem: string[] = [];
  for (const candidate of deduplicateNonEmpty(candidates)) {
    if (existingSet.has(candidate)) {
      continue;
    }
    if (SYSTEM_PATH_ENTRIES.has(candidate)) {
      missingSystem.push(candidate);
    } else {
      missingNonSystem.push(candidate);
    }
  }

  const firstSystemIndex = existing.findIndex((entry) => SYSTEM_PATH_ENTRIES.has(entry));
  const merged =
    firstSystemIndex === -1
      ? [...existing, ...missingNonSystem, ...missingSystem]
      : [
          ...existing.slice(0, firstSystemIndex),
          ...missingNonSystem,
          ...existing.slice(firstSystemIndex),
          ...missingSystem,
        ];

  return {
    ...baseEnv,
    PATH: merged.join(':'),
  };
}

function toTrimmedOutput(value: string | Buffer | undefined): string {
  if (typeof value === 'string') {
    return value.trim();
  }
  if (Buffer.isBuffer(value)) {
    return value.toString('utf-8').trim();
  }
  return '';
}

/** Formats child-process failures, surfacing stdout/stderr when not already in the error message. */
export function formatExternalExecutionError(err: unknown): string {
  const baseMessage = (err instanceof Error ? err.message : String(err)).trim();
  const outputFields = err as { stdout?: string | Buffer; stderr?: string | Buffer } | null;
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

export function executeExternalTestSync(request: ExternalTestRequest): ExternalTestResult {
  const { commandLine, text, projectDir } = request;

  if (commandLine.trim().length === 0 && text.trim().length === 0) {
    return { ok: false, output: '', error: 'No command line or text to execute.' };
  }

  const workDir = projectDir || os.tmpdir();
  let inFile: TempFileHandle | undefined;
  let outFile: TempFileHandle | undefined;

  try {
    const useOutFile = shouldUseOutFile(commandLine);
    try {
      inFile = createTempFileSync(workDir, 'blue-ext-in-', '.txt', text);
      if (useOutFile) {
        outFile = createTempFileSync(workDir, 'blue-ext-out-', '.sco', '');
      }
    } catch (err) {
      return {
        ok: false,
        output: '',
        error: `Failed to create temp file: ${err instanceof Error ? err.message : String(err)}`,
      };
    }

    const preparedCmd = prepareCommandLine(commandLine, inFile.fileName, outFile?.fileName);

    try {
      const output = runCommandSync(preparedCmd, workDir, buildExternalProcessEnv());
      let result: string;
      if (useOutFile && outFile) {
        try {
          result = fs.readFileSync(outFile.filePath, 'utf-8');
        } catch {
          result = output;
        }
      } else {
        result = output;
      }
      return { ok: true, output: result };
    } catch (err) {
      return {
        ok: false,
        output: '',
        error: formatExternalExecutionError(err),
      };
    }
  } finally {
    if (inFile) {
      try {
        fs.rmSync(inFile.filePath, { force: true });
      } catch {
        /* ignore */
      }
    }
    if (outFile) {
      try {
        fs.rmSync(outFile.filePath, { force: true });
      } catch {
        /* ignore */
      }
    }
  }
}

function runCommandSync(commandLine: string, cwd: string, env: NodeJS.ProcessEnv): string {
  const isWindows = process.platform === 'win32';
  const cmd = isWindows ? 'powershell.exe' : '/bin/sh';
  const cmdArgs = isWindows ? ['-NoProfile', '-Command', commandLine] : ['-c', commandLine];

  return execFileSync(cmd, cmdArgs, {
    cwd,
    env,
    timeout: 30000,
    maxBuffer: 1024 * 1024,
    encoding: 'utf-8',
    ...(isWindows ? { windowsHide: true } : {}),
  });
}

export async function executeExternalTest(
  request: ExternalTestRequest,
): Promise<ExternalTestResult> {
  return executeExternalTestSync(request);
}

export function createMainExternalExecutor(
  getProjectDir: () => string | null,
): ExternalCommandExecutor {
  return {
    execute(commandLine: string, textBody: string, requestedProjectDir: string | null): string {
      const projectDir = requestedProjectDir ?? getProjectDir();
      const result = executeExternalTestSync({ commandLine, text: textBody, projectDir });
      if (!result.ok) {
        throw new Error(result.error ?? 'External command failed');
      }
      return result.output;
    },
  };
}
