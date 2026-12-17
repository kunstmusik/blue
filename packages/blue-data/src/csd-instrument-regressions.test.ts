import { it, expect, beforeAll } from 'vite-plus/test';
import {
  BlueData,
  BlueSynthBuilder,
  GenericInstrument,
  JavaScriptInstrument,
  JavaScriptObject,
  JavaScriptSession,
  OpcodeDefinition,
  initializeJavaScriptRuntime,
  TrackLayerGroup,
  Channel,
  BSBFileSelector,
  PolyObject,
} from './index';

beforeAll(initializeJavaScriptRuntime);

it('reserves all numeric aliases before assigning a Track instrument number', () => {
  const data = new BlueData();
  data.getMixer().setEnabled(false);
  const main = new GenericInstrument();
  main.setText('iMain = 1');
  data.getArrangement().addInstrument(main, '1, 2');
  const group = new TrackLayerGroup();
  const voice = new GenericInstrument();
  voice.setText('iTrack = 2');
  group.newLayerAt(0).setOwnedInstrument(voice);
  data.getScore().push(group);
  const csd = data.toDiskCSD();
  expect(csd).toMatch(/\binstr\s+1, 2\b/);
  expect(csd).toMatch(/\binstr\s+3\b[^\n]*\n\s*iTrack = 2/);
});

it('binds JavaScript output to the renamed local opcode when names collide', async () => {
  const data = new BlueData();
  const js = new JavaScriptInstrument();
  js.setText('instrument="iResult MyGain 1";');
  for (const [owner, gain] of [
    [data, 2],
    [js, 3],
  ] as const) {
    const op = new OpcodeDefinition();
    op.setName('MyGain');
    op.setInTypes('i');
    op.setOutTypes('i');
    op.setCode('iA xin\nxout iA * ' + gain);
    owner.getOpcodeList().addOpcode(op);
  }
  data.getArrangement().addInstrument(js, '1');
  for (const csd of [data.toCSD(), await data.toCSDAsync()]) {
    expect(csd).toMatch(/opcode uniqueUDO0[\s\S]*?xout iA \* 3/);
    expect.soft(csd).toContain('iResult uniqueUDO0 1');
  }
});

it('adds output-only Always On audio to an occupied mixer strip', () => {
  const data = new BlueData();
  const channel = new Channel();
  channel.setName('1');
  channel.setAssociation('1');
  data.getMixer().getChannels().push(channel);
  const voice = new BlueSynthBuilder();
  voice.setInstrumentText('aMain init 0.1\nblueMixerOut aMain,aMain');
  voice.setAlwaysOnInstrumentText('aExtra init 0.2\nblueMixerOut aExtra,aExtra');
  data.getArrangement().addInstrument(voice, '1');
  const csd = data.toDiskCSD();
  expect(csd).toMatch(/ga_bluemix_0_0 \+=\s*aMain/);
  expect(csd).toMatch(/ga_bluemix_0_0 \+=\s*aExtra/);
});

it('normalizes file-selector paths and escapes quotes and macros in both render modes', () => {
  const data = new BlueData();
  const voice = new BlueSynthBuilder();
  const file = new BSBFileSelector();
  file.objectName = 'sample';
  file.setPresetValue('C:\\samples\\a"$b.wav');
  voice.getGraphicInterface().getRootGroup().addChild(file);
  voice.setInstrumentText('SPath = <sample>');
  data.getArrangement().addInstrument(voice, '1');
  for (const csd of [data.toCSD(), data.toDiskCSD()]) {
    expect.soft(csd).toContain('gS_blue_str0 = "C:/samples/a\\"\\$b.wav"');
  }
});

it('uses the supplied on-load session for synchronous and asynchronous instruments', async () => {
  const data = new BlueData();
  const js = new JavaScriptInstrument();
  js.setText('instrument="iFreq = "+freq;');
  data.getArrangement().addInstrument(js, '1');
  const setup = new JavaScriptObject();
  setup.setOnLoadProcessable(true);
  setup.setJavaScriptCode('globalThis.freq=438;');
  const root = data.getScore()[0] as PolyObject;
  root.newLayerAt(1).push(setup);
  root[0]!.setSolo(true);
  const session = new JavaScriptSession();
  try {
    data.processOnLoad(session);
    expect(await data.toCSDAsync(session)).toContain('iFreq = 438');
    expect(data.toCSD(session)).toContain('iFreq = 438');
  } finally {
    session.dispose();
  }
});
