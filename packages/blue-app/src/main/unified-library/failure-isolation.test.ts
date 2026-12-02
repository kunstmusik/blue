import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import { BlueData, BlueSynthBuilder, GenericScore } from '@blue/data';
import { describe, expect, it, vi } from 'vite-plus/test';
import { UnifiedLibraryProjectAdapter } from './project-adapter';
import { UnifiedLibraryService } from './service';

describe('library failure isolation', () => {
  it('rejects an invalid Machine before project commit and preserves its source file', () => {
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-machine-import-'));
    const sourcePath = path.join(directory, 'machine.xml');
    const invalid = `<soundObject type="blue.soundObject.Machine">
      <outputMode>AUDIO</outputMode><outputMode>SCORE</outputMode>
      ${new BlueSynthBuilder().saveAsXML().toXml()}
      <scoreGeneration mode="SCRIPT" languageType="PYTHON"><code/><noteText/><commandLine/></scoreGeneration>
      <comment/>
    </soundObject>`;
    fs.writeFileSync(sourcePath, invalid, 'utf8');
    try {
      const data = new BlueData();
      const existing = new GenericScore();
      existing.setName('Existing shared object');
      data.getSoundObjectLibrary().addObject(existing);
      const before = data.saveToString();
      const commit = vi.fn(() => 5);
      const adapter = new UnifiedLibraryProjectAdapter(() => ({
        data,
        sessionId: 11,
        revision: 4,
        commit,
      }));
      expect(() =>
        adapter.applyInsertion({
          key: { scope: 'user', libraryType: 'soundObject', nodeId: 'cached-machine' },
          payloadXml: fs.readFileSync(sourcePath, 'utf8'),
          target: {
            libraryType: 'soundObject',
            projectSessionId: 11,
            label: 'Project soundObject',
            valid: true,
            targetRevision: '4',
          },
          mode: 'independent',
        }),
      ).toThrow(/outputMode/);
      expect(commit).not.toHaveBeenCalled();
      expect(data.saveToString()).toBe(before);
      expect(data.getSoundObjectLibrary().getObject(0)).toBe(existing);
      expect(fs.readFileSync(sourcePath, 'utf8')).toBe(invalid);
    } finally {
      fs.rmSync(directory, { recursive: true, force: true });
    }
  });

  it('keeps project-change coordination callable when the library store cannot open', async () => {
    const service = new UnifiedLibraryService('/unused', () => {
      throw new Error('database disk image is malformed');
    });
    expect((await service.start()).phase).toBe('readOnlyFailure');
    expect(() => service.publishProjectChanged()).not.toThrow();
    expect(service.getSnapshot()).toMatchObject({ phase: 'readOnlyFailure', writable: false });
  });
});
