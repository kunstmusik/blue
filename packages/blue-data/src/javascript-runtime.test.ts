import { beforeAll, expect, it, vi } from 'vite-plus/test';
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
