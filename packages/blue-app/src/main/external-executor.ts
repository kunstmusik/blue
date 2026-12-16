import * as fs from 'fs';
import * as os from 'os';
import * as path from 'path';
import type { ExternalCommandExecutor, ExternalMachineExecutor } from '@blue/data';
import type { ExternalTestRequest, ExternalTestResult } from '../shared/external-executor';
import {
  formatExternalExecutionError,
  runExternalScoreCommand,
  runExternalScoreCommandAsync,
} from '@blue/score-host';

export interface ExternalProcessEnvOptions {
  baseEnv?: NodeJS.ProcessEnv;
  platform?: NodeJS.Platform;
  arch?: string;
  homeDir?: string;
  readSystemPaths?: () => string[];
}

const SYSTEM_PATH_ENTRIES = new Set(['/usr/bin', '/bin', '/usr/sbin', '/sbin']);
const macOsSystemPathsCache = new Map<string, string[]>();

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

export function executeExternalTestSync(request: ExternalTestRequest): ExternalTestResult {
  const { commandLine, text, projectDir } = request;
  try {
    return {
      ok: true,
      output: runExternalScoreCommand(commandLine, text, projectDir, buildExternalProcessEnv()),
    };
  } catch (error) {
    return { ok: false, output: '', error: formatExternalExecutionError(error) };
  }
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

/** Binds external Machine generation to one captured project directory and request. */
export function createExternalMachineExecutor(
  projectDir: string | null,
  signal?: AbortSignal,
  isCurrent: () => boolean = () => true,
  timeoutMs?: number,
): ExternalMachineExecutor {
  function assertCurrent(): void {
    if (signal?.aborted || !isCurrent())
      throw new Error('External score generation was cancelled.');
  }

  return async ({ commandLine, text }) => {
    assertCurrent();
    try {
      const score = await runExternalScoreCommandAsync(commandLine, text, projectDir, {
        env: buildExternalProcessEnv(),
        signal,
        timeoutMs,
      });
      assertCurrent();
      return score;
    } catch (error) {
      assertCurrent();
      throw new Error(formatExternalExecutionError(error), { cause: error });
    }
  };
}
