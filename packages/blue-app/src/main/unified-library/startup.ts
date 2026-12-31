import { renameSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';
import { setTimeout } from 'node:timers/promises';
import { UnifiedLibraryImportExportService } from './import-export-service';
import { LibraryMigrationStateStore, type LegacyMigrationState } from './migration-state-store';
import type { UnifiedLibraryRepositoryClient } from './repository-client';
import type { RepositorySnapshot } from './repository';
import { preserveDatabaseFiles, restoreDatabaseFiles } from '../sqlite-recovery-files';

type RepositoryClientFactory = (databasePath: string) => UnifiedLibraryRepositoryClient;

interface StartupOptions {
  readonly legacyConfigurationDirectory?: string;
  readonly migrationStatePath?: string;
  readonly replacement?: {
    readonly stagedPath?: string;
    readonly validateDestination?: () => void;
  };
  readonly onMigrating?: (state: LegacyMigrationState) => void;
}

interface StartupResult {
  readonly client: UnifiedLibraryRepositoryClient;
  readonly repository: RepositorySnapshot;
  readonly migrationState?: LegacyMigrationState;
}

const SQLITE_BUSY = 5;
const STARTUP_LOCK_TIMEOUT_MS = 5000;
const STARTUP_LOCK_RETRY_MS = 25;

function isBusy(error: unknown): boolean {
  return error instanceof Error && 'errcode' in error && error.errcode === SQLITE_BUSY;
}

function lockForReplacement(coordinator: DatabaseSync, sql: string): void {
  try {
    coordinator.exec(sql);
  } catch (error) {
    if (isBusy(error))
      throw new Error('Unified Library recovery is locked by another open or starting library', {
        cause: error,
      });
    throw error;
  }
}

function retainReadLock(lease: DatabaseSync): void {
  lease.exec('BEGIN');
  // Reading the schema acquires the shared file lock even when the database has no tables.
  lease.prepare('SELECT rootpage FROM sqlite_schema LIMIT 1').get();
}

async function lockStartup(coordinator: DatabaseSync): Promise<void> {
  const deadline = performance.now() + STARTUP_LOCK_TIMEOUT_MS;
  for (;;) {
    try {
      coordinator.exec('BEGIN IMMEDIATE');
      return;
    } catch (error) {
      if (!isBusy(error)) throw error;
      const remaining = deadline - performance.now();
      if (remaining <= 0)
        throw new Error('Unified Library startup is locked by another process', { cause: error });
      await setTimeout(Math.min(STARTUP_LOCK_RETRY_MS, remaining));
    }
  }
}

export async function openUnifiedLibraryRepository(
  databasePath: string,
  { legacyConfigurationDirectory, migrationStatePath, replacement, onMigrating }: StartupOptions,
  createRepository: RepositoryClientFactory,
): Promise<StartupResult> {
  const stateStore =
    migrationStatePath && (replacement || legacyConfigurationDirectory)
      ? new LibraryMigrationStateStore(migrationStatePath)
      : null;
  // The two databases store no data and are never unlinked. Their transactions guard
  // startup and open clients independently, and SQLite releases them on process exit.
  const coordinator =
    databasePath === ':memory:'
      ? null
      : new DatabaseSync(`${databasePath}.startup.sqlite`, { timeout: 0 });
  let lease: DatabaseSync | null = null;
  let client: UnifiedLibraryRepositoryClient | undefined;
  let preserved: ReturnType<typeof preserveDatabaseFiles> | undefined;
  try {
    if (coordinator) {
      if (replacement) lockForReplacement(coordinator, 'BEGIN IMMEDIATE');
      else await lockStartup(coordinator);
      lease = new DatabaseSync(`${databasePath}.lease.sqlite`, { timeout: 0 });
      if (lease.prepare('PRAGMA journal_mode').get()?.journal_mode !== 'delete')
        throw new Error('Unified Library lease requires SQLite rollback journal mode');
      if (replacement) lockForReplacement(lease, 'BEGIN EXCLUSIVE');
      else retainReadLock(lease);
    }
    if (replacement) {
      replacement.validateDestination?.();
      preserved = preserveDatabaseFiles(databasePath);
      if (replacement.stagedPath) renameSync(replacement.stagedPath, databasePath);
    }

    client = createRepository(databasePath);
    let repository = await client.getSnapshot();
    let migrationState: LegacyMigrationState | undefined;
    if (stateStore) {
      migrationState = stateStore.load().legacyMigrationState;
      if (replacement && migrationState === 'never') {
        migrationState = stateStore.finishAttempt({
          state: 'skipped',
          resultKind: 'noSources',
          batchId: null,
        }).legacyMigrationState;
      } else if (!replacement && legacyConfigurationDirectory) {
        onMigrating?.(migrationState);
        const importer = new UnifiedLibraryImportExportService(client);
        try {
          await importer.runAutomaticMigration(legacyConfigurationDirectory, stateStore);
        } finally {
          importer.dispose();
        }
        migrationState = stateStore.load().legacyMigrationState;
        repository = await client.getSnapshot();
      }
    }

    if (lease) {
      if (replacement) {
        // The startup gate excludes new readers and other replacements during the downgrade.
        lease.exec('ROLLBACK');
        retainReadLock(lease);
      }
      const held = lease;
      client.holdLifetimeLease(() => held.close());
      lease = null;
    }
    return { client, repository, migrationState };
  } catch (error) {
    await client?.close().catch(() => undefined);
    if (preserved) restoreDatabaseFiles(databasePath, preserved);
    throw error;
  } finally {
    lease?.close();
    coordinator?.close();
  }
}
