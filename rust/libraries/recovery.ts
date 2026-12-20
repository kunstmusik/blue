import { mkdtempSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { createVerifiedRepositoryBackup } from '../../packages/blue-app/src/main/unified-library/recovery';
import { UnifiedLibraryRepositoryClient } from '../../packages/blue-app/src/main/unified-library/repository-client';
import {
  MissingLibraryStoreStateError,
  readLibraryDatabaseVersion,
} from '../../packages/blue-app/src/main/unified-library/schema';
import { openUnifiedLibraryRepository } from '../../packages/blue-app/src/main/unified-library/startup';
import { pathStat, type ProfilePaths } from './exchange';

const sqliteCorrupt = 11;
const sqliteNotDatabase = 26;

function sqliteError(error: unknown, code: number): boolean {
  return (
    error instanceof Error &&
    'errcode' in error &&
    typeof error.errcode === 'number' &&
    (error.errcode & 255) === code
  );
}

function assertFailedLibrary(databasePath: string): void {
  if (!pathStat(databasePath)?.isFile()) {
    throw new Error('There is no damaged library file to replace. Retry opening the library.');
  }
  let database: DatabaseSync | undefined;
  let recognized = false;
  try {
    database = new DatabaseSync(databasePath, { readOnly: true, timeout: 0 });
    database.exec('PRAGMA trusted_schema = OFF');
    // Refuse newer and unrelated SQLite databases before trying recovery.
    recognized = readLibraryDatabaseVersion(database) > 0;
    if (!recognized || database.prepare('PRAGMA quick_check').get()?.quick_check === 'ok')
      throw new Error('The Unified Library can be opened. Retry opening it before recovery.');
  } catch (error) {
    if (
      !(error instanceof MissingLibraryStoreStateError) &&
      !sqliteError(error, sqliteNotDatabase) &&
      !(recognized && sqliteError(error, sqliteCorrupt))
    ) {
      throw error;
    }
  } finally {
    database?.close();
  }
}

export async function recoverLibrary(profile: ProfilePaths, backupPath?: string) {
  const { databasePath } = profile;
  const validateDestination = () => assertFailedLibrary(databasePath);
  const open = (stagedPath?: string) =>
    openUnifiedLibraryRepository(
      databasePath,
      { ...profile, replacement: { stagedPath, validateDestination } },
      UnifiedLibraryRepositoryClient.openInline,
    );

  if (backupPath === undefined) return open();
  const backup = pathStat(backupPath);
  if (!backup?.isFile()) throw new Error('Select a regular SQLite library backup file.');
  const current = pathStat(databasePath);
  if (current?.dev === backup.dev && current.ino === backup.ino)
    throw new Error('Select a backup separate from the current library database.');

  const temporary = mkdtempSync(databasePath + '.restore-');
  try {
    const stagedPath = join(temporary, 'library.sqlite');
    await createVerifiedRepositoryBackup(backupPath, stagedPath);
    const staged = new DatabaseSync(stagedPath, { readOnly: true });
    try {
      staged.exec('PRAGMA trusted_schema = OFF');
      readLibraryDatabaseVersion(staged);
    } finally {
      staged.close();
    }
    return await open(stagedPath);
  } finally {
    rmSync(temporary, { recursive: true, force: true });
  }
}
