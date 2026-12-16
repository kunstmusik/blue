import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import { afterEach, describe, expect, it } from 'vite-plus/test';
import {
  prepareCommandLine,
  shouldUseOutFile,
  formatExternalExecutionError,
} from '@blue/score-host';
import {
  buildExternalProcessEnv,
  createMainExternalExecutor,
  createExternalMachineExecutor,
  executeExternalTest,
} from './external-executor';

const EXTERNAL_PROCESS_TEST_TIMEOUT = 35_000;

const createdDirs: string[] = [];

function makeTempDir(prefix = 'blue-ext-test-'): string {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), prefix));
  createdDirs.push(dir);
  return dir;
}

afterEach(() => {
  while (createdDirs.length > 0) {
    const dir = createdDirs.pop()!;
    try {
      fs.rmSync(dir, { recursive: true, force: true });
    } catch {
      /* ignore */
    }
  }
});

describe('prepareCommandLine', () => {
  it('appends infile when $infile is absent', () => {
    expect(prepareCommandLine('python', 'input.txt')).toBe('python input.txt');
  });

  it('replaces $infile placeholder', () => {
    expect(prepareCommandLine('python $infile', 'input.txt')).toBe('python input.txt');
  });

  it('replaces multiple $infile placeholders', () => {
    expect(prepareCommandLine('cat $infile $infile', 'input.txt')).toBe('cat input.txt input.txt');
  });

  it('replaces $outfile when provided', () => {
    expect(prepareCommandLine('python $infile -o $outfile', 'in.txt', 'out.txt')).toBe(
      'python in.txt -o out.txt',
    );
  });

  it('appends infile and replaces $outfile', () => {
    expect(prepareCommandLine('tool -o $outfile', 'in.txt', 'out.sco')).toBe(
      'tool -o out.sco in.txt',
    );
  });

  it('trims trailing whitespace', () => {
    expect(prepareCommandLine('python ', 'input.txt')).toBe('python  input.txt');
  });

  it('preserves literal $ sequences in replacement filenames', () => {
    expect(prepareCommandLine('tool $infile $outfile', 'in$$&$1.txt', 'out$$&$2.sco')).toBe(
      'tool in$$&$1.txt out$$&$2.sco',
    );
  });
});

describe('shouldUseOutFile', () => {
  it('returns true when $outfile is present', () => {
    expect(shouldUseOutFile('python $infile -o $outfile')).toBe(true);
  });

  it('returns false when $outfile is absent', () => {
    expect(shouldUseOutFile('python $infile')).toBe(false);
  });

  it('returns false for empty command line', () => {
    expect(shouldUseOutFile('')).toBe(false);
  });
});

describe('buildExternalProcessEnv', () => {
  it('augments minimal macOS Finder PATH with Homebrew, /usr/local, user, and system paths before /usr/bin', () => {
    const baseEnv = {
      HOME: '/Users/tester',
      PATH: '/usr/bin:/bin:/usr/sbin:/sbin',
    };
    const env = buildExternalProcessEnv({
      baseEnv,
      platform: 'darwin',
      arch: 'arm64',
      homeDir: '/Users/tester',
      readSystemPaths: () => ['/Library/TeX/texbin', '/usr/local/bin'],
    });

    const entries = (env.PATH ?? '').split(':');
    expect(entries).toEqual([
      '/opt/homebrew/bin',
      '/opt/homebrew/sbin',
      '/usr/local/bin',
      '/usr/local/sbin',
      '/opt/local/bin',
      '/opt/local/sbin',
      '/Users/tester/.local/bin',
      '/Users/tester/bin',
      '/Library/TeX/texbin',
      '/usr/bin',
      '/bin',
      '/usr/sbin',
      '/sbin',
    ]);
    // Must not mutate the input env object.
    expect(baseEnv.PATH).toBe('/usr/bin:/bin:/usr/sbin:/sbin');
  });

  it('prefers /usr/local/bin ahead of /opt/homebrew/bin on macOS x64', () => {
    const env = buildExternalProcessEnv({
      baseEnv: { PATH: '/usr/bin:/bin' },
      platform: 'darwin',
      arch: 'x64',
      homeDir: '/Users/tester',
      readSystemPaths: () => [],
    });

    const entries = (env.PATH ?? '').split(':');
    expect(entries.indexOf('/usr/local/bin')).toBeLessThan(entries.indexOf('/opt/homebrew/bin'));
  });

  it('preserves existing terminal PATH ordering ahead of appended fallback entries', () => {
    const env = buildExternalProcessEnv({
      baseEnv: { PATH: '/custom/bin:/usr/local/bin:/usr/bin:/bin' },
      platform: 'darwin',
      arch: 'arm64',
      homeDir: '/Users/tester',
      readSystemPaths: () => ['/Library/TeX/texbin'],
    });

    const entries = (env.PATH ?? '').split(':');
    expect(entries.slice(0, 2)).toEqual(['/custom/bin', '/usr/local/bin']);
    expect(entries.indexOf('/opt/homebrew/bin')).toBeLessThan(entries.indexOf('/usr/bin'));
    expect(entries.filter((p) => p === '/usr/local/bin')).toHaveLength(1);
  });

  it('appends fallback entries after custom PATH when no standard system directory is present', () => {
    const env = buildExternalProcessEnv({
      baseEnv: { PATH: '/tmp/fake-bin' },
      platform: 'darwin',
      arch: 'arm64',
      homeDir: '/Users/tester',
      readSystemPaths: () => [],
    });

    const entries = (env.PATH ?? '').split(':');
    expect(entries[0]).toBe('/tmp/fake-bin');
    expect(entries).toContain('/usr/local/bin');
    expect(entries).toContain('/usr/bin');
  });

  it('leaves PATH unchanged on non-macOS platforms', () => {
    for (const platform of ['linux', 'win32'] as const) {
      const env = buildExternalProcessEnv({
        baseEnv: { PATH: '/only/this' },
        platform,
        readSystemPaths: () => ['/should/not/appear'],
      });
      expect(env.PATH).toBe('/only/this');
    }
  });
});

describe('formatExternalExecutionError', () => {
  it('appends stdout and stderr without duplicating text already in message', () => {
    const err = Object.assign(new Error('Command failed: cmask\nstderr line'), {
      stderr: 'stderr line\n',
      stdout: 'Usage: cmask parameterfilename [scorefilename]\n',
    });

    const formatted = formatExternalExecutionError(err);
    expect(formatted).toContain('Usage: cmask parameterfilename [scorefilename]');
    expect(formatted.match(/stderr line/g)).toHaveLength(1);
  });
});

describe('executeExternalTest', () => {
  it('returns error when both commandLine and text are empty', async () => {
    const result = await executeExternalTest({ commandLine: '', text: '', projectDir: null });
    expect(result.ok).toBe(false);
    expect(result.error).toContain('No command line or text');
  });

  it('returns error when both commandLine and text are whitespace', async () => {
    const result = await executeExternalTest({ commandLine: '  ', text: '  ', projectDir: null });
    expect(result.ok).toBe(false);
    expect(result.error).toContain('No command line or text');
  });

  it(
    'executes a command and returns stdout',
    async () => {
      const result = await executeExternalTest({
        commandLine: 'node -e "process.stdout.write(\'i1 0 1\')"',
        text: '',
        projectDir: null,
      });
      expect(result.ok).toBe(true);
      expect(result.output).toContain('i1 0 1');
    },
    EXTERNAL_PROCESS_TEST_TIMEOUT,
  );

  it(
    'writes text to temp file and passes it to command',
    async () => {
      const result = await executeExternalTest({
        commandLine:
          "node -e \"process.stdout.write(require('fs').readFileSync(process.argv[1],'utf8'))\"",
        text: 'i1 0 2\ni2 1 1\n',
        projectDir: null,
      });
      expect(result.ok).toBe(true);
      expect(result.output).toContain('i1 0 2');
      expect(result.output).toContain('i2 1 1');
    },
    EXTERNAL_PROCESS_TEST_TIMEOUT,
  );

  it(
    'returns error for failing command',
    async () => {
      const result = await executeExternalTest({
        commandLine: 'false',
        text: '',
        projectDir: null,
      });
      expect(result.ok).toBe(false);
      expect(result.error).toBeTruthy();
    },
    EXTERNAL_PROCESS_TEST_TIMEOUT,
  );

  it(
    'surfaces stdout in error when failing command writes errors to stdout',
    async () => {
      const projectDir = makeTempDir();
      fs.writeFileSync(
        path.join(projectDir, 'fail-stdout.cjs'),
        "process.stdout.write('Usage: cmask parameterfilename [scorefilename]\\n'); process.exit(255);\n",
      );

      const result = await executeExternalTest({
        commandLine: `node fail-stdout.cjs $infile`,
        text: 'input data',
        projectDir,
      });

      expect(result.ok).toBe(false);
      expect(result.error).toContain('Usage: cmask parameterfilename [scorefilename]');
      // Temp file must still be cleaned up on failure.
      expect(fs.readdirSync(projectDir)).toEqual(['fail-stdout.cjs']);
    },
    EXTERNAL_PROCESS_TEST_TIMEOUT,
  );

  it(
    'returns error for nonexistent command',
    async () => {
      const result = await executeExternalTest({
        commandLine: 'nonexistent_command_xyz_12345',
        text: '',
        projectDir: null,
      });
      expect(result.ok).toBe(false);
      expect(result.error).toBeTruthy();
    },
    EXTERNAL_PROCESS_TEST_TIMEOUT,
  );

  it('reports a missing requested output file even when the generator writes to stdout', async () => {
    const projectDir = makeTempDir();
    fs.writeFileSync(
      path.join(projectDir, 'remove.cjs'),
      "require('node:fs').unlinkSync(process.argv[2]); process.stdout.write('diagnostic');",
    );
    const result = await executeExternalTest({
      commandLine: 'node remove.cjs $outfile $infile',
      text: 'score',
      projectDir,
    });
    expect(result).toMatchObject({ ok: false, error: expect.stringContaining('ENOENT') });
    expect(fs.readdirSync(projectDir)).toEqual(['remove.cjs']);
  });

  it.each([
    ['truncates the file to an empty score', "fs.writeFileSync(out, '');", ''],
    ['appends score text', "fs.appendFileSync(out, 'i1 0 1');", 'i1 0 1'],
    [
      'replaces it with an empty file carrying the original timestamp',
      [
        "fs.writeFileSync('replacement.sco', '');",
        'const { mtime } = fs.statSync(out);',
        "fs.utimesSync('replacement.sco', mtime, mtime);",
        "fs.renameSync('replacement.sco', out);",
      ].join('\n'),
      '',
    ],
  ])('reads $outfile when a generator %s', async (_name, writeOutput, expected) => {
    const projectDir = makeTempDir();
    fs.writeFileSync(
      path.join(projectDir, 'generate.cjs'),
      [
        "const fs = require('node:fs');",
        'const out = process.argv[2];',
        writeOutput,
        "process.stdout.write('diagnostic');",
      ].join('\n'),
    );
    const result = await executeExternalTest({
      commandLine: 'node generate.cjs $outfile $infile',
      text: 'score',
      projectDir,
    });
    expect(result).toMatchObject({ ok: true, output: expected });
    expect(fs.readdirSync(projectDir)).toEqual(['generate.cjs']);
  });

  it(
    'handles $outfile mode',
    async () => {
      const result = await executeExternalTest({
        commandLine:
          'node -e "require(\'fs\').copyFileSync(process.argv[1],process.argv[2])" $infile $outfile',
        text: 'i1 0 1\n',
        projectDir: null,
      });
      expect(result.ok).toBe(true);
      expect(result.output).toContain('i1 0 1');
    },
    EXTERNAL_PROCESS_TEST_TIMEOUT,
  );

  it(
    'uses basename-only $infile/$outfile with cwd=projectDir when projectDir contains spaces and cleans up temp files',
    async () => {
      const base = makeTempDir();
      const projectDir = path.join(base, 'Music & Scores $5', 'Blue Project');
      fs.mkdirSync(projectDir, { recursive: true });
      fs.writeFileSync(path.join(projectDir, 'sibling.txt'), 'from-sibling');
      fs.writeFileSync(
        path.join(projectDir, 'inspect.cjs'),
        [
          "const fs = require('fs');",
          'const [inArg, outArg] = process.argv.slice(2);',
          'const sibling = fs.readFileSync("sibling.txt", "utf8");',
          'const input = fs.readFileSync(inArg, "utf8");',
          'fs.writeFileSync(outArg, JSON.stringify({ cwd: process.cwd(), inArg, outArg, sibling, input }));',
        ].join('\n'),
      );

      const result = await executeExternalTest({
        commandLine: 'node inspect.cjs $infile $outfile',
        text: 'i1 0 1',
        projectDir,
      });

      expect(result.ok).toBe(true);
      const parsed = JSON.parse(result.output) as {
        cwd: string;
        inArg: string;
        outArg: string;
        sibling: string;
        input: string;
      };
      expect(fs.realpathSync.native(parsed.cwd)).toBe(fs.realpathSync.native(projectDir));
      expect(parsed.inArg).not.toMatch(/[/\\ ]/);
      expect(parsed.outArg).not.toMatch(/[/\\ ]/);
      expect(parsed.sibling).toBe('from-sibling');
      expect(parsed.input).toBe('i1 0 1');
      expect(fs.readdirSync(projectDir).sort()).toEqual(['inspect.cjs', 'sibling.txt']);
    },
    EXTERNAL_PROCESS_TEST_TIMEOUT,
  );

  it.skipIf(process.platform !== 'darwin' || !fs.existsSync('/usr/local/bin/cmask'))(
    'runs real cmask in a projectDir with spaces even with minimal macOS Finder PATH',
    async () => {
      const base = makeTempDir();
      const projectDir = path.join(base, 'Application Support', 'Blue', 'examples');
      fs.mkdirSync(projectDir, { recursive: true });

      const cmaskScript = [
        'f 0 5',
        'p1 const 1',
        'p2',
        'rnd uni',
        'mask [.1 .5] [.2 .8]',
        'prec 2',
        'p3 const .5',
        '',
      ].join('\n');

      const previousPath = process.env.PATH;
      process.env.PATH = '/usr/bin:/bin:/usr/sbin:/sbin';
      try {
        const result = await executeExternalTest({
          commandLine: 'cmask $infile $outfile',
          text: cmaskScript,
          projectDir,
        });

        expect(result.ok).toBe(true);
        expect(result.output).toMatch(/\bi\s*1\b/);
        expect(fs.readdirSync(projectDir)).toEqual([]);
      } finally {
        if (previousPath === undefined) {
          delete process.env.PATH;
        } else {
          process.env.PATH = previousPath;
        }
      }
    },
    EXTERNAL_PROCESS_TEST_TIMEOUT,
  );
});

describe('createMainExternalExecutor', () => {
  it('creates an executor that runs commands synchronously and returns output', () => {
    const executor = createMainExternalExecutor(() => null);
    const output = executor.execute('node -e "process.stdout.write(\'test output\')"', '', null);
    expect(output).toBe('test output');
  });

  it('uses explicit requested projectDir when provided and falls back to getProjectDir when null', () => {
    const fallbackDir = makeTempDir('blue-fallback-');
    const overrideDir = makeTempDir('blue-override-');
    fs.writeFileSync(path.join(fallbackDir, 'marker.txt'), 'fallback');
    fs.writeFileSync(path.join(overrideDir, 'marker.txt'), 'override');

    const executor = createMainExternalExecutor(() => fallbackDir);
    const cmd = "node -e \"process.stdout.write(require('fs').readFileSync('marker.txt','utf8'))\"";

    expect(executor.execute(cmd, '', null)).toBe('fallback');
    expect(executor.execute(cmd, '', overrideDir)).toBe('override');
  });

  it('throws an error when command execution fails', () => {
    const executor = createMainExternalExecutor(() => null);
    expect(() => executor.execute('false', '', null)).toThrow();
  });
});

describe('request-local external Machine execution', () => {
  const waiting = {
    commandLine: `node -e "setInterval(function () {}, 2000)"`,
    text: 'note source',
  };

  it('preserves UTF-8 input, output and the captured native project directory', async () => {
    const directory = makeTempDir('blue-external-Δ-');
    fs.writeFileSync(path.join(directory, 'marker.txt'), ' · 東京');
    const execute = createExternalMachineExecutor(directory);
    const commandLine = `node -e "const fs = require('node:fs'); fs.writeFileSync(process.argv[2], fs.readFileSync(process.argv[1],'utf8') + fs.readFileSync('marker.txt','utf8'))" $infile $outfile`;
    await expect(execute({ commandLine, text: 'i1 0 1 é' })).resolves.toBe('i1 0 1 é · 東京');
    expect(fs.readdirSync(directory)).toEqual(['marker.txt']);
  });

  it('terminates timed-out work and removes reserved files before returning a diagnostic', async () => {
    const directory = makeTempDir();
    const execute = createExternalMachineExecutor(directory, undefined, undefined, 50);
    await expect(
      execute({ ...waiting, commandLine: waiting.commandLine + ' $infile $outfile' }),
    ).rejects.toThrow(/timed out/i);
    expect(fs.readdirSync(directory)).toEqual([]);
  });

  it('aborts in-flight work and prevents an invalidated request from spawning a command', async () => {
    const directory = makeTempDir();
    const controller = new AbortController();
    const execute = createExternalMachineExecutor(directory, controller.signal);
    const inFlight = execute(waiting);
    controller.abort();
    await expect(inFlight).rejects.toThrow(/cancelled/i);
    await expect(
      createExternalMachineExecutor(directory, undefined, () => false)(waiting),
    ).rejects.toThrow(/cancelled/i);
    expect(fs.readdirSync(directory)).toEqual([]);
  });
});
