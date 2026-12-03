import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { describe, expect, it } from 'vite-plus/test';
import { UnifiedLibraryRepositoryClient } from './repository-client';
import { UnifiedLibraryRepository } from './repository';
import { UnifiedLibraryService } from './service';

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
