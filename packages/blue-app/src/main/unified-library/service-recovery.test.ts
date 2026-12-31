import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { describe, expect, it } from 'vite-plus/test';
import { createDeferred } from '../project-history-test-support';
import { UnifiedLibraryRepositoryClient } from './repository-client';
import { UnifiedLibraryRepository } from './repository';
import { UnifiedLibraryService } from './service';
import { openUnifiedLibraryRepository } from './startup';
import { createUnifiedLibraryTestDirectory } from './test-helpers';

describe('library service recovery', () => {
  it('creates a fresh database only after preserving an unusable original', async () => {
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-service-recovery-'));
    const databasePath = path.join(directory, 'blue_libraries.sqlite');
    const database = new DatabaseSync(databasePath);
    database.exec('PRAGMA user_version = 99');
    database.close();
    const service = new UnifiedLibraryService(
      databasePath,
      UnifiedLibraryRepositoryClient.openForTesting,
    );
    try {
      expect((await service.start()).phase).toBe('readOnlyFailure');
      const recovered = await service.createFreshRecoveryDatabase();
      expect(recovered).toMatchObject({ ok: true, value: { phase: 'ready', writable: true } });
      expect(
        fs.readdirSync(directory).some((name) => name.startsWith('blue_libraries.sqlite.failed-')),
      ).toBe(true);
    } finally {
      await service.stop();
      fs.rmSync(directory, { recursive: true, force: true });
    }
  });

  it.each(['restore', 'fresh'])(
    'preserves the complete failed library and isolates its WAL on %s',
    async (mode) => {
      const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-recovery-wal-'));
      const target = path.join(directory, 'library.sqlite');
      const backup = path.join(directory, 'backup.sqlite');
      const writerPath = path.join(directory, 'writer.sqlite');
      const service = new UnifiedLibraryService(
        target,
        UnifiedLibraryRepositoryClient.openForTesting,
      );
      try {
        UnifiedLibraryRepository.open(backup).close();
        fs.copyFileSync(backup, writerPath);
        const writer = new DatabaseSync(writerPath);
        try {
          writer.exec(
            'PRAGMA wal_autocheckpoint = 0; UPDATE library_store_state SET content_revision = 87',
          );
          // Capture the files as an interrupted writer would leave them.
          for (const suffix of ['', '-wal', '-shm'])
            fs.copyFileSync(writerPath + suffix, target + suffix);
        } finally {
          writer.close();
        }
        // An interrupted older restore must not block a new one.
        fs.writeFileSync(target + '.restore.tmp', 'old staging file');
        const result =
          mode === 'restore'
            ? await service.restoreRecoveryBackup(backup)
            : await service.createFreshRecoveryDatabase();
        expect(result).toMatchObject({ ok: true, value: { phase: 'ready', contentRevision: 0 } });
        const preserved = fs
          .readdirSync(directory)
          .find(
            (name) =>
              name.startsWith('library.sqlite.failed-') &&
              !name.endsWith('-wal') &&
              !name.endsWith('-shm'),
          );
        expect(preserved).toBeDefined();
        const preservedPath = path.join(directory, preserved!);
        expect(fs.existsSync(preservedPath + '-wal')).toBe(true);
        expect(fs.existsSync(preservedPath + '-shm')).toBe(true);
        const original = new DatabaseSync(preservedPath, { readOnly: true });
        try {
          expect(
            original.prepare('SELECT content_revision FROM library_store_state').get()
              ?.content_revision,
          ).toBe(87);
        } finally {
          original.close();
        }
      } finally {
        await service.stop();
        fs.rmSync(directory, { recursive: true, force: true });
      }
    },
  );

  it('captures committed WAL pages from a selected backup and rejects unrelated SQLite files', async () => {
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-backup-source-'));
    const target = path.join(directory, 'library.sqlite');
    const backup = path.join(directory, 'backup.sqlite');
    const unrelated = path.join(directory, 'other.sqlite');
    const service = new UnifiedLibraryService(
      target,
      UnifiedLibraryRepositoryClient.openForTesting,
    );
    try {
      const other = new DatabaseSync(unrelated);
      other.exec('CREATE TABLE other (value TEXT)');
      other.close();
      fs.writeFileSync(target, 'unusable original');
      expect(await service.restoreRecoveryBackup(unrelated)).toMatchObject({ ok: false });
      expect(fs.readFileSync(target, 'utf8')).toBe('unusable original');
      UnifiedLibraryRepository.open(backup).close();
      const writer = new DatabaseSync(backup);
      try {
        writer.exec(
          'PRAGMA wal_autocheckpoint = 0; UPDATE library_store_state SET content_revision = 19',
        );
        expect(await service.restoreRecoveryBackup(backup)).toMatchObject({
          ok: true,
          value: { phase: 'ready', contentRevision: 19 },
        });
      } finally {
        writer.close();
      }
    } finally {
      await service.stop();
      fs.rmSync(directory, { recursive: true, force: true });
    }
  });

  it('keeps the started repository usable when recovery is requested during startup', async () => {
    const { databasePath, cleanup } = createUnifiedLibraryTestDirectory();
    const service = new UnifiedLibraryService(
      databasePath,
      UnifiedLibraryRepositoryClient.openForTesting,
    );
    const phases: string[] = [];
    const unsubscribe = service.onSnapshot(({ phase }) => phases.push(phase));
    try {
      const starting = service.start();
      const recovery = service.retryRecovery();

      expect(await starting).toMatchObject({ phase: 'ready', writable: true });
      expect(await recovery).toMatchObject({ ok: false, error: { code: 'cancelled' } });
      expect(phases).toEqual(['initializing', 'ready']);
      expect(
        await service.browseLibraries({
          parent: { scope: 'user', libraryType: 'instrument' },
        }),
      ).toMatchObject({
        ok: true,
        value: { parent: { displayName: 'Instrument Library' }, children: [] },
      });
    } finally {
      unsubscribe();
      await service.stop();
      cleanup();
    }
  });

  it('processes recovery requested during a failed startup', async () => {
    const { databasePath, cleanup } = createUnifiedLibraryTestDirectory();
    let attempts = 0;
    const service = new UnifiedLibraryService(databasePath, (filePath) => {
      attempts += 1;
      if (attempts === 1) throw new Error('Injected startup failure');
      return UnifiedLibraryRepositoryClient.openForTesting(filePath);
    });
    try {
      const starting = service.start();
      const recovery = service.retryRecovery();

      expect(await starting).toMatchObject({ phase: 'readOnlyFailure' });
      expect(await recovery).toMatchObject({ ok: true, value: { phase: 'ready' } });
      expect(attempts).toBe(2);
    } finally {
      await service.stop();
      cleanup();
    }
  });

  it('coalesces duplicate recovery and waits for it before stopping', async () => {
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-recovery-stop-'));
    const target = path.join(directory, 'library.sqlite');
    const backup = path.join(directory, 'backup.sqlite');
    const service = new UnifiedLibraryService(
      target,
      UnifiedLibraryRepositoryClient.openForTesting,
    );
    try {
      UnifiedLibraryRepository.open(backup).close();
      const recovery = service.restoreRecoveryBackup(backup);
      expect(service.restoreRecoveryBackup(backup)).toBe(recovery);
      const stopped = service.stop();
      expect(await service.createFreshRecoveryDatabase()).toMatchObject({ ok: false });
      await recovery;
      await stopped;
      expect(service.getSnapshot().phase).toBe('stopped');
    } finally {
      await service.stop();
      fs.rmSync(directory, { recursive: true, force: true });
    }
  });

  it.each(['restore', 'fresh'])(
    'refuses %s while another host is open and keeps the recovered repository protected',
    async (mode) => {
      const { databasePath, directory, cleanup } = createUnifiedLibraryTestDirectory();
      const backup = path.join(directory, 'backup.sqlite');
      const app = new UnifiedLibraryService(
        databasePath,
        UnifiedLibraryRepositoryClient.openForTesting,
      );
      const competingApp = new UnifiedLibraryService(
        databasePath,
        UnifiedLibraryRepositoryClient.openForTesting,
      );
      const { client: owner } = await openUnifiedLibraryRepository(
        databasePath,
        {},
        UnifiedLibraryRepositoryClient.openInline,
      );
      try {
        UnifiedLibraryRepository.open(backup).close();
        const root = await owner.getRoot('instrument');
        const folder = await owner.createFolder({
          libraryType: 'instrument',
          parentId: root.id,
          displayName: 'Original folder',
        });
        const recover = () =>
          mode === 'fresh' ? app.createFreshRecoveryDatabase() : app.restoreRecoveryBackup(backup);
        expect(await recover()).toMatchObject({ ok: false });
        expect(app.getSnapshot()).toMatchObject({ failure: { kind: 'lock', retryable: true } });
        expect(fs.readdirSync(directory).some((name) => name.includes('.failed-'))).toBe(false);
        expect((await owner.getNode(folder.id)).displayName).toBe('Original folder');
        await owner.close();

        expect(await recover()).toMatchObject({ ok: true, value: { phase: 'ready' } });
        expect(await competingApp.createFreshRecoveryDatabase()).toMatchObject({ ok: false });
        expect(competingApp.getSnapshot()).toMatchObject({ failure: { kind: 'lock' } });
      } finally {
        await owner.close();
        await app.stop();
        await competingApp.stop();
        cleanup();
      }
    },
  );

  it('refuses replacement while another host is paused during startup', async () => {
    const { databasePath, directory, cleanup } = createUnifiedLibraryTestDirectory();
    const app = new UnifiedLibraryService(
      databasePath,
      UnifiedLibraryRepositoryClient.openForTesting,
    );
    const entered = createDeferred<void>();
    const resume = createDeferred<void>();
    const opening = openUnifiedLibraryRepository(databasePath, {}, (filePath) => {
      const client = UnifiedLibraryRepositoryClient.openInline(filePath);
      void client.runForTesting(async () => {
        entered.resolve();
        await resume.promise;
      });
      return client;
    });
    try {
      await entered.promise;
      expect(await app.createFreshRecoveryDatabase()).toMatchObject({ ok: false });
      expect(app.getSnapshot()).toMatchObject({ failure: { kind: 'lock' } });
      expect(fs.readdirSync(directory).some((name) => name.includes('.failed-'))).toBe(false);
    } finally {
      resume.resolve();
      await opening.then(({ client }) => client.close());
      await app.stop();
      cleanup();
    }
  });

  it('restores every original file when opening the replacement fails', async () => {
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-recovery-retry-'));
    const target = path.join(directory, 'library.sqlite');
    const backup = path.join(directory, 'backup.sqlite');
    const service = new UnifiedLibraryService(target, () => {
      throw new Error('Injected open failure');
    });
    try {
      UnifiedLibraryRepository.open(backup).close();
      for (const suffix of ['', '-wal', '-shm'])
        fs.writeFileSync(target + suffix, 'original' + suffix);
      expect(await service.restoreRecoveryBackup(backup)).toMatchObject({ ok: false });
      for (const suffix of ['', '-wal', '-shm'])
        expect(fs.readFileSync(target + suffix, 'utf8')).toBe('original' + suffix);
    } finally {
      await service.stop();
      fs.rmSync(directory, { recursive: true, force: true });
    }
  });
});
