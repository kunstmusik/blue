import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { readFileSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';
import { setImmediate } from 'node:timers/promises';
import { describe, expect, it, vi } from 'vite-plus/test';
import { LibraryMigrationStateStore } from './migration-state-store';
import { UnifiedLibraryRepositoryClient } from './repository-client';
import { UnifiedLibraryService } from './service';
import { openUnifiedLibraryRepository } from './startup';
import { createUnifiedLibraryTestDirectory, writeFixtureFile } from './test-helpers';

const PAD_LIBRARY =
  '<instrumentLibrary><instrumentCategory categoryName="Instrument Library" isRoot="true"><instrument type="blue.orchestra.GenericInstrument"><name>Pad</name><instrumentText>out 0</instrumentText></instrument></instrumentCategory></instrumentLibrary>';

function fixture() {
  const directory = createUnifiedLibraryTestDirectory('blue-library-startup-');
  return {
    ...directory,
    options: {
      legacyConfigurationDirectory: directory.directory,
      migrationStatePath: directory.statePath,
    },
  };
}

describe('shared user library startup', () => {
  it('imports the same Java source once when Electron and the headless host start together', async () => {
    const { databasePath, statePath, directory, options, cleanup } = fixture();
    const source = writeFixtureFile(directory, 'userInstrumentLibrary.xml', PAD_LIBRARY);
    const electron = new UnifiedLibraryService(
      databasePath,
      UnifiedLibraryRepositoryClient.openForTesting,
      undefined,
      options,
    );
    let headless: UnifiedLibraryRepositoryClient | undefined;
    try {
      const starting = electron.start();
      expect(electron.start()).toBe(starting);
      const opened = await openUnifiedLibraryRepository(
        databasePath,
        options,
        UnifiedLibraryRepositoryClient.openInline,
      );
      headless = opened.client;
      expect(opened).toMatchObject({
        migrationState: 'completed',
        repository: { itemCounts: { instrument: 1 } },
      });
      expect(await starting).toMatchObject({
        phase: 'ready',
        migrationState: 'completed',
        userItemCounts: { instrument: 1 },
      });
      const [batch] = await headless.listImportHistory();
      expect(await headless.listImportHistory()).toHaveLength(1);
      expect(batch).toMatchObject({ mode: 'automatic', status: 'completed', sourceCount: 1 });
      expect(new LibraryMigrationStateStore(statePath).load()).toMatchObject({
        legacyMigrationState: 'completed',
        attemptStatus: 'idle',
        lastImportBatchId: batch?.id,
      });
      expect(readFileSync(source, 'utf8')).toBe(PAD_LIBRARY);
    } finally {
      await electron.stop();
      await headless?.close();
      cleanup();
    }
  });

  it('waits before opening the repository and acquires the startup lock after its holder exits', async () => {
    const { databasePath, options, cleanup } = fixture();
    const holder = spawn(
      process.execPath,
      [
        '--input-type=module',
        '-e',
        [
          "import { DatabaseSync } from 'node:sqlite';",
          'const database = new DatabaseSync(process.argv[1]);',
          "database.exec('BEGIN IMMEDIATE');",
          "process.send('locked');",
          'process.on("message", () => {});',
        ].join('\n'),
        `${databasePath}.startup.sqlite`,
      ],
      { stdio: ['ignore', 'ignore', 'inherit', 'ipc'] },
    );
    const exited = once(holder, 'exit');
    let opening: ReturnType<typeof openUnifiedLibraryRepository> | undefined;
    try {
      const [message] = await Promise.race([
        once(holder, 'message'),
        exited.then(() => {
          throw new Error('Startup lock holder exited before acquiring the lock');
        }),
      ]);
      expect(message).toBe('locked');
      const open = vi.fn(UnifiedLibraryRepositoryClient.openInline);
      opening = openUnifiedLibraryRepository(databasePath, options, open);
      await setImmediate();
      expect(open).not.toHaveBeenCalled();
      holder.kill('SIGKILL');
      await exited;
      expect(await opening).toMatchObject({
        migrationState: 'skipped',
        repository: { contentRevision: 0 },
      });
      expect(open).toHaveBeenCalledTimes(1);
    } finally {
      holder.kill('SIGKILL');
      await exited;
      if (opening)
        await opening.then(
          ({ client }) => client.close(),
          () => undefined,
        );
      cleanup();
    }
  });

  it('leaves an interrupted migration and its committed content available for recovery', async () => {
    const { databasePath, statePath, directory, options, cleanup } = fixture();
    const state = new LibraryMigrationStateStore(statePath);
    const client = UnifiedLibraryRepositoryClient.openInline(databasePath);
    let reopened: UnifiedLibraryRepositoryClient | undefined;
    try {
      state.beginAttempt();
      const root = await client.getRoot('instrument');
      await client.createFolder({
        libraryType: 'instrument',
        parentId: root.id,
        displayName: 'Existing folder',
      });
      await client.close();
      const interrupted = readFileSync(statePath, 'utf8');
      writeFixtureFile(directory, 'userInstrumentLibrary.xml', PAD_LIBRARY);

      const opened = await openUnifiedLibraryRepository(
        databasePath,
        options,
        UnifiedLibraryRepositoryClient.openInline,
      );
      reopened = opened.client;
      expect(state.load().attemptStatus).toBe('interrupted');
      expect(readFileSync(statePath, 'utf8')).toBe(interrupted);
      expect(opened.repository).toMatchObject({
        contentRevision: 1,
        itemCounts: { instrument: 0 },
      });
      expect(await reopened.listImportHistory()).toEqual([]);
    } finally {
      await client.close();
      await reopened?.close();
      cleanup();
    }
  });

  it('releases startup coordination after an open failure without writing migration state', async () => {
    const { databasePath, statePath, directory, options, cleanup } = fixture();
    const incompatible = new DatabaseSync(databasePath);
    incompatible.exec('PRAGMA user_version = 99');
    incompatible.close();
    let reopened: UnifiedLibraryRepositoryClient | undefined;
    try {
      const open = () =>
        openUnifiedLibraryRepository(
          databasePath,
          options,
          UnifiedLibraryRepositoryClient.openInline,
        );
      await expect(open()).rejects.toThrow(/newer Unified Library schema/);
      expect(() => readFileSync(statePath)).toThrow(/ENOENT/);
      const database = new DatabaseSync(databasePath);
      try {
        expect(database.prepare('PRAGMA user_version').get()).toEqual({ user_version: 99 });
        database.exec('PRAGMA user_version = 0');
      } finally {
        database.close();
      }
      writeFixtureFile(directory, 'userInstrumentLibrary.xml', PAD_LIBRARY);
      const opened = await open();
      reopened = opened.client;
      expect(opened).toMatchObject({
        migrationState: 'completed',
        repository: { itemCounts: { instrument: 1 } },
      });
    } finally {
      await reopened?.close();
      cleanup();
    }
  });
});
