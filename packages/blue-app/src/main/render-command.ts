import { open } from 'fs/promises';
import * as fs from 'fs';
import * as os from 'os';
import * as path from 'path';

const tempCsdSnapshots = new Map<string, fs.BigIntStats>();

function quoteCommandPart(part: string): string {
  if (!part) {
    return '""';
  }
  if (/[\s"]/u.test(part)) {
    return `"${part.replaceAll('"', '\\"')}"`;
  }
  return part;
}

export async function writeTempCsdSnapshot(
  csdText: string,
  preferredDirectory?: string | null,
): Promise<string | null> {
  const tempName = `tempCsd${Date.now()}${Math.floor(Math.random() * 1_000_000)}.csd`;
  const candidateDirectories = [
    preferredDirectory && preferredDirectory.trim().length > 0 ? preferredDirectory : null,
    os.tmpdir(),
  ];

  for (const directory of candidateDirectories) {
    if (!directory) {
      continue;
    }

    try {
      if (!fs.existsSync(directory) || !fs.statSync(directory).isDirectory()) {
        continue;
      }

      const tempPath = path.join(directory, tempName);
      const handle = await open(tempPath, 'wx');
      try {
        try {
          await handle.writeFile(csdText, 'utf-8');
        } finally {
          // Bind even a partial write to the opened file, never to a later
          // occupant of the same path.
          tempCsdSnapshots.set(tempPath, await handle.stat({ bigint: true }));
        }
      } finally {
        await handle.close();
      }
      return tempPath;
    } catch {
      continue;
    }
  }

  return null;
}

export async function cleanupTempCsdSnapshot(snapshotPath: string): Promise<void> {
  const created = tempCsdSnapshots.get(snapshotPath);
  if (!created) return;
  tempCsdSnapshots.delete(snapshotPath);
  try {
    const current = fs.lstatSync(snapshotPath, { bigint: true });
    if (
      current.isFile() &&
      current.dev === created.dev &&
      current.ino === created.ino &&
      current.size === created.size &&
      current.mtimeNs === created.mtimeNs &&
      current.ctimeNs === created.ctimeNs
    )
      fs.unlinkSync(snapshotPath);
  } catch {
    // Leave unverifiable or inaccessible files untouched.
  }
}

export async function cleanupTempCsdSnapshots(): Promise<void> {
  await Promise.all(Array.from(tempCsdSnapshots.keys()).map(cleanupTempCsdSnapshot));
}

export function buildRenderCommandString(
  options: string[],
  csdPath: string | null,
  executablePath?: string | null,
): string {
  const normalizedOptions = options.map((opt) => opt.trim()).filter((opt) => opt.length > 0);

  const hasExecutable = normalizedOptions.length > 0 && !normalizedOptions[0]!.startsWith('-');
  const commandParts = hasExecutable
    ? [...normalizedOptions]
    : [
        executablePath && executablePath.trim().length > 0 ? executablePath : 'csound',
        ...normalizedOptions,
      ];

  if (csdPath) {
    commandParts.push(csdPath);
  }

  return commandParts.map((part) => quoteCommandPart(part)).join(' ');
}

export function formatRenderCommandLine(
  options: string[],
  csdPath: string | null,
  executablePath?: string | null,
): string {
  return `Render Command ( ${buildRenderCommandString(options, csdPath, executablePath)} )\n`;
}
