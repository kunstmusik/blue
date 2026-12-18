# @blue/project-wasm

This private ESM wrapper accepts initialized Blue WASM bindings. It has no runtime dependencies and bundles neither WASM nor a script engine. Existing TypeScript consumers keep their current implementation. Use a modern browser or Node 22+ with `AbortSignal.any`.

## Open a document

With the generated Node bindings, run the following from this directory in an ESM application. The application supplies `xml`. In a browser, serve the web bindings and their matching WASM, import the web module as a namespace, then `await bindings.default()` before constructing a project.

```js
import { BlueProject } from './index.mjs';
import bindings from '../target/node/blue_data_wasm.js';

const project = new BlueProject(bindings);
try {
  const report = project.load(xml, 'song.blue', crypto.randomUUID());
  if (!report.ok) throw new Error(JSON.stringify(report.diagnostics));
  console.log(project.inspect().title);
  const undo = project.edit({ title: 'Study' });
  const redo = project.edit(undo);
  project.edit(redo);
  const saved = project.saveXml();
  const csd = await project.compile({ disk: true });
} finally {
  project.close();
}
```

Supply a fresh ID prefix per load. A failed replacement preserves the last good XML for inspection and recovery. Load valid XML again before compiling. Keep the original input for fallback. The projection is detached and covers the first voice and score phrase. Edits cover title and score text, with an inverse for each operation. The caller owns undo history, persistence and playback. Disk mode generates text without writing a file.

## Optional execution

Without a host, compilation uses the synchronous WASM compiler inside an asynchronous API. Projects that require external execution or assets can fail. Only enable trusted capabilities explicitly. A host decides which languages, scripts and resource paths are allowed, enforces execution limits and must stop work on abort.

```js
const csd = await project.compile({
  signal: controller.signal,
  async openSession(signal) {
    const runtime = await createTrustedRuntime(signal);
    return {
      resolve(request, active) {
        if (request.kind !== 'script') throw new Error('Audio unavailable');
        return runtime.evaluate(request, active).then((text) => ({ kind: 'text', text }));
      },
      dispose: () => runtime.close(),
    };
  },
});
```

The application provides `controller` and `createTrustedRuntime`. Keep runtime state within one session. The compiler requests scripts or audio metadata in order. See [the declarations](index.d.ts) for exact shapes. The wrapper sends prior replies back to WASM on each step, so long request sequences incur additional copying.

Each document owns one WASM handle. A successful edit, any replacement attempt, another compile, external abort or close cancels the pending result. Cancellation cannot preempt synchronous WASM. A cancelled caller may see rejection before host cleanup finishes. Late acquisitions are disposed without using the document. Hosts must tolerate disposal during pending requests and clean up their own partially initialized resources if opening fails. A completed session is disposed once before success. Ordinary host and disposal errors reject the compilation. Closing is synchronous and idempotent. Further use requires a new document.

The [tested QuickJS example](../parity/quickjs-host.mjs) takes an initialized `quickjs-emscripten` module. Pass `openSession: quickJSHost(module)` only for trusted scripts. In a browser, host long-running script work in a worker so the UI can still cancel it. The built-in step protocol replays the pure Rust compiler with at most 256 replies and 8 MiB of serialized replies. External effects occur once per request. The protocol is intended for short sessions.

## Checks

Run `node --test *.test.mjs` here. The real binding test runs when the Node artifact exists. Set `BLUE_WASM_REQUIRED=1` to require it. Check declarations with `../../node_modules/.bin/tsc --noEmit --strict --module nodenext --target es2022 types.test.ts`.
