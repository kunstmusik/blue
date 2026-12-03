import * as fs from 'node:fs';
import { randomUUID } from 'node:crypto';

interface PreservedDatabaseFile {
  readonly originalPath: string;
  readonly preservedPath: string;
}

function databaseFiles(databasePath: string): string[] {
  if (databasePath === ':memory:') return [];
  return [databasePath, `${databasePath}-wal`, `${databasePath}-shm`, `${databasePath}-journal`];
}

export function preserveDatabaseFiles(databasePath: string): PreservedDatabaseFile[] {
  const suffix = `.failed-${Date.now()}-${randomUUID()}`;
  const preserved: PreservedDatabaseFile[] = [];
  try {
    for (const originalPath of databaseFiles(databasePath)) {
      if (!fs.existsSync(originalPath)) continue;
      const preservedPath = databasePath + suffix + originalPath.slice(databasePath.length);
      fs.renameSync(originalPath, preservedPath);
      preserved.push({ originalPath, preservedPath });
    }
    return preserved;
  } catch (error) {
    for (const file of preserved.reverse()) {
      if (fs.existsSync(file.preservedPath) && !fs.existsSync(file.originalPath)) {
        fs.renameSync(file.preservedPath, file.originalPath);
      }
    }
    throw error;
  }
}

export function restoreDatabaseFiles(
  databasePath: string,
  preserved: readonly PreservedDatabaseFile[],
): void {
  for (const currentPath of databaseFiles(databasePath)) {
    if (fs.existsSync(currentPath)) fs.rmSync(currentPath, { force: true });
  }
  for (const file of preserved) {
    if (fs.existsSync(file.preservedPath) && !fs.existsSync(file.originalPath)) {
      fs.renameSync(file.preservedPath, file.originalPath);
    }
  }
}
