import { describe, expect, it, vi } from 'vite-plus/test';
import { DatabaseSync } from 'node:sqlite';
import {
  classifyLibraryPayload,
  parseLegacyLibraryDocument,
  parseRawXmlDocument,
  readResourceXml,
  stableTextHash,
} from '@blue/data';
import { UnifiedLibraryRepository, type RepositoryItemPayloadInput } from './repository';
import { readUnifiedLibraryPragmas } from './schema';
import { createUnifiedLibraryTestDirectory } from './test-helpers';

const ITEM_PAYLOAD = {
  embeddedName: 'Pad',
  objectType: 'blue.orchestra.GenericInstrument',
  supportStatus: 'supported' as const,
  supportReasonCode: null,
  supportMessage: null,
  payloadXml: '<instrument type="blue.orchestra.GenericInstrument"><name>Pad</name></instrument>',
  rawHash: 'raw-pad',
  canonicalContentHash: 'canonical-pad',
  serializerRevision: '1',
  preview: { description: { state: 'unavailable', reason: 'not provided' } },
  dependencies: { unresolved: [] },
  metadataRevision: 1,
};

const LEGACY_SOUND =
  '<soundObject type="blue.soundObject.Sound"><name>Old Sound</name><instrumentText>out 0.1</instrumentText></soundObject>';
const LEGACY_BUILDER =
  '<soundObject type="ObjectBuilder"><name>Old Builder</name><code>  preserved score  </code></soundObject>';
const LEGACY_CONTAINER = `<soundObject type="blue.soundObject.PolyObject"><name>Container</name><soundLayer name="Layer">${LEGACY_SOUND.replace('blue.soundObject.Sound', 'blue.soundObject.S&#111;und')}</soundLayer></soundObject>`;

function insertVersionOneItem(
  repository: UnifiedLibraryRepository,
  parentId: string,
  type: string,
  payloadXml: string,
) {
  const payload: RepositoryItemPayloadInput = {
    ...ITEM_PAYLOAD,
    embeddedName: 'Original embedded name',
    objectType: type,
    payloadXml,
    rawHash: stableTextHash(payloadXml),
    canonicalContentHash: stableTextHash(payloadXml),
    preview: { objectType: { state: 'available', value: type } },
  };
  const node = repository.createItem({
    libraryType: 'soundObject',
    parentId,
    displayName: type,
    payload,
  });
  return { node, payload };
}

function writeAfterFirstRows(sqlFragment: string, write: () => void): void {
  const prepare = DatabaseSync.prototype.prepare;
  vi.spyOn(DatabaseSync.prototype, 'prepare').mockImplementation(function (
    this: DatabaseSync,
    sql,
  ) {
    const statement = prepare.call(this, sql);
    if (sql.includes(sqlFragment)) {
      const all = statement.all.bind(statement);
      vi.spyOn(statement, 'all').mockImplementationOnce((...args) => {
        const rows = all(...args);
        write();
        return rows;
      });
    }
    return statement;
  });
}

describe('Unified Library version 1 upgrade', () => {
  it('refreshes Machine metadata and nested hashes once, preserving the XML and node identities', () => {
    const directory = createUnifiedLibraryTestDirectory();
    try {
      const initial = UnifiedLibraryRepository.open(directory.databasePath);
      const root = initial.getRoot('soundObject');
      const folder = initial.createFolder({
        libraryType: 'soundObject',
        parentId: root.id,
        displayName: 'Sounds',
      });
      const sound = insertVersionOneItem(initial, root.id, 'blue.soundObject.Sound', LEGACY_SOUND);
      const builder = insertVersionOneItem(initial, folder.id, 'ObjectBuilder', LEGACY_BUILDER);
      const container = insertVersionOneItem(
        initial,
        folder.id,
        'blue.soundObject.PolyObject',
        LEGACY_CONTAINER,
      );
      const unrelated = insertVersionOneItem(
        initial,
        root.id,
        'blue.soundObject.GenericScore',
        '<soundObject type="blue.soundObject.GenericScore"><name>Sound</name></soundObject>',
      );
      const invalid = insertVersionOneItem(
        initial,
        root.id,
        'Sound',
        '<soundObject type="Sound"><unknown/></soundObject>',
      );
      const revision = initial.getContentRevision();
      initial.close();

      const versionOne = new DatabaseSync(directory.databasePath);
      versionOne.exec('PRAGMA user_version = 1');
      versionOne.close();

      const upgraded = UnifiedLibraryRepository.open(directory.databasePath);
      for (const item of [sound, builder, container]) {
        const { node, payload } = item;
        const classified = classifyLibraryPayload(
          'soundObject',
          parseRawXmlDocument(payload.payloadXml).root,
        );
        expect(classified.supportStatus).toBe('supported');
        expect(upgraded.getNode(node.id)).toEqual(node);
        expect(upgraded.getItemPayload(node.id)).toMatchObject({
          ...payload,
          objectType: classified.objectType,
          canonicalContentHash: classified.canonicalContentHash,
          metadataRevision: 2,
          preview: classified.preview,
        });
        expect(upgraded.getItemPayload(node.id).canonicalContentHash).not.toBe(
          payload.canonicalContentHash,
        );
      }
      for (const { node, payload } of [unrelated, invalid]) {
        expect(upgraded.getItemPayload(node.id)).toEqual({ nodeId: node.id, ...payload });
      }
      expect(upgraded.getItemSummary(sound.node.id).objectType).toBe('blue.soundObject.Machine');
      expect(upgraded.getItemSummary(builder.node.id).objectType).toBe('blue.soundObject.Machine');
      expect(upgraded.getItemSummary(container.node.id).objectType).toBe(
        'blue.soundObject.PolyObject',
      );
      for (const [item, mode] of [
        [sound, 'AUDIO'],
        [builder, 'SCORE'],
      ] as const) {
        const report = readResourceXml(
          'soundObject',
          upgraded.getItemPayload(item.node.id).payloadXml,
          {
            kind: 'library',
            label: item.node.displayName,
          },
        );
        expect(
          report.ok && report.value.saveAsXML().getElement('outputMode')?.getTextString(),
        ).toBe(mode);
      }
      expect(upgraded.getContentRevision()).toBe(revision + 1);
      upgraded.close();

      const reopened = UnifiedLibraryRepository.open(directory.databasePath);
      expect(reopened.getContentRevision()).toBe(revision + 1);
      expect(reopened.getItemPayload(sound.node.id).metadataRevision).toBe(2);
      const plan = parseLegacyLibraryDocument(
        `<soundObjectLibrary><category categoryName="SoundObjects">${LEGACY_SOUND}</category></soundObjectLibrary>`,
      );
      reopened.startImportBatch({
        id: 'repeat',
        mode: 'manualXmlFiles',
        sourceCount: 1,
        startedAt: 'now',
      });
      expect(
        reopened.importLegacyDocument({
          batchId: 'repeat',
          sourceId: 'repeat-source',
          sourcePath: directory.databasePath,
          sourceKind: 'selectedFile',
          plan,
          conflictPolicy: 'merge',
        }).exactDuplicateCount,
      ).toBe(1);
      reopened.close();
    } finally {
      directory.cleanup();
    }
  });

  it('rolls back metadata and the database version if the upgrade fails, then retries', () => {
    const directory = createUnifiedLibraryTestDirectory();
    try {
      const initial = UnifiedLibraryRepository.open(directory.databasePath);
      const item = insertVersionOneItem(
        initial,
        initial.getRoot('soundObject').id,
        'Sound',
        LEGACY_SOUND,
      );
      initial.close();

      const database = new DatabaseSync(directory.databasePath);
      try {
        database.exec(`
          PRAGMA user_version = 1;
          CREATE TRIGGER deny_revision BEFORE UPDATE ON library_store_state
          BEGIN
            SELECT RAISE(ABORT, 'injected migration failure');
          END;
        `);
        expect(() => UnifiedLibraryRepository.open(directory.databasePath)).toThrow(
          'injected migration failure',
        );
        expect(readUnifiedLibraryPragmas(database).userVersion).toBe(1);
        expect(
          database
            .prepare(
              'SELECT object_type, canonical_content_hash, metadata_revision FROM library_item_payloads WHERE node_id = ?',
            )
            .get(item.node.id),
        ).toEqual({
          object_type: item.payload.objectType,
          canonical_content_hash: item.payload.canonicalContentHash,
          metadata_revision: 1,
        });
        database.exec('DROP TRIGGER deny_revision');
        const retried = UnifiedLibraryRepository.open(directory.databasePath);
        expect(retried.getItemPayload(item.node.id).objectType).toBe('blue.soundObject.Machine');
        expect(readUnifiedLibraryPragmas(database).userVersion).toBe(2);
        retried.close();
      } finally {
        database.close();
      }
    } finally {
      directory.cleanup();
    }
  });
});

describe('UnifiedLibraryRepository foundation', () => {
  it('reads item counts and content revision at the same commit', () => {
    const directory = createUnifiedLibraryTestDirectory();
    const reader = UnifiedLibraryRepository.open(directory.databasePath);
    const writer = UnifiedLibraryRepository.open(directory.databasePath);
    try {
      const root = reader.getRoot('instrument');
      const revision = reader.getContentRevision();
      writeAfterFirstRows('GROUP BY library_type', () => {
        writer.createItem({
          libraryType: 'instrument',
          parentId: root.id,
          displayName: 'Pad',
          payload: ITEM_PAYLOAD,
        });
      });

      expect(reader.getSnapshot()).toMatchObject({
        contentRevision: revision,
        itemCounts: { instrument: 0 },
      });
      expect(reader.getSnapshot()).toMatchObject({
        contentRevision: revision + 1,
        itemCounts: { instrument: 1 },
      });
    } finally {
      vi.restoreAllMocks();
      reader.close();
      writer.close();
      directory.cleanup();
    }
  });

  it('reads search results, total and breadcrumbs at the same commit', () => {
    const directory = createUnifiedLibraryTestDirectory();
    const reader = UnifiedLibraryRepository.open(directory.databasePath);
    const writer = UnifiedLibraryRepository.open(directory.databasePath);
    try {
      const root = writer.getRoot('instrument');
      const folder = writer.createFolder({
        libraryType: 'instrument',
        parentId: root.id,
        displayName: 'Before',
      });
      writer.createItem({
        libraryType: 'instrument',
        parentId: folder.id,
        displayName: 'Pad One',
        payload: ITEM_PAYLOAD,
      });
      writeAfterFirstRows('ORDER BY nodes.library_type, nodes.search_name, nodes.id', () => {
        writer.renameNode(folder.id, folder.revision, 'After');
        writer.createItem({
          libraryType: 'instrument',
          parentId: folder.id,
          displayName: 'Pad Two',
          payload: ITEM_PAYLOAD,
        });
      });

      expect(reader.searchItems('Pad', 'instrument', 0, 1)).toMatchObject({
        items: [{ breadcrumb: [root.displayName, 'Before', 'Pad One'] }],
        total: 1,
        hasMore: false,
      });
      expect(reader.searchItems('Pad', 'instrument', 0, 1)).toMatchObject({
        items: [{ breadcrumb: [root.displayName, 'After', 'Pad One'] }],
        total: 2,
        hasMore: true,
      });
    } finally {
      vi.restoreAllMocks();
      reader.close();
      writer.close();
      directory.cleanup();
    }
  });

  it('uses three cached queries per search page and preserves nested breadcrumbs', () => {
    const repository = UnifiedLibraryRepository.open(':memory:');
    const root = repository.getRoot('instrument');
    const folder = repository.createFolder({
      libraryType: 'instrument',
      parentId: root.id,
      displayName: 'Folder',
    });
    const nested = repository.createFolder({
      libraryType: 'instrument',
      parentId: folder.id,
      displayName: 'Nested',
    });
    for (let i = 0; i < 25; i++)
      repository.createItem({
        libraryType: 'instrument',
        parentId: nested.id,
        displayName: `Pad ${String(i).padStart(2, '0')}`,
        payload: ITEM_PAYLOAD,
      });
    let executed = 0;
    const original = DatabaseSync.prototype.prepare;
    const prepare = vi.spyOn(DatabaseSync.prototype, 'prepare').mockImplementation(function (
      this: DatabaseSync,
      sql,
    ) {
      const statement = original.call(this, sql);
      const all = statement.all.bind(statement);
      const get = statement.get.bind(statement);
      vi.spyOn(statement, 'all').mockImplementation((...args) => {
        executed++;
        return all(...args);
      });
      vi.spyOn(statement, 'get').mockImplementation((...args) => {
        executed++;
        return get(...args);
      });
      return statement;
    });
    try {
      const first = repository.searchItems('Pad', 'instrument', 0, 20);
      expect(first.items).toHaveLength(20);
      expect(first.hasMore).toBe(true);
      expect(first.total).toBe(25);
      expect(first.items.map((item) => item.breadcrumb)).toEqual(
        first.items.map((item) => [root.displayName, 'Folder', 'Nested', item.node.displayName]),
      );
      expect(executed).toBe(3);
      const prepared = prepare.mock.calls.length;
      executed = 0;
      const second = repository.searchItems('Pad', 'instrument', 20, 20);
      expect(second.items).toHaveLength(5);
      expect(second.hasMore).toBe(false);
      expect(executed).toBe(3);
      expect(prepare).toHaveBeenCalledTimes(prepared);
    } finally {
      repository.close();
      vi.restoreAllMocks();
    }
  });
  it('retains stable UUID identity across rename while duplicate gets a new identity', () => {
    const repository = UnifiedLibraryRepository.open(':memory:');
    try {
      const root = repository.getRoot('instrument');
      const item = repository.createItem({
        libraryType: 'instrument',
        parentId: root.id,
        displayName: 'Pad',
        payload: ITEM_PAYLOAD,
      });
      const renamed = repository.renameNode(item.id, item.revision, 'Warm Pad');
      const duplicate = repository.duplicateNode(renamed.id, renamed.revision);

      expect(renamed.id).toBe(item.id);
      expect(duplicate.id).not.toBe(item.id);
      expect(duplicate.displayName).toBe('Warm Pad');
    } finally {
      repository.close();
    }
  });

  it('retains node identities through 50 reopen, rename, move, and edit cycles', () => {
    const directory = createUnifiedLibraryTestDirectory('blue-library-identity-cycles-');
    let itemId = '';
    let firstFolderId = '';
    let secondFolderId = '';
    try {
      const initial = UnifiedLibraryRepository.open(directory.databasePath);
      const root = initial.getRoot('instrument');
      const firstFolder = initial.createFolder({
        libraryType: 'instrument',
        parentId: root.id,
        displayName: 'First',
      });
      const secondFolder = initial.createFolder({
        libraryType: 'instrument',
        parentId: root.id,
        displayName: 'Second',
      });
      const item = initial.createItem({
        libraryType: 'instrument',
        parentId: firstFolder.id,
        displayName: 'Pad 0',
        payload: ITEM_PAYLOAD,
      });
      itemId = item.id;
      firstFolderId = firstFolder.id;
      secondFolderId = secondFolder.id;
      initial.close();

      for (let cycle = 0; cycle < 50; cycle += 1) {
        const repository = UnifiedLibraryRepository.open(directory.databasePath);
        const rootId = repository.getRoot('instrument').id;
        expect(repository.getNode(firstFolderId)).toMatchObject({
          id: firstFolderId,
          parentId: rootId,
        });
        expect(repository.getNode(secondFolderId)).toMatchObject({
          id: secondFolderId,
          parentId: rootId,
        });

        const current = repository.getNode(itemId);
        const renamed = repository.renameNode(itemId, current.revision, `Pad ${cycle + 1}`);
        const destinationId = cycle % 2 === 0 ? secondFolderId : firstFolderId;
        const moved = repository.moveNode(itemId, renamed.revision, destinationId, 0);
        const edited = repository.updateItem(itemId, moved.revision, moved.displayName, {
          ...ITEM_PAYLOAD,
          embeddedName: moved.displayName,
          payloadXml: `<instrument type="blue.orchestra.GenericInstrument"><name>${moved.displayName}</name></instrument>`,
          rawHash: `raw-pad-${cycle}`,
          canonicalContentHash: `canonical-pad-${cycle}`,
        });
        expect(edited).toMatchObject({ id: itemId, parentId: destinationId });
        repository.close();
      }

      const finalRepository = UnifiedLibraryRepository.open(directory.databasePath);
      const finalItem = finalRepository.getNode(itemId);
      const duplicate = finalRepository.duplicateNode(finalItem.id, finalItem.revision);
      expect(duplicate.id).not.toBe(itemId);
      expect(finalRepository.getNode(itemId).id).toBe(itemId);
      finalRepository.close();
    } finally {
      directory.cleanup();
    }
  }, 20_000);

  it('keeps payloads lazy and rejects stale revisions atomically', () => {
    const repository = UnifiedLibraryRepository.open(':memory:');
    try {
      const root = repository.getRoot('instrument');
      const item = repository.createItem({
        libraryType: 'instrument',
        parentId: root.id,
        displayName: 'Pad',
        payload: ITEM_PAYLOAD,
      });

      const listed = repository.listChildren(root.id);
      expect(listed[0]).not.toHaveProperty('payloadXml');
      expect(repository.getItemPayload(item.id).payloadXml).toBe(ITEM_PAYLOAD.payloadXml);
      expect(() => repository.renameNode(item.id, item.revision + 1, 'Wrong')).toThrow(
        /stale revision/i,
      );
      expect(repository.getNode(item.id).displayName).toBe('Pad');
    } finally {
      repository.close();
    }
  });

  it('atomically promotes unchanged Java-qualified built-ins when support becomes available', () => {
    const directory = createUnifiedLibraryTestDirectory('blue-library-reclassify-');
    const payloadXml =
      '<soundObject type="blue.soundObject.Sound"><name>Playable Sound</name><instrument type="blue.orchestra.BlueSynthBuilder"><name>Embedded</name><graphicInterface/><parameterList/><opcodeList/></instrument></soundObject>';
    const classified = classifyLibraryPayload('soundObject', parseRawXmlDocument(payloadXml).root);
    expect(classified).toMatchObject({
      supportStatus: 'supported',
      rawHash: stableTextHash(payloadXml),
    });
    try {
      const initial = UnifiedLibraryRepository.open(directory.databasePath);
      const root = initial.getRoot('soundObject');
      const item = initial.createItem({
        libraryType: 'soundObject',
        parentId: root.id,
        displayName: 'Playable Sound',
        payload: {
          embeddedName: 'Playable Sound',
          objectType: 'blue.soundObject.Sound',
          supportStatus: 'unsupported',
          supportReasonCode: 'unknown-type',
          supportMessage: 'Unsupported before upgrade',
          payloadXml,
          rawHash: stableTextHash(payloadXml),
          canonicalContentHash: stableTextHash(payloadXml),
          serializerRevision: null,
          preview: {},
          dependencies: {},
          metadataRevision: 1,
        },
      });
      initial.close();

      const other = new DatabaseSync(directory.databasePath);
      try {
        other.exec(`
          CREATE TRIGGER reject_reclassification BEFORE UPDATE ON library_nodes
          BEGIN
            SELECT RAISE(ABORT, 'Injected node write failure');
          END;
        `);
        expect(() => UnifiedLibraryRepository.open(directory.databasePath)).toThrow(
          'Injected node write failure',
        );
        expect(
          other
            .prepare(
              'SELECT support_status, metadata_revision FROM library_item_payloads WHERE node_id = ?',
            )
            .get(item.id),
        ).toEqual({ support_status: 'unsupported', metadata_revision: 1 });
        other.exec('DROP TRIGGER reject_reclassification');
      } finally {
        other.close();
      }

      expect(classified.canonicalContentHash).not.toBe(classified.rawHash);
      const upgraded = UnifiedLibraryRepository.open(directory.databasePath);
      expect(upgraded.getItemPayload(item.id)).toMatchObject({
        supportStatus: 'supported',
        supportReasonCode: null,
        supportMessage: null,
        payloadXml,
        canonicalContentHash: classified.canonicalContentHash,
        metadataRevision: 2,
      });
      expect(upgraded.getNode(item.id).revision).toBe(item.revision + 1);
      upgraded.close();
    } finally {
      directory.cleanup();
    }
  }, 20_000);
});
