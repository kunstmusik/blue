import { afterEach, describe, expect, it, vi } from 'vite-plus/test';
import { BlueData } from '../blue-data';
import { JavaScriptInstrument } from '../instruments/javascript-instrument';
import * as runtime from '../javascript-runtime';
import { GenericScore } from '../sound-objects/generic-score';
import { JavaScriptObject } from '../sound-objects/javascript-object';
import { PolyObject } from '../sound-objects/poly-object';
import { prepareSharedScore, prepareSharedScoreAsync } from './runtime-score';
import { Track } from './track/track';
import { TrackLayerGroup } from './track/track-layer-group';

function project(owner: 'Arrangement' | 'Track') {
  const data = new BlueData();
  data.getMixer().setEnabled(false);
  const instrument = new JavaScriptInstrument();
  instrument.setText('instrument = "aTone oscili 0.1, 440";');
  const root = data.getScore()[0] as PolyObject;
  const notes = new GenericScore();
  notes.setScoreText('i1 0 1');
  if (owner === 'Arrangement') {
    data.getArrangement().addInstrument(instrument, '1');
    root[0]!.push(notes);
  } else {
    const group = new TrackLayerGroup();
    const track = new Track();
    track.setOwnedInstrument(instrument);
    track.push(notes);
    group.push(track);
    data.getScore().push(group);
  }
  return { data, instrument, root };
}

describe('shared JavaScript instruments', () => {
  afterEach(() => vi.restoreAllMocks());

  it.each(['Track', 'Arrangement'] as const)(
    'initializes QuickJS for %s instruments without scripted placements',
    async (owner) => {
      const { data } = project(owner);
      const init = vi.spyOn(runtime, 'initializeJavaScriptRuntime');
      const generate = vi.spyOn(JavaScriptInstrument.prototype, 'generateInstrument');
      const needsSession = {
        eligible: false,
        reason: expect.stringContaining('prepareSharedScoreAsync'),
      };
      expect(prepareSharedScore(data)).toMatchObject(needsSession);
      expect(generate).not.toHaveBeenCalled();
      const prepared = await prepareSharedScoreAsync(data);
      if (!prepared.eligible) throw new Error(prepared.reason);
      expect(init).toHaveBeenCalledOnce();
      expect(prepared.startup.csdText).toContain('aTone oscili 0.1, 440');
      expect(prepared.events).toHaveLength(1);

      // A warm QuickJS runtime still needs a fresh session for a new revision.
      expect(prepareSharedScore(data)).toMatchObject(needsSession);
      const extended = prepareSharedScore(data, { readerExtensionOf: prepared.startup });
      expect(extended).toMatchObject({ eligible: true, events: prepared.events });
      expect(generate).toHaveBeenCalledOnce();
    },
  );

  it('skips disabled instruments and cancels before generating a superseded instrument', async () => {
    const { data, instrument } = project('Track');
    instrument.setEnabled(false);
    const assignment = new JavaScriptInstrument();
    data.getArrangement().addInstrument(assignment, '1');
    data.getArrangement().getArrangement()[0]!.enabled = false;
    const init = vi.spyOn(runtime, 'initializeJavaScriptRuntime');
    const generate = vi.spyOn(JavaScriptInstrument.prototype, 'generateInstrument');
    await prepareSharedScoreAsync(data);
    expect(init).not.toHaveBeenCalled();
    instrument.setEnabled(true);
    expect(await prepareSharedScoreAsync(data, {}, () => false)).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('cancelled'),
    });
    expect(generate).not.toHaveBeenCalled();
  });

  it('shares on-load state and retains each body across Orchestra retries and reader extensions', async () => {
    const { data, instrument, root } = project('Arrangement');
    const setup = new JavaScriptObject();
    setup.setOnLoadProcessable(true);
    setup.setJavaScriptCode('globalThis.hz = 440;');
    root.newLayerAt(1).push(setup);
    root[0]!.setSolo(true);
    instrument.setGlobalSco('i1 0 1');
    instrument.setText('instrument = "aTone oscili 0.1, " + (++hz);');
    const track = new Track();
    track.setInstrument(instrument);
    const group = new TrackLayerGroup();
    group.push(track);
    data.getScore().push(group);
    const generate = vi.spyOn(JavaScriptInstrument.prototype, 'generateInstrument');
    const passes = vi.spyOn(GenericScore.prototype, 'generateForCSD');
    const initial = await prepareSharedScoreAsync(data, { liveOrchestra: { coldSources: true } });
    if (!initial.eligible) throw new Error(initial.reason);
    expect(passes).toHaveBeenCalledTimes(2);
    expect(initial.startup.csdText).toContain('aTone oscili 0.1, 441');
    expect(initial.startup.csdText).toContain('aTone oscili 0.1, 442');
    let installed = initial;
    for (const audioWindowStartBeat of [2, 0]) {
      const extended = await prepareSharedScoreAsync(data, {
        audioWindowStartBeat,
        readerExtensionOf: installed.startup,
      });
      if (!extended.eligible) throw new Error(extended.reason);
      expect(extended.startupDependencySignature).toEqual(initial.startupDependencySignature);
      installed = extended;
    }
    expect(generate).toHaveBeenCalledTimes(2);
    setup.setJavaScriptCode('globalThis.hz = 880;');
    const edited = await prepareSharedScoreAsync(data);
    if (!edited.eligible) throw new Error(edited.reason);
    expect(edited.startup.csdText).toContain('aTone oscili 0.1, 881');
    expect(generate).toHaveBeenCalledTimes(4);
  });
});
