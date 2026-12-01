import { describe, expect, it, vi } from 'vite-plus/test';
import {
  AudioClip,
  BlueData,
  GenericScore,
  Instance,
  Machine,
  PolyObject,
  TimeDuration,
  TimePosition,
  TrackLayerGroup,
} from '@blue/data';
import { auditionSelectedScoreObjects } from './audition-score-objects';
import { createLibraryScorePreview } from './library-score-preview';
import { testScoreObject } from './score-object-test';

function fixture(): { data: BlueData; selected: GenericScore } {
  const data = new BlueData();
  data.getScore().length = 0;
  const group = new PolyObject(true);
  const layer = group.newLayerAt(0);
  const selected = new GenericScore();
  selected.setStartTime(TimePosition.beats(1));
  selected.setSubjectiveDuration(TimeDuration.beats(1));
  layer.push(selected);
  data.getScore().push(group);
  return { data, selected };
}

describe('auditionSelectedScoreObjects', () => {
  it('previews the library draft in a detached project without targeting the active timeline', async () => {
    const { data, selected } = fixture();
    selected.setScoreText('i7 0 1');
    const machine = new Machine();
    machine.getBlueSynthBuilder().setInstrumentText('aPreview init 0\nouts aPreview, aPreview');
    const before = data.saveToString();
    const preview = createLibraryScorePreview(data, machine.saveAsXML().toXml());
    expect(preview.data).not.toBe(data);
    expect(preview.data.toCSD()).toContain('aPreview');
    expect(preview.data.toCSD()).not.toContain('i7 0 1');
    expect((await testScoreObject(preview.data, { target: preview.target })).ok).toBe(true);
    expect(data.saveToString()).toBe(before);
  });

  it('isolates a cancelled Machine audition from its shared canonical definition', async () => {
    const data = new BlueData();
    const layer = (data.getScore()[0] as PolyObject)[0];
    const machine = new Machine();
    machine.setName('Shared sound');
    machine.getBlueSynthBuilder().setInstrumentText('aPreview init 0\nouts aPreview, aPreview');
    data.getSoundObjectLibrary().addObject(machine);
    const instance = new Instance();
    instance.setSoundObject(machine);
    layer.push(instance);
    const before = data.saveToString();
    const template = machine.getBlueSynthBuilder();
    let preview: BlueData | undefined;
    const startRealtime = vi.fn(async (candidate: BlueData) => {
      preview = candidate;
      const previewInstance = (candidate.getScore()[0] as PolyObject)[0][0] as Instance;
      const previewMachine = previewInstance.getSoundObject() as Machine;
      expect(previewInstance).not.toBe(instance);
      expect(previewMachine).not.toBe(machine);
      expect(candidate.toCSD()).toContain('aPreview');
      previewMachine.getBlueSynthBuilder().setInstrumentText('outs 0, 0');
      return false;
    });

    await expect(
      auditionSelectedScoreObjects(data, [instance], {
        isRenderOperationActive: false,
        isRealtimePlaying: () => false,
        stopRealtime: vi.fn(),
        startRealtime,
      }),
    ).resolves.toBe(false);
    expect(startRealtime).toHaveBeenCalledOnce();
    expect(preview).not.toBe(data);
    expect(instance.getSoundObject()).toBe(machine);
    expect(machine.getBlueSynthBuilder()).toBe(template);
    expect(template.getInstrumentText()).toBe('aPreview init 0\nouts aPreview, aPreview');
    expect(data.saveToString()).toBe(before);
  });

  it('stops existing realtime playback and starts an isolated copy', async () => {
    const { data, selected } = fixture();
    const stopRealtime = vi.fn().mockResolvedValue(undefined);
    const startRealtime = vi.fn().mockImplementation(async (auditionData: BlueData) => {
      expect(auditionData).not.toBe(data);
      expect(auditionData.getScore()[0]).not.toBe(data.getScore()[0]);
      return true;
    });

    await expect(
      auditionSelectedScoreObjects(data, [selected], {
        isRenderOperationActive: false,
        isRealtimePlaying: () => true,
        stopRealtime,
        startRealtime,
      }),
    ).resolves.toBe(true);

    expect(stopRealtime).toHaveBeenCalledOnce();
    expect(startRealtime).toHaveBeenCalledOnce();
  });

  it('returns the realtime startup result and does not start while disk render is active', async () => {
    const { data, selected } = fixture();
    const startRealtime = vi.fn().mockResolvedValue(false);
    const engine = {
      isRenderOperationActive: false,
      isRealtimePlaying: () => false,
      stopRealtime: vi.fn().mockResolvedValue(undefined),
      startRealtime,
    };

    await expect(auditionSelectedScoreObjects(data, [selected], engine)).resolves.toBe(false);
    expect(startRealtime).toHaveBeenCalledOnce();

    await expect(
      auditionSelectedScoreObjects(data, [selected], {
        ...engine,
        isRenderOperationActive: true,
      }),
    ).resolves.toBe(false);
    expect(startRealtime).toHaveBeenCalledOnce();
  });

  it('rejects empty, duplicate, and non-project selections before engine startup', async () => {
    const { data, selected } = fixture();
    const startRealtime = vi.fn().mockResolvedValue(true);
    const engine = {
      isRenderOperationActive: false,
      isRealtimePlaying: () => false,
      stopRealtime: vi.fn().mockResolvedValue(undefined),
      startRealtime,
    };

    await expect(auditionSelectedScoreObjects(data, [], engine)).resolves.toBe(false);
    await expect(auditionSelectedScoreObjects(data, [selected, selected], engine)).rejects.toThrow(
      'duplicate',
    );
    await expect(auditionSelectedScoreObjects(data, [new GenericScore()], engine)).rejects.toThrow(
      'not part',
    );
    expect(startRealtime).not.toHaveBeenCalled();
  });

  it('hands Track LayerGroup auditions to realtime without changing canonical XML', async () => {
    const data = new BlueData();
    data.getScore().length = 0;
    const group = new TrackLayerGroup();
    const track = group.newLayerAt(0);
    track.setMuted(true);
    track.setSolo(true);
    const selectedScore = new GenericScore();
    selectedScore.setStartTime(TimePosition.beats(1));
    selectedScore.setSubjectiveDuration(TimeDuration.beats(1));
    const selectedClip = new AudioClip();
    selectedClip.setAudioFile('/fixtures/audition.wav');
    selectedClip.setStartTime(TimePosition.beats(3));
    selectedClip.setSubjectiveDuration(TimeDuration.beats(1));
    const unselected = new GenericScore();
    track.push(selectedScore, selectedClip, unselected);
    group.newLayerAt(1);
    data.getScore().push(group);
    const sourceXml = data.saveToString();
    const startRealtime = vi.fn().mockImplementation(async (auditionData: BlueData) => {
      const auditionGroup = auditionData.getScore()[0] as TrackLayerGroup;
      expect(auditionGroup).toHaveLength(1);
      expect(auditionGroup[0]).toHaveLength(2);
      expect(auditionGroup[0]!.isMuted()).toBe(false);
      expect(auditionGroup[0]!.isSolo()).toBe(false);
      return true;
    });

    await expect(
      auditionSelectedScoreObjects(data, [selectedScore, selectedClip], {
        isRenderOperationActive: false,
        isRealtimePlaying: () => false,
        stopRealtime: vi.fn().mockResolvedValue(undefined),
        startRealtime,
      }),
    ).resolves.toBe(true);
    expect(data.saveToString()).toBe(sourceXml);
  });

  it('keeps an audition isolated when the canonical project is replaced after handoff', async () => {
    const { data, selected } = fixture();
    let auditionCopy: BlueData | null = null;

    await expect(
      auditionSelectedScoreObjects(data, [selected], {
        isRenderOperationActive: false,
        isRealtimePlaying: () => false,
        stopRealtime: vi.fn().mockResolvedValue(undefined),
        startRealtime: vi.fn(async (copy: BlueData) => {
          auditionCopy = copy;
          return true;
        }),
      }),
    ).resolves.toBe(true);

    const handedOffXml = auditionCopy!.saveToString();
    data.getScore().length = 0;
    expect(auditionCopy).not.toBe(data);
    expect(auditionCopy!.saveToString()).toBe(handedOffXml);
    expect(data.saveToString()).not.toBe(handedOffXml);
  });
});
