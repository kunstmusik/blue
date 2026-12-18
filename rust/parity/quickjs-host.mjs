// Example host for @blue/project-wasm. The caller supplies an initialized
// quickjs-emscripten module. No project code runs in the embedding JS realm.
export function quickJSHost(module, timeoutMs = 15_000) {
  if (!(timeoutMs > 0 && timeoutMs <= 15_000)) throw new RangeError('Invalid JavaScript timeout');
  return (signal) => {
    signal.throwIfAborted();
    const context = module.newContext();
    const { runtime } = context;
    try {
      runtime.setMemoryLimit(64 * 1024 * 1024);
    } catch (error) {
      context.dispose();
      throw error;
    }
    return {
      resolve(request) {
        signal.throwIfAborted();
        if (request.kind !== 'script' || request.language !== 'javascript')
          throw new Error('Only JavaScript is enabled for this host');
        const instrument = request.phase === 'instrument';
        const setup = instrument
          ? "var instrument = '';"
          : 'var blueDuration = ' + Number(request.duration) + "; var score = '';";
        const deadline = performance.now() + timeoutMs;
        runtime.setInterruptHandler(() => signal.aborted || performance.now() >= deadline);
        try {
          for (const source of [setup, request.code]) {
            const result = context.evalCode(source, 'blue-script.js', { type: 'global' });
            context.unwrapResult(result).dispose();
          }
          const value = context.getProp(context.global, instrument ? 'instrument' : 'score');
          try {
            const text = String(context.dump(value) ?? '');
            if (performance.now() >= deadline) throw new Error('JavaScript timed out');
            return { kind: 'text', text };
          } finally {
            value.dispose();
          }
        } finally {
          runtime.removeInterruptHandler();
        }
      },
      dispose() {
        context.dispose();
      },
    };
  };
}
