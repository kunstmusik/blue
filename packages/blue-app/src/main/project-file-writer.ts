import childProcess from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { randomUUID } from 'node:crypto';

function writeAndFlush(descriptor: number, xml: string): void {
  try {
    fs.writeFileSync(descriptor, xml, 'utf8');
    fs.fsyncSync(descriptor);
  } finally {
    fs.closeSync(descriptor);
  }
}

// Use the stock Windows PowerShell/.NET Framework. File.Replace preserves native DACLs
// and named streams. Restrict the staging directory before writing in a shared folder.
const windowsReplace = `
$ErrorActionPreference = 'Stop'
$acl = [System.Security.AccessControl.DirectorySecurity]::new()
$acl.SetAccessRuleProtection($true, $false)
$user = [System.Security.Principal.WindowsIdentity]::GetCurrent().User
$acl.AddAccessRule([System.Security.AccessControl.FileSystemAccessRule]::new(
  $user, 'FullControl', 'ContainerInherit,ObjectInherit', 'None', 'Allow'))
[System.IO.Directory]::SetAccessControl([System.IO.Path]::GetDirectoryName($env:BLUE_SAVE_STAGE), $acl)
$file = [System.IO.File]::Open($env:BLUE_SAVE_STAGE, 'CreateNew', 'Write', 'None')
try {
  [Console]::OpenStandardInput().CopyTo($file)
  $file.Flush($true)
} finally {
  $file.Dispose()
}
[System.IO.File]::Replace($env:BLUE_SAVE_STAGE, $env:BLUE_SAVE_TARGET, $env:BLUE_SAVE_BACKUP, $false)
`;

function replaceWindowsProject(target: string, staged: string, backup: string, xml: string): void {
  const powershell = path.join(
    process.env.SystemRoot ?? 'C:\\Windows',
    'System32/WindowsPowerShell/v1.0/powershell.exe',
  );
  try {
    childProcess.execFileSync(
      powershell,
      ['-NoLogo', '-NoProfile', '-NonInteractive', '-Command', windowsReplace],
      {
        input: Buffer.from(xml, 'utf8'),
        env: {
          ...process.env,
          BLUE_SAVE_STAGE: staged,
          BLUE_SAVE_TARGET: target,
          BLUE_SAVE_BACKUP: backup,
        },
        windowsHide: true,
        stdio: ['pipe', 'ignore', 'pipe'],
      },
    );
  } catch (error) {
    // ReplaceFile can fail after it has moved the old project to its backup name.
    try {
      fs.renameSync(backup, target);
    } catch (restoreError) {
      if ((restoreError as NodeJS.ErrnoException).code !== 'ENOENT') {
        throw new AggregateError(
          [error, restoreError],
          `Could not restore the project from ${backup}`,
        );
      }
    }
    throw error;
  }
  removeTemporaryFile(backup);
}

function removeTemporaryFile(filePath: string): void {
  try {
    fs.rmSync(filePath, { force: true });
  } catch (error) {
    console.warn('Failed to remove a temporary project save', filePath, error);
  }
}

function replaceProject(target: string, stat: fs.Stats, xml: string): void {
  if (!stat.isFile()) throw new Error('The project destination must be a regular file.');
  // Check actual write access (including Windows ACLs) without truncating the file.
  fs.closeSync(fs.openSync(target, fs.constants.O_WRONLY));
  const directory = fs.mkdtempSync(path.join(path.dirname(target), '.blue-save-'));
  const staged = path.join(directory, 'new');
  try {
    if (process.platform === 'win32') {
      replaceWindowsProject(target, staged, path.join(directory, 'original'), xml);
      return;
    }

    if (process.platform === 'darwin') {
      // mkdtemp(0700) on macOS still inherits directory ACLs from shared folders.
      childProcess.execFileSync('/bin/chmod', ['-N', directory], {
        stdio: ['ignore', 'ignore', 'pipe'],
      });
    }
    // macOS cp -p preserves Finder metadata and ACLs. Its explicit clone mode
    // drops ACLs. GNU cp can copy attributes without copying the file contents.
    const flags =
      process.platform === 'darwin'
        ? ['-p']
        : ['--attributes-only', '--preserve=mode,ownership,xattr'];
    childProcess.execFileSync('/bin/cp', [...flags, '--', target, staged], {
      stdio: ['ignore', 'ignore', 'pipe'],
    });
    const copied = fs.statSync(staged);
    // cp -p can silently drop ownership when the caller lacks permission to set it.
    if (
      copied.uid !== stat.uid ||
      copied.gid !== stat.gid ||
      (copied.mode & 0o777) !== (stat.mode & 0o777)
    ) {
      throw new Error('Could not preserve the project owner or permissions.');
    }
    writeAndFlush(fs.openSync(staged, 'w'), xml);
    fs.renameSync(staged, target);
  } finally {
    removeTemporaryFile(staged);
    try {
      // An unrecovered Windows backup must survive cleanup.
      fs.rmdirSync(directory);
    } catch (error) {
      console.warn('Failed to remove a temporary project save directory', directory, error);
    }
  }
}

/** Publish a complete project while preserving the target of a project symlink. */
export function writeProjectXml(filePath: string, xml: string): void {
  let target = path.resolve(filePath);
  let stat = fs.lstatSync(target, { throwIfNoEntry: false });
  const links = new Set<string>();
  while (stat?.isSymbolicLink()) {
    const parent = fs.realpathSync.native(path.dirname(target));
    const link = path.join(parent, path.basename(target));
    if (links.has(link)) throw new Error(`Project symlink cycle at ${link}`);
    links.add(link);
    const next = fs.readlinkSync(link);
    // Let the filesystem resolve any directory symlinks before a following "..".
    target = path.isAbsolute(next) ? next : path.format({ dir: parent, base: next });
    stat = fs.lstatSync(target, { throwIfNoEntry: false });
  }
  const directory = path.dirname(target);
  if (stat) {
    replaceProject(target, stat, xml);
  } else {
    // Create directly in the project directory to inherit its normal new-file permissions.
    const staged = path.join(directory, `.blue-save-${randomUUID()}.tmp`);
    const descriptor = fs.openSync(staged, 'wx', 0o666);
    try {
      writeAndFlush(descriptor, xml);
      fs.renameSync(staged, target);
    } finally {
      removeTemporaryFile(staged);
    }
  }

  // The rename has committed. Directory flush is supported on some hosts.
  try {
    const parent = fs.openSync(directory, 'r');
    try {
      fs.fsyncSync(parent);
    } finally {
      fs.closeSync(parent);
    }
  } catch {
    // Windows and some filesystems cannot open or flush a directory.
  }
}
