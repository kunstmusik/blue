import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';
import { CliExternalCommands } from './external-commands';

const createdDirs: string[] = [];

function makeTempDir(): string {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-cli-ext-'));
  createdDirs.push(dir);
  return dir;
}

afterEach(() => {
  vi.restoreAllMocks();
  while (createdDirs.length > 0) {
    const dir = createdDirs.pop()!;
    try {
      fs.rmSync(dir, { recursive: true, force: true });
    } catch {
      /* ignore */
    }
  }
});

it('records setup errors so External cannot hide them as an empty score', () => {
  vi.spyOn(fs, 'writeFileSync').mockImplementation(() => {
    throw new Error('synthetic permission failure');
  });
  const commands = new CliExternalCommands(process.cwd());
  expect(() => commands.execute('generator', '')).toThrow('synthetic permission failure');
  expect(commands.failure?.message).toContain('synthetic permission failure');
});

const subprocessTestTimeout = process.platform === 'win32' ? 20_000 : undefined;
describe('External command subprocesses', { timeout: subprocessTestTimeout }, () => {
  it('records a failure when a successful generator leaves $outfile untouched', () => {
    const projectDir = makeTempDir();
    fs.writeFileSync(path.join(projectDir, 'ignore.cjs'), "process.stdout.write('diagnostic');");

    const commands = new CliExternalCommands(projectDir);
    expect(() => commands.execute('node ignore.cjs $outfile $infile', 'score')).toThrow(
      'did not write $outfile',
    );
    expect(commands.failure?.message).toContain('did not write $outfile');
    expect(fs.readdirSync(projectDir)).toEqual(['ignore.cjs']);
  });

  it('passes basename-only $infile/$outfile with cwd=projectDirectory containing spaces and cleans up temp files', () => {
    const base = makeTempDir();
    const projectDir = path.join(base, 'Music & Scores $5', 'Blue Project');
    fs.mkdirSync(projectDir, { recursive: true });
    fs.writeFileSync(path.join(projectDir, 'sibling.txt'), 'cli-sibling');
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

    const commands = new CliExternalCommands(projectDir);
    const raw = commands.execute('node inspect.cjs $infile $outfile', 'i1 0 1');
    const parsed = JSON.parse(raw) as {
      cwd: string;
      inArg: string;
      outArg: string;
      sibling: string;
      input: string;
    };

    expect(fs.realpathSync.native(parsed.cwd)).toBe(fs.realpathSync.native(projectDir));
    expect(parsed.inArg).not.toMatch(/[/\\ ]/);
    expect(parsed.outArg).not.toMatch(/[/\\ ]/);
    expect(parsed.sibling).toBe('cli-sibling');
    expect(parsed.input).toBe('i1 0 1');
    expect(fs.readdirSync(projectDir).sort()).toEqual(['inspect.cjs', 'sibling.txt']);
  });

  it('surfaces stdout in failure message when failing command writes errors to stdout', () => {
    const projectDir = makeTempDir();
    fs.writeFileSync(
      path.join(projectDir, 'fail-stdout.cjs'),
      "process.stdout.write('Usage: cmask parameterfilename [scorefilename]\\n'); process.exit(255);\n",
    );

    const commands = new CliExternalCommands(projectDir);
    expect(() => commands.execute('node fail-stdout.cjs $infile', 'input data')).toThrow(
      'Usage: cmask parameterfilename [scorefilename]',
    );
    expect(commands.failure?.message).toContain('Usage: cmask parameterfilename [scorefilename]');
    expect(fs.readdirSync(projectDir)).toEqual(['fail-stdout.cjs']);
  });
});
