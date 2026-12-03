import { beforeAll, expect, it, vi } from 'vite-plus/test';
import { JavaScriptInstrument } from './instruments/javascript-instrument';
import { CompileData } from './compile-data';
import {
  disposeJavaScriptCompileState,
  initializeJavaScriptRuntime,
  JavaScriptSession,
  setJavaScriptSession,
} from './javascript-runtime';
import { executeJavaScriptCode } from './sound-objects/javascript-object';

beforeAll(initializeJavaScriptRuntime);

it.each(['explicit', 'implicit'] as const)(
  'interrupts an expired %s evaluation and gives the next run a new budget',
  (mode) => {
    const compile = CompileData.createEmptyCompileData();
    const session = mode === 'explicit' ? new JavaScriptSession() : undefined;
    if (session) setJavaScriptSession(compile, session);
    executeJavaScriptCode('', 1, compile);
    const clock = vi.spyOn(Date, 'now').mockReturnValueOnce(0).mockReturnValue(60_001);
    try {
      expect(() =>
        executeJavaScriptCode('for (let i = 0; i < 100000; ++i) {}', 1, compile),
      ).toThrow(/interrupted/i);
      expect(executeJavaScriptCode('score = "ok"', 1, compile)).toBe('ok');
    } finally {
      clock.mockRestore();
      session?.dispose();
      disposeJavaScriptCompileState(compile);
    }
  },
);

it('applies the session memory limit after creation and reinitialization', () => {
  const session = new JavaScriptSession();
  const memoryLimit = () => {
    const context = session.getContext();
    return context.runtime
      .computeMemoryUsage()
      .consume((handle) => context.dump(handle).malloc_limit);
  };
  try {
    expect(memoryLimit()).toBe(64 * 1024 * 1024);
    session.reinitialize();
    expect(memoryLimit()).toBe(64 * 1024 * 1024);
  } finally {
    session.dispose();
  }
});

it.each(['instrument', 'score'])(
  'releases the %s result when string conversion throws',
  async (name) => {
    const compile = CompileData.createEmptyCompileData();
    const session = new JavaScriptSession();
    setJavaScriptSession(compile, session);
    const dump = vi.spyOn(session.getContext(), 'dump');
    const source = `${name} = {toString: 0, valueOf: 0}`;
    try {
      if (name === 'instrument') {
        const instrument = new JavaScriptInstrument();
        instrument.setText(source);
        await expect(instrument.generateInstrumentAsync(compile)).rejects.toThrow(/primitive/i);
      } else {
        expect(() => executeJavaScriptCode(source, 1, compile)).toThrow(/primitive/i);
      }
      expect(dump.mock.calls[0][0].alive).toBe(false);
    } finally {
      const handle = dump.mock.calls[0]?.[0];
      if (handle?.alive) handle.dispose();
      session.dispose();
    }
  },
);
