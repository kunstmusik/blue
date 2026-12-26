import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import { describe, expect, it, vi } from 'vite-plus/test';
import { Machine, PolyObject, parseLegacyLibraryDocument } from '@blue/data';
import { UnifiedLibraryRepositoryClient } from './repository-client';
import { UnifiedLibraryImportExportService } from './import-export-service';

describe('legacy export compatibility', () => {
  it.each([
    ['direct', 'AUDIO'],
    ['direct', 'SCORE'],
    ['direct', 'BOTH'],
    ['nested', 'AUDIO'],
    ['nested', 'SCORE'],
    ['nested', 'BOTH'],
  ] as const)(
    'rejects %s %s Machine exports before changing Java library files',
    async (placement, outputMode) => {
      const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-machine-export-'));
      const client = UnifiedLibraryRepositoryClient.openForTesting(':memory:');
      try {
        const machine = new Machine();
        machine.setOutputMode(outputMode);
        machine.setCode('  retained Machine source\n');
        const root = await client.getRoot('soundObject');
        const outer = new PolyObject();
        outer.newLayerAt(0).push(machine);
        const object = placement === 'direct' ? machine : outer;
        await client.createItem({
          libraryType: 'soundObject',
          parentId: root.id,
          displayName: 'Machine item',
          payload: {
            embeddedName: 'Machine item',
            objectType: object.constructor.name,
            supportStatus: 'supported',
            supportReasonCode: null,
            supportMessage: null,
            payloadXml: object.saveAsXML().toXml(),
            rawHash: 'raw',
            canonicalContentHash: 'hash',
            serializerRevision: null,
            preview: {},
            dependencies: { itemOwned: [], unresolvedExternal: [] },
            metadataRevision: 1,
          },
        });
        const service = new UnifiedLibraryImportExportService(client);
        const destination = path.join(directory, 'soundObjectLibrary.xml');
        fs.writeFileSync(destination, 'previous library');
        await expect(service.exportCurrent('soundObject', destination)).rejects.toThrow(
          /Java Blue.*Machine/,
        );
        await expect(service.exportAll(directory)).rejects.toThrow(/Java Blue.*Machine/);
        expect(fs.readFileSync(destination, 'utf8')).toBe('previous library');
        expect(fs.readdirSync(directory)).toEqual(['soundObjectLibrary.xml']);
      } finally {
        await client.close();
        fs.rmSync(directory, { recursive: true, force: true });
      }
    },
  );

  it('restores mixed SoundObject order at each level while browsing folders first', async () => {
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-export-order-'));
    const source = path.join(directory, 'source.xml');
    const output = path.join(directory, 'output.xml');
    const xml = [
      '<soundObjectLibrary><category categoryName="SoundObject Library">',
      '<soundObject type="future.Unknown"><name>First</name></soundObject>',
      '<category categoryName="Z">',
      '<soundObject type="future.Unknown"><name>Inside</name></soundObject>',
      '<category categoryName="Nested"></category></category>',
      '<soundObject type="future.Unknown"><name>Between</name></soundObject>',
      '<category categoryName="A"></category>',
      '<category categoryName="Z"></category>',
      '</category></soundObjectLibrary>',
    ].join('');
    const client = UnifiedLibraryRepositoryClient.openForTesting(':memory:');
    const service = new UnifiedLibraryImportExportService(client);
    try {
      fs.writeFileSync(source, xml);
      const { previewToken } = await service.previewManualImport([source]);
      expect((await service.executeManualImport(previewToken)).status).toBe('completed');
      const root = await client.getRoot('soundObject');
      const rows = await client.listChildren(root.id);
      expect(rows.map((row) => row.displayName)).toEqual(['Z', 'A', 'Z', 'First', 'Between']);
      const again = await service.previewManualImport([source]);
      const conflicts = again.sources[0]!.folderConflicts;
      expect(new Set(conflicts.map((item) => item.conflictId)).size).toBe(2);
      const result = await service.executeManualImport(again.previewToken, {
        [conflicts[0]!.conflictId]: rows[0]!.id,
        [conflicts[1]!.conflictId]: rows[2]!.id,
      });
      expect(result.status).toBe('completed');
      await service.exportCurrent('soundObject', output);
      expect(fs.readFileSync(output, 'utf8')).toBe(xml);
      expect(await client.listChildren(root.id)).toEqual(rows);
    } finally {
      service.dispose();
      await client.close();
      fs.rmSync(directory, { recursive: true, force: true });
    }
  });

  it('exports all four roots and preserves unsupported payload XML exactly', async () => {
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-export-compat-'));
    const sourcePath = path.join(directory, 'soundObjectLibrary.xml');
    const prefix = '<soundObjectLibrary><category categoryName="SoundObject Library">';
    const itemPrefix = '<soundObject type="future.Unknown"><name>Raw</name><!--';
    // Place the first byte of a multibyte character at the end of a stream chunk.
    const filler = 'x'.repeat(65_535 - Buffer.byteLength(prefix + itemPrefix));
    const raw = itemPrefix + filler + '🎵--><plugin><![CDATA[data()]]></plugin></soundObject>';
    fs.writeFileSync(sourcePath, prefix + raw + '</category></soundObjectLibrary>', 'utf8');
    const client = UnifiedLibraryRepositoryClient.openForTesting(':memory:');
    try {
      const service = new UnifiedLibraryImportExportService(client);
      await service.executeManualImport(
        (await service.previewManualImport([sourcePath])).previewToken,
      );
      const output = path.join(directory, 'out');
      await service.exportAll(output);
      const exported = fs.readFileSync(path.join(output, 'soundObjectLibrary.xml'), 'utf8');
      expect(exported).toContain(raw);
      expect(parseLegacyLibraryDocument(exported).itemCount).toBe(1);
      expect(fs.readdirSync(output).sort()).toEqual([
        'effectsLibrary.xml',
        'soundObjectLibrary.xml',
        'udoLibrary.xml',
        'userInstrumentLibrary.xml',
      ]);
    } finally {
      await client.close();
      fs.rmSync(directory, { recursive: true, force: true });
    }
  });

  it('serializes current and all-library exports through one interchange lease', async () => {
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-export-lease-'));
    const client = UnifiedLibraryRepositoryClient.openForTesting(':memory:');
    try {
      const service = new UnifiedLibraryImportExportService(client);
      const current = service.exportCurrent('udo', path.join(directory, 'udoLibrary.xml'));
      await expect(service.exportAll(directory)).rejects.toThrow(/already in progress/i);
      await current;
      expect(
        parseLegacyLibraryDocument(fs.readFileSync(path.join(directory, 'udoLibrary.xml'), 'utf8'))
          .libraryType,
      ).toBe('udo');
    } finally {
      await client.close();
      fs.rmSync(directory, { recursive: true, force: true });
    }
  });

  it('rejects corrupt stored item XML before approval or replacing the file', async () => {
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-export-invalid-'));
    const source = path.join(directory, 'source.xml');
    const destination = path.join(directory, 'soundObjectLibrary.xml');
    fs.writeFileSync(
      source,
      '<soundObjectLibrary><category categoryName="Sounds"><soundObject type="future.Shape"/></category></soundObjectLibrary>',
    );
    fs.writeFileSync(destination, 'original bytes');
    const client = UnifiedLibraryRepositoryClient.openForTesting(':memory:');
    try {
      const service = new UnifiedLibraryImportExportService(client);
      await service.executeManualImport((await service.previewManualImport([source])).previewToken);
      const getPayload = client.getItemPayload.bind(client);
      const read = vi.spyOn(client, 'getItemPayload');
      const approve = vi.fn(async () => true);
      for (const payloadXml of [
        '<soundObject><name></soundObject>',
        '<soundObject/><soundObject/>',
        '<category categoryName="Injected"/>',
        '\uFEFF<soundObject/>',
        '<?xml version="1.0"?><soundObject/>',
        '<soundObject><!-- <!DOCTYPE forbidden> --></soundObject>',
      ]) {
        read.mockImplementationOnce(async (id) => ({ ...(await getPayload(id)), payloadXml }));
        await expect(service.exportCurrent('soundObject', destination, approve)).rejects.toThrow(
          /Cannot export legacy library/,
        );
        expect(fs.readFileSync(destination, 'utf8')).toBe('original bytes');
      }
      expect(approve).not.toHaveBeenCalled();
    } finally {
      await client.close();
      fs.rmSync(directory, { recursive: true, force: true });
    }
  });

  it('reports compatibility and overwrite state before a canceled export changes the destination', async () => {
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-export-preflight-'));
    const targetPath = path.join(directory, 'udoLibrary.xml');
    fs.writeFileSync(targetPath, 'original', 'utf8');
    const client = UnifiedLibraryRepositoryClient.openForTesting(':memory:');
    try {
      const service = new UnifiedLibraryImportExportService(client);
      const exported = await service.exportCurrent('udo', targetPath, async (preflight) => {
        expect(preflight).toEqual({
          outputs: [
            {
              libraryType: 'udo',
              targetPath,
              itemCount: 0,
              unsupportedPreservedCount: 0,
              overwritesExisting: true,
            },
          ],
          unrepresentableCount: 0,
        });
        return false;
      });
      expect(exported).toBe(false);
      expect(fs.readFileSync(targetPath, 'utf8')).toBe('original');
    } finally {
      await client.close();
      fs.rmSync(directory, { recursive: true, force: true });
    }
  });
});
