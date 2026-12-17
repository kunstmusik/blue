import { it, expect, beforeAll } from 'vite-plus/test';
import {
  BlueData,
  JavaScriptInstrument,
  JavaScriptObject,
  JavaScriptSession,
  OpcodeDefinition,
  initializeJavaScriptRuntime,
  PolyObject,
} from './index';

beforeAll(initializeJavaScriptRuntime);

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
