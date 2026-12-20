import { randomUUID } from 'node:crypto';
import {
  closeSync,
  constants,
  fstatSync,
  lstatSync,
  openSync,
  readSync,
  realpathSync,
  type BigIntStats,
} from 'node:fs';
import { basename, dirname, isAbsolute, join, relative, resolve, sep } from 'node:path';
import {
  UnifiedLibraryImportExportService,
  type LibraryExportPreflight,
} from '../../packages/blue-app/src/main/unified-library/import-export-service';
import type { UnifiedLibraryRepositoryClient } from '../../packages/blue-app/src/main/unified-library/repository-client';
import type { LibraryType } from '../../packages/blue-app/src/shared/unified-library';

export interface ProfilePaths {
  readonly databasePath: string;
  readonly legacyConfigurationDirectory: string;
  readonly migrationStatePath: string;
}

type ExportDestination = {
  readonly scope: LibraryType | 'all';
  readonly path: string;
};

type ReviewedExport = {
  readonly previewToken: string;
  readonly contentRevision: number;
  readonly destination: ExportDestination;
  readonly preflight: LibraryExportPreflight;
  readonly targets: TargetState[];
};

type TargetState = {
  readonly resolved: string;
  readonly fingerprint: string | null;
};

export function absolutePath(value: unknown): string {
  if (typeof value !== 'string' || !isAbsolute(value) || value.includes('\0')) {
    throw new Error('Expected an absolute library path.');
  }
  return resolve(value);
}

export function pathStat(path: string): BigIntStats | null {
  try {
    return lstatSync(path, { bigint: true });
  } catch (error) {
    if (error instanceof Error && 'code' in error && error.code === 'ENOENT') return null;
    throw error;
  }
}

function inspectTarget(path: string): TargetState {
  const stat = pathStat(path);
  if (stat && !stat.isFile()) throw new Error('A library export requires a regular file path.');
  const resolved = join(realpathSync(dirname(path)), basename(path));
  return {
    resolved,
    fingerprint: stat
      ? [stat.dev, stat.ino, stat.size, stat.mtimeNs, stat.ctimeNs].join('/')
      : null,
  };
}

function comparable(path: string) {
  return process.platform === 'win32' || process.platform === 'darwin'
    ? path.toLocaleLowerCase('en-US')
    : path;
}

function existingPath(path: string): string {
  const stat = pathStat(path);
  if (stat) return realpathSync(path);
  const parent = dirname(path);
  if (parent === path) return path;
  return join(existingPath(parent), basename(path));
}

function databaseCompanions(path: string): string[] {
  return [path, path + '-wal', path + '-shm', path + '-journal'];
}

const sqliteHeader = Buffer.from('SQLite format 3\0', 'ascii');

function assertNotSqlite(path: string): void {
  const fd = openSync(
    path,
    constants.O_RDONLY | (constants.O_NOFOLLOW ?? 0) | constants.O_NONBLOCK,
  );
  try {
    if (!fstatSync(fd).isFile()) throw new Error('A library export requires a regular file path.');
    const header = Buffer.alloc(sqliteHeader.length);
    if (
      readSync(fd, header, 0, header.length, 0) === header.length &&
      header.equals(sqliteHeader)
    ) {
      throw new Error('Library exports cannot replace a SQLite database.');
    }
  } finally {
    closeSync(fd);
  }
}

export function exportTarget(path: string, profile: ProfilePaths): TargetState {
  const target = inspectTarget(path);
  const resolved = comparable(target.resolved);
  const legacy = comparable(existingPath(profile.legacyConfigurationDirectory));
  const legacyRelative = relative(legacy, resolved);
  const database = existingPath(profile.databasePath);
  const state = existingPath(profile.migrationStatePath);
  const profileDirectory = dirname(database);
  const codeDatabase = join(profileDirectory, 'blue_code_repository.sqlite');
  const codeMigration = join(profileDirectory, 'blue-code-repository-state.json');
  const settings = join(profileDirectory, 'program-settings.json');
  const protectedPaths = [
    ...databaseCompanions(database),
    ...databaseCompanions(database + '.lease.sqlite'),
    ...databaseCompanions(database + '.startup.sqlite'),
    state,
    state + '.tmp',
    ...databaseCompanions(codeDatabase),
    ...databaseCompanions(codeDatabase + '.lease.sqlite'),
    ...databaseCompanions(codeDatabase + '.startup.sqlite'),
    codeMigration,
    codeMigration + '.tmp',
    settings,
    settings + '.tmp',
  ];
  if (
    (legacyRelative !== '..' &&
      !legacyRelative.startsWith('..' + sep) &&
      !isAbsolute(legacyRelative)) ||
    protectedPaths.some((file) => comparable(file) === resolved) ||
    resolved.startsWith(comparable(database + '.failed-')) ||
    resolved.startsWith(comparable(database + '.restore-'))
  ) {
    throw new Error('Library exports cannot replace managed profile files.');
  }

  const destinationStat = pathStat(path);
  if (destinationStat) {
    if (destinationStat.nlink > 1n) {
      throw new Error('Library exports cannot replace a multiply linked path.');
    }
    assertNotSqlite(path);
  }
  return target;
}

export class Exchange {
  private readonly service: UnifiedLibraryImportExportService;
  private importReview: { previewToken: string; contentRevision: number } | undefined;
  private exportReview: ReviewedExport | undefined;

  constructor(
    private readonly repository: UnifiedLibraryRepositoryClient,
    private readonly profile: ProfilePaths,
  ) {
    this.service = new UnifiedLibraryImportExportService(repository);
  }

  dispose(): void {
    this.service.dispose();
  }

  private async contentRevision(): Promise<number> {
    return (await this.repository.getSnapshot()).contentRevision;
  }

  private async requireRevision(revision: number): Promise<void> {
    if ((await this.contentRevision()) !== revision)
      throw new Error('Stale library content revision.');
  }

  async previewImport(paths: readonly string[]) {
    if (this.importReview) this.service.discardManualPreview(this.importReview.previewToken);
    this.importReview = undefined;
    if (!paths.length) throw new Error('Choose at least one library source.');
    for (const path of paths) {
      if (!pathStat(path)?.isFile())
        throw new Error('Library imports require regular source files.');
    }
    const contentRevision = await this.contentRevision();
    const preview = await this.service.previewManualImport(paths);
    try {
      await this.requireRevision(contentRevision);
    } catch (error) {
      this.service.discardManualPreview(preview.previewToken);
      throw error;
    }
    this.importReview = { previewToken: preview.previewToken, contentRevision };
    return { ...preview, contentRevision };
  }

  async applyImport(previewToken: string, folderSelections: Record<string, string>) {
    const review = this.importReview;
    if (!review || review.previewToken !== previewToken) throw new Error('Import review expired.');
    this.importReview = undefined;
    try {
      await this.requireRevision(review.contentRevision);
      return await this.service.executeManualImport(
        previewToken,
        folderSelections,
        review.contentRevision,
      );
    } finally {
      this.service.discardManualPreview(previewToken);
    }
  }

  async previewExport(destination: ExportDestination) {
    this.exportReview = undefined;
    const contentRevision = await this.contentRevision();
    let preflight: LibraryExportPreflight | undefined;
    let targets: TargetState[] = [];
    await this.export(destination, async (candidate) => {
      await this.requireRevision(contentRevision);
      targets = candidate.outputs.map(({ targetPath }) => exportTarget(targetPath, this.profile));
      preflight = candidate;
      return false;
    });
    if (!preflight) throw new Error('Export review did not produce a destination.');
    const previewToken = randomUUID();
    this.exportReview = { previewToken, contentRevision, destination, preflight, targets };
    return { previewToken, contentRevision, ...preflight };
  }

  async applyExport(previewToken: string): Promise<null> {
    const review = this.exportReview;
    if (!review || review.previewToken !== previewToken) throw new Error('Export review expired.');
    this.exportReview = undefined;
    const verifyTargets = () => {
      for (const [index, output] of review.preflight.outputs.entries()) {
        const expected = review.targets[index]!;
        const actual = exportTarget(output.targetPath, this.profile);
        if (actual.resolved !== expected.resolved || actual.fingerprint !== expected.fingerprint)
          throw new Error('The export destination changed after review.');
      }
    };
    await this.requireRevision(review.contentRevision);
    const exported = await this.export(
      review.destination,
      async (candidate) => {
        await this.requireRevision(review.contentRevision);
        if (JSON.stringify(candidate.outputs) !== JSON.stringify(review.preflight.outputs))
          throw new Error('The export contents or destinations changed after review.');
        verifyTargets();
        return true;
      },
      verifyTargets,
    );
    if (!exported) throw new Error('Library export did not complete.');
    return null;
  }

  private export(
    destination: ExportDestination,
    approve: (candidate: LibraryExportPreflight) => Promise<boolean>,
    validateDestinations?: () => void,
  ): Promise<boolean> {
    const { scope, path } = destination;
    return scope === 'all'
      ? this.service.exportAll(path, approve, validateDestinations)
      : this.service.exportCurrent(scope, path, approve, validateDestinations);
  }
}
