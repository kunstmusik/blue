import { describe, expect, it } from 'vite-plus/test';
import { BlueData } from '../blue-data';
import { Parameter } from '../automation/parameter';
import { BSBFileSelector } from '../instruments/blue-synth-builder/bsb-file-selector';
import { makeLiveMixerFixture } from '../blue-data/live-mixer-test-fixtures';
import { OpcodeDefinition } from '../opcodes/opcode-definition';
import { UDOStyle } from '../opcodes/udo-style';
import { Effect } from './effect';
import {
  compileLiveMixerEffect,
  describeLiveMixerEffect,
  readLiveMixerEffectStringValue,
} from './live-mixer-plan';

describe('interactive mixer identity and binding projection', () => {
  it('wraps reusable leaf bodies and preserves UDO dependencies on the original path', () => {
    const { echo } = makeLiveMixerFixture();
    const gain = new Parameter();
    gain.setName('gain');
    gain.setFixedValue(0.75);
    echo.addParameter(gain);
    echo.setCode('aWetL delay ain1, 0.008\naout1 = aWetL * <gain>\naout2 = ain2 * gkProjectGain');
    const compiled = compileLiveMixerEffect(echo, { beat: 0 });
    const { instrumentDefinition, opcode, numericBindings } = compiled;
    expect(instrumentDefinition).toContain(';@blue-live-mixer-instr-v1\n');
    expect(instrumentDefinition).toContain(
      `;@blue-live-mixer-body\nain1 = gaBlueMixerColdIn1\nain2 = gaBlueMixerColdIn2\n` +
        `aWetL delay ain1, 0.008\naout1 = aWetL * ${numericBindings[0]!.channel}\n` +
        'aout2 = ain2 * gkProjectGain\ngaBlueMixerColdOut1 = aout1\ngaBlueMixerColdOut2 = aout2',
    );
    expect(compiled.definition).toContain(`opcode ${opcode},aa,aa`);
    expect(compiled.definitionKey).toBe(describeLiveMixerEffect(echo));

    echo.setCode('aout1 = ain1 * p4\naout2 = ain2');
    expect(compileLiveMixerEffect(echo, { beat: 0 }).instrumentDefinition).toBeUndefined();
    echo.setCode('aout1,aout2 Color ain1,ain2');
    expect(compileLiveMixerEffect(echo, { beat: 0 }).instrumentDefinition).toBeUndefined();
    echo.setCode('aout1 = ain1 * Color:i(1)\naout2 = ain2');
    expect(compileLiveMixerEffect(echo, { beat: 0 }).instrumentDefinition).toBeUndefined();
    echo.setCode('aout1 = ain1 * abs:i(-1)\naout2 = ain2');
    expect(compileLiveMixerEffect(echo, { beat: 0 }).instrumentDefinition).toBeDefined();
    echo.setCode('aout1,aout2 Color ain1,ain2');
    const dependency = new OpcodeDefinition();
    dependency.setName('Color');
    dependency.setStyle(UDOStyle.CLASSIC);
    dependency.setInTypes('aa');
    dependency.setOutTypes('aa');
    dependency.setCode('aLeft,aRight xin\nxout aLeft,aRight');
    echo.getOpcodeList().addOpcode(dependency);
    const dependent = compileLiveMixerEffect(echo, { beat: 0 });
    expect(dependent.instrumentDefinition).toBeUndefined();
    expect(dependent.definition).toContain(`opcode ${opcode}_dependency_0,aa,aa`);

    echo.setCode('# ifdef Color\naout1,aout2 Color ain1,ain2\n# endif\n# undef Color');
    const macros = compileLiveMixerEffect(echo, { beat: 0 }).definition;
    expect(macros).toContain('# ifdef Color');
    expect(macros).toContain('# undef Color');
    expect(macros).toContain(`aout1,aout2 ${opcode}_dependency_0 ain1,ain2`);
  });
  it('preserves an injected effect identity across detached rendering and preserves ordinary XML', () => {
    const { data, shape } = makeLiveMixerFixture();
    const before = data.saveAsXML().toString();
    const render = data.toRealtimePlaybackCSD(undefined, false, undefined, {
      effectIdentity: (effect) => (effect === shape ? 'authored-effect' : undefined),
    });
    expect(
      render.liveMixer?.sites
        .flatMap((site) => site.entries)
        .some(({ id }) => id === 'authored-effect'),
    ).toBe(true);
    expect(data.saveAsXML().toString()).toBe(before);
    expect(shape.getRuntimeIdentity()).not.toBe('authored-effect');
    expect((shape.deepCopy('history') as Effect).getRuntimeIdentity()).toBe(
      shape.getRuntimeIdentity(),
    );
    expect((shape.deepCopy() as Effect).getRuntimeIdentity()).not.toBe(shape.getRuntimeIdentity());
  });

  it('separates owners with identical inner controls and keeps channels stable when one moves', () => {
    const { data, shape, send, channel, returned } = makeLiveMixerFixture();
    const parameter = new Parameter();
    parameter.setName('mix');
    parameter.setUniqueId('shared-control-id');
    parameter.setFixedValue(0.125);
    shape.addParameter(parameter);
    const file = new BSBFileSelector();
    file.objectName = 'file';
    file.id = 'shared-file-widget';
    file.setPresetValue('C:\\path with spaces\\file.wav');
    shape.getGraphicInterface().rootGroup.addChild(file);
    shape.setCode('aout1 = ain1 * <mix>\naout2 = ain2 * <mix>\nSFile = <file>');
    const copied = shape.deepCopy('history') as Effect;
    copied.setRuntimeIdentity('a-different-entry-with-a-very-long-origin-session-identifier');
    channel.getPreEffects().push(copied);
    const first = data.toRealtimePlaybackCSD(undefined, false, undefined, {});
    const described = first.liveMixer!.sites[0]!.entries.filter(
      (entry) => entry.kind === 'effect' && entry.numericBindings.length,
    );
    expect(described).toHaveLength(2);
    const [one, two] = described;
    expect(one?.kind).toBe('effect');
    expect(two?.kind).toBe('effect');
    if (one?.kind !== 'effect' || two?.kind !== 'effect') throw new Error('Missing owners');
    expect(one.definitionKey).toBe(describeLiveMixerEffect(shape));
    expect(two.definitionKey).toBe(one.definitionKey);
    expect(one.numericBindings[0]?.id).toBe(two.numericBindings[0]?.id);
    expect(one.numericBindings[0]?.channel).not.toBe(two.numericBindings[0]?.channel);
    expect(two.numericBindings[0]?.channel.length).toBeLessThanOrEqual(63);
    expect(one.stringBindings[0]?.id).toBe(two.stringBindings[0]?.id);
    expect(one.stringBindings[0]?.channel).not.toBe(two.stringBindings[0]?.channel);
    expect(two.stringBindings[0]).toMatchObject({
      id: 'shared-file-widget',
      value: 'C:/path with spaces/file.wav',
    });

    channel.getPreEffects().splice(2, 1);
    returned.getPostEffects().push(shape);
    parameter.setFixedValue(0.75);
    const moved = data.toRealtimePlaybackCSD(undefined, false, undefined, {});
    const entry = moved.liveMixer!.sites[5]!.entries[0];
    expect(entry).toMatchObject({
      id: one.id,
      definitionKey: one.definitionKey,
      numericBindings: [{ channel: one.numericBindings[0]?.channel, value: 0.75 }],
      stringBindings: one.stringBindings,
    });
    expect(moved.startupDependencySignature).toBe(first.startupDependencySignature);
    const firstSend = first.liveMixer!.sites[0]!.entries.find(
      ({ id }) => id === send.getRuntimeIdentity(),
    );
    expect(firstSend).toMatchObject({ kind: 'send', slot: 1024, gateOrdinal: 0 });
    expect(moved.liveMixer!.sites[0]!.entries.find(({ id }) => id === firstSend!.id)).toEqual(
      firstSend,
    );

    returned.getPostEffects().pop();
    channel.getPreEffects().splice(2, 0, shape);
    const roundTrip = data.toRealtimePlaybackCSD(undefined, false, undefined, {});
    expect(roundTrip.startupDependencySignature).toBe(first.startupDependencySignature);
    expect(roundTrip.liveMixer!.sites[0]!.entries[1]).toEqual(firstSend);
    expect(roundTrip.liveMixer!.sites[0]!.entries[2]).toMatchObject({
      id: one.id,
      definitionKey: one.definitionKey,
      numericBindings: [{ channel: one.numericBindings[0]?.channel, value: 0.75 }],
      stringBindings: one.stringBindings,
    });
    expect(roundTrip.liveMixer!.sites[5]!.entries).toEqual([]);
  });

  it('keeps an editor-owned legacy file selector bound while its pathname changes', () => {
    const { data, shape } = makeLiveMixerFixture();
    const selector = new BSBFileSelector();
    selector.objectName = 'sample';
    selector.setPresetValue('C:\\sessions\\Before.wav');
    shape.getGraphicInterface().rootGroup.addChild(selector);
    shape.setCode('SPath = <sample>\naout1 = ain1\naout2 = ain2');
    const widgetIdentity = (widget: object) => (widget === selector ? 'editor-file' : undefined);
    const first = compileLiveMixerEffect(shape, { beat: 0, widgetIdentity });
    expect(first.stringBindings[0]).toMatchObject({
      id: 'editor-file',
      value: 'C:/sessions/Before.wav',
    });
    expect(readLiveMixerEffectStringValue(shape, 'editor-file', widgetIdentity)).toBe(
      'C:/sessions/Before.wav',
    );
    expect(selector.id).toBe('');
    const startup = data.toRealtimePlaybackCSD(undefined, false, undefined, { widgetIdentity });
    expect(startup.csdText).toContain(
      `;@blue-live-mixer-strings 1 ${first.stringBindings[0]!.channel}`,
    );
    expect(startup.csdText).toContain(
      `${first.stringBindings[0]!.channel} chnexport "${first.stringBindings[0]!.channel}", 3`,
    );
    expect(startup.liveMixer!.sites[0]!.entries[2]).toMatchObject({
      stringBindings: first.stringBindings,
    });

    selector.setPresetValue('C:\\sessions\\After.wav');
    const latest = compileLiveMixerEffect(shape, { beat: 2, widgetIdentity });
    expect(latest.definitionKey).toBe(first.definitionKey);
    expect(latest.stringBindings[0]).toMatchObject({
      id: 'editor-file',
      channel: first.stringBindings[0]!.channel,
      value: 'C:/sessions/After.wav',
    });
    expect(readLiveMixerEffectStringValue(shape, 'editor-file', widgetIdentity)).toBe(
      'C:/sessions/After.wav',
    );

    shape.setCode('SPath = "<sample>"\naout1 = ain1\naout2 = ain2');
    expect(compileLiveMixerEffect(shape, { beat: 0, widgetIdentity }).stringBindings).toEqual([]);
    shape.setCode('SPath = <sample>\naout1 = ain1\naout2 = ain2');
    selector.setPresetValue('é'.repeat(2049));
    expect(readLiveMixerEffectStringValue(shape, 'editor-file', widgetIdentity)).toBeUndefined();
    expect(
      data.toRealtimePlaybackCSD(undefined, false, undefined, { widgetIdentity }).liveMixer,
    ).toBeUndefined();
  });

  it('falls back to ordinary generation for duplicated runtime IDs or an unsupported width', () => {
    const { data, channel, shape } = makeLiveMixerFixture();
    channel.getPreEffects().push(shape.deepCopy('history') as Effect);
    const render = data.toRealtimePlaybackCSD(undefined, false, undefined, {});
    expect(render.liveMixer).toBeUndefined();
    expect(render.csdText).toBe(data.toRealtimePlaybackCSD().csdText);
    channel.getPreEffects().pop();
    shape.setNumIns(4);
    expect(data.toRealtimePlaybackCSD(undefined, false, undefined, {}).liveMixer).toBeUndefined();
    const disabled = new BlueData();
    disabled.getMixer().setEnabled(false);
    expect(
      disabled.toRealtimePlaybackCSD(undefined, false, undefined, {}).liveMixer,
    ).toBeUndefined();
  });

  it('keeps a disabled effect in the catalog without exporting its inactive bindings', () => {
    const { data, shape } = makeLiveMixerFixture();
    const file = new BSBFileSelector();
    file.objectName = 'sample';
    file.id = 'file-widget';
    file.setPresetValue('é'.repeat(2049));
    shape.getGraphicInterface().rootGroup.addChild(file);
    shape.setCode('SPath = <sample>\naout1 = ain1\naout2 = ain2');
    shape.setEnabled(false);

    const render = data.toRealtimePlaybackCSD(undefined, false, undefined, {});
    const effect = render.liveMixer?.sites
      .flatMap((site) => site.entries)
      .find(({ id }) => id === shape.getRuntimeIdentity());
    expect(effect).toMatchObject({ kind: 'effect', enabled: false, slot: null });
    if (!effect || effect.kind !== 'effect') throw new Error('Missing disabled effect');
    expect(effect.stringBindings).toHaveLength(1);
    expect(render.csdText).not.toContain(effect.stringBindings[0]!.channel);
  });
});
