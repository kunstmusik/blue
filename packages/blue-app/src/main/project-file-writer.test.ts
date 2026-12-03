import childProcess from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { afterEach, beforeEach, expect, it, vi } from 'vite-plus/test';
import { writeProjectXml } from './project-file-writer';

let directory: string;
let project: string;
beforeEach(() => {
  directory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-save-'));
  project = path.join(directory, 'piece.blue');
});
afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  fs.rmSync(directory, { recursive: true, force: true });
});

it('creates a project and replaces its contents on the next save', () => {
  const nativeCommand = vi.spyOn(childProcess, 'execFileSync');
  writeProjectXml(project, 'first');
  expect(nativeCommand).not.toHaveBeenCalled();
  writeProjectXml(project, 'second');
  expect(fs.readFileSync(project, 'utf8')).toBe('second');
  expect(fs.readdirSync(directory)).toEqual(['piece.blue']);
});

it.skipIf(process.platform === 'win32').each(['fsyncSync', 'renameSync'] as const)(
  'preserves the old project if %s fails',
  (step) => {
    fs.writeFileSync(project, 'original');
    vi.spyOn(fs, step).mockImplementationOnce(() => {
      throw new Error('simulated I/O failure');
    });
    expect(() => writeProjectXml(project, 'replacement')).toThrow('simulated I/O failure');
    expect(fs.readFileSync(project, 'utf8')).toBe('original');
    expect(fs.readdirSync(directory)).toEqual(['piece.blue']);
  },
);

it.skipIf(process.platform === 'win32')('preserves the link and target permissions', () => {
  fs.writeFileSync(project, 'original', { mode: 0o600 });
  const link = path.join(directory, 'linked.blue');
  fs.symlinkSync(project, link);
  writeProjectXml(link, 'replacement');
  expect(fs.lstatSync(link).isSymbolicLink()).toBe(true);
  expect(fs.readFileSync(project, 'utf8')).toBe('replacement');
  expect(fs.statSync(project).mode & 0o777).toBe(0o600);
});

it.skipIf(process.platform === 'win32')(
  'recreates a missing project through relative symlinks',
  () => {
    const nested = path.join(directory, 'nested');
    fs.mkdirSync(nested);
    const link = path.join(directory, 'entry.blue');
    const intermediate = path.join(nested, 'linked.blue');
    fs.symlinkSync(path.join('nested', 'linked.blue'), link);
    fs.symlinkSync(path.join('..', 'piece.blue'), intermediate);

    writeProjectXml(link, 'recovered');

    expect(fs.readFileSync(project, 'utf8')).toBe('recovered');
    expect(fs.lstatSync(link).isSymbolicLink()).toBe(true);
    expect(fs.lstatSync(intermediate).isSymbolicLink()).toBe(true);
  },
);

it.skipIf(process.platform === 'win32')(
  'rejects a project symlink cycle without replacing either link',
  () => {
    const other = path.join(directory, 'other.blue');
    fs.symlinkSync(other, project);
    fs.symlinkSync(project, other);

    expect(() => writeProjectXml(project, 'replacement')).toThrow(/symlink cycle/);
    expect(fs.readlinkSync(project)).toBe(other);
    expect(fs.readlinkSync(other)).toBe(project);
  },
);

it('leaves the existing project in place when native metadata preservation fails', () => {
  fs.writeFileSync(project, 'original');
  vi.spyOn(childProcess, 'execFileSync').mockImplementationOnce(() => {
    throw new Error('metadata unavailable');
  });
  expect(() => writeProjectXml(project, 'replacement')).toThrow('metadata unavailable');
  expect(fs.readFileSync(project, 'utf8')).toBe('original');
  expect(fs.readdirSync(directory)).toEqual(['piece.blue']);
});

it.runIf(process.platform === 'darwin')('preserves macOS Finder info and extended ACLs', () => {
  fs.writeFileSync(project, 'original');
  childProcess.execFileSync('/bin/chmod', [
    '+a',
    'everyone allow list,search,directory_inherit,file_inherit',
    directory,
  ]);
  const removeDirectory = fs.rmdirSync;
  let stagingAcl = '';
  vi.spyOn(fs, 'rmdirSync').mockImplementationOnce((stagingDirectory) => {
    stagingAcl = childProcess.execFileSync('/bin/ls', ['-lde', String(stagingDirectory)], {
      encoding: 'utf8',
    });
    removeDirectory(stagingDirectory);
  });
  const finderInfo = Buffer.alloc(32);
  finderInfo.write('TEXTBlue');
  childProcess.execFileSync('/usr/bin/xattr', [
    '-wx',
    'com.apple.FinderInfo',
    finderInfo.toString('hex'),
    project,
  ]);
  childProcess.execFileSync('/bin/chmod', ['+a', 'everyone allow readattr', project]);
  const readAcl = () =>
    childProcess
      .execFileSync('/bin/ls', ['-le', project], { encoding: 'utf8' })
      .split('\n')
      .slice(1);
  const acl = readAcl();
  expect(acl.join('\n')).toContain('allow readattr');

  writeProjectXml(project, 'replacement');

  const actual = childProcess.execFileSync(
    '/usr/bin/xattr',
    ['-px', 'com.apple.FinderInfo', project],
    { encoding: 'utf8' },
  );
  expect(Buffer.from(actual.replace(/\s/g, ''), 'hex')).toEqual(finderInfo);
  expect(readAcl()).toEqual(acl);
  expect(stagingAcl).toContain('.blue-save-');
  expect(stagingAcl).not.toContain('group:everyone');
});

it.runIf(process.platform === 'linux')('preserves Linux user extended attributes', () => {
  fs.writeFileSync(project, 'original');
  childProcess.execFileSync('python3', [
    '-c',
    "import os, sys; os.setxattr(sys.argv[1], 'user.blue', b'music')",
    project,
  ]);
  writeProjectXml(project, 'replacement');
  const value = childProcess.execFileSync('python3', [
    '-c',
    "import os, sys; sys.stdout.buffer.write(os.getxattr(sys.argv[1], 'user.blue'))",
    project,
  ]);
  expect(value.toString()).toBe('music');
});

it.runIf(process.platform === 'win32')('preserves Windows explicit DACLs and named streams', () => {
  fs.writeFileSync(project, 'original');
  fs.writeFileSync(`${project}:blue`, 'music');
  const acl = (command: string) =>
    childProcess.execFileSync(
      'powershell.exe',
      ['-NoProfile', '-NonInteractive', '-Command', command],
      { encoding: 'utf8', env: { ...process.env, BLUE_TEST_PROJECT: project } },
    );
  acl(`
    $ErrorActionPreference = 'Stop'
    $acl = Get-Acl -LiteralPath $env:BLUE_TEST_PROJECT
    $acl.SetAccessRuleProtection($true, $true)
    Set-Acl -LiteralPath $env:BLUE_TEST_PROJECT -AclObject $acl
  `);
  const readAcl = () => acl('(Get-Acl -LiteralPath $env:BLUE_TEST_PROJECT).Sddl');
  const originalAcl = readAcl();

  writeProjectXml(project, 'replacement');

  expect(fs.readFileSync(`${project}:blue`, 'utf8')).toBe('music');
  expect(readAcl()).toBe(originalAcl);
});

it.each([true, false])(
  'keeps the original after a partial Windows replace (restore succeeds: %s)',
  (restoreSucceeds) => {
    // Exercise ReplaceFile's documented partial failure and recovery on every CI host.
    vi.stubGlobal('process', Object.create(process, { platform: { value: 'win32' } }));
    fs.writeFileSync(project, 'original');
    let backup = '';
    vi.spyOn(childProcess, 'execFileSync').mockImplementationOnce((_file, _args, options) => {
      backup = (options as { env: NodeJS.ProcessEnv }).env.BLUE_SAVE_BACKUP!;
      fs.renameSync(project, backup);
      if (!restoreSucceeds) {
        vi.spyOn(fs, 'renameSync').mockImplementationOnce(() => {
          throw Object.assign(new Error('restore denied'), { code: 'EPERM' });
        });
        vi.spyOn(console, 'warn').mockImplementation(() => {});
      }
      throw new Error('replacement failed');
    });
    if (restoreSucceeds) {
      expect(() => writeProjectXml(project, 'replacement')).toThrow('replacement failed');
      expect(fs.readFileSync(project, 'utf8')).toBe('original');
      expect(fs.readdirSync(directory)).toEqual(['piece.blue']);
    } else {
      expect(() => writeProjectXml(project, 'replacement')).toThrow(
        'Could not restore the project from',
      );
      expect(fs.readFileSync(backup, 'utf8')).toBe('original');
    }
  },
);
