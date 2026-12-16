import { describe, expect, it, vi } from 'vite-plus/test';
import { prepareClipPlaybackAsync } from './clips/clip-playback';
import { clipFixture } from './clips/clips-test-fixtures';
import { BlueData } from './blue-data';
import { PythonInstrument } from './instruments/python-instrument';
import type { JavaRuntimeClientContract } from './java-runtime';

function createRuntimeClient(): JavaRuntimeClientContract {
  return {
    health: vi.fn(async () => ({ ok: true, result: { version: '0.0.1', methods: [] } })),
    initSession: vi.fn(async () => ({
      ok: true,
      result: { projectSessionId: 1, clojureNamespace: 'user0', dependenciesLoaded: [] },
    })),
    reinitializeClojure: vi.fn(async () => ({ ok: true, result: { clojureNamespace: 'user1' } })),
    evaluateClojure: vi.fn(async () => ({ ok: true, result: { value: '', namespace: 'user0' } })),
    evaluateClojureScoreObject: vi.fn(async () => ({
      ok: true,
      result: { scoreText: '', namespace: 'user0' },
    })),
    jythonImportCheck: vi.fn(async () => ({
      ok: true,
      result: { importedModules: [], libraryPaths: [] },
    })),
    evaluateJythonScript: vi.fn(async () => ({ ok: true, result: { value: '' } })),
    evaluateJythonScoreObject: vi.fn(async () => ({ ok: true, result: { scoreText: '' } })),
    evaluateJythonObjectBuilder: vi.fn(async () => ({ ok: true, result: { scoreText: '' } })),
    evaluateJythonInstrument: vi.fn(async () => ({
      ok: true,
      result: {
        instrumentText: 'aout oscili 32000, 440, 1\nout aout',
      },
    })),
    processJythonNoteList: vi.fn(async () => ({ ok: true, result: { notes: [] } })),
    reinitializeJython: vi.fn(async () => ({ ok: true, result: { libraryPaths: [] } })),
  };
}

describe('BlueData PythonInstrument runtime integration', () => {
  it('includes generated PythonInstrument text and global sections in async CSD output', async () => {
    const data = new BlueData();
    const instrument = new PythonInstrument();
    instrument.setName('PyInstr');
    instrument.setGlobalOrc('gkPy init 1');
    instrument.setGlobalSco('i 2 0 1');
    instrument.setText('instrument = "aout oscili 32000, 440, 1\\nout aout"');
    data.getArrangement().addInstrument(instrument, '7');

    const csd = await data.toCSDAsync(undefined, createRuntimeClient());

    expect(csd).toContain('gkPy init 1');
    expect(csd).toContain('i 2 0 1');
    expect(csd).toContain('instr 7');
    expect(csd).toContain('aout oscili 32000, 440, 1');
    expect(csd).toContain('out aout');
  });

  it('runs the Track instrument generator once and routes later launches to its compiled definition', async () => {
    const { data, group, roll } = clipFixture();
    const instrument = new PythonInstrument();
    instrument.setText('instrument = build_voice()');
    const track = group[0]!;
    track.setInstrument(instrument);
    const scene = data.getClips().addScene();
    const clip = { sceneId: scene.id, clipId: 'py' };
    roll.getNotes()[0]!.initFields(roll.getFieldDefinitions());
    data.getClips().setCell(scene.id, {
      kind: 'clip',
      id: clip.clipId,
      groupId: group.getUniqueId(),
      trackId: track.getUniqueId(),
      item: roll,
      mode: 'loop',
    });
    const client = createRuntimeClient();
    const first = await prepareClipPlaybackAsync(data, [], {}, undefined, client);
    if (!first.eligible) throw new Error(first.reason);
    expect(first.startup.csdText).toContain('aout oscili 32000, 440, 1');
    const second = await prepareClipPlaybackAsync(data, [clip], {}, undefined, client, first);
    if (!second.eligible) throw new Error(second.reason);
    expect(second.clips[0]!.events[0]!.pfields[0]).toBe(1);
    expect(second.startup).toBe(first.startup);
    expect(client.evaluateJythonInstrument).toHaveBeenCalledTimes(1);
  });
});
