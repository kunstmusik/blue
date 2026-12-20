import { BlueProject } from '../js/index.mjs';
import { quickJSHost } from './quickjs-host.mjs';

async function expectFailure(promise, pattern) {
  try {
    await promise;
  } catch (error) {
    if (pattern.test(String(error))) return;
    throw error;
  }
  throw new Error('Expected host error ' + pattern);
}

// Exercise both generated packages, including the asynchronous JS boundary.
export async function exercise(bindings, quickjs, { fixtures, failure, loop, java }) {
  const project = new BlueProject(bindings);
  const load = (xml) => {
    const report = project.load(xml, 'host.blue', 'host');
    if (!report.ok) throw new Error(JSON.stringify(report.diagnostics));
  };
  const results = [];
  try {
    for (const xml of [failure, loop]) {
      load(xml);
      await expectFailure(
        project.compile({ openSession: quickJSHost(quickjs, 25) }),
        xml === loop ? /interrupt|timed out/i : /guest failed/,
      );
    }
    for (const fixture of fixtures) {
      load(fixture.xml);
      const saved = project.saveXml();
      await expectFailure(project.compile(), /host|runtime|audio|JavaScript/i);
      if (fixture.audioLayout || fixture.looped) {
        await expectFailure(
          project.compile({
            audioLayout: fixture.audioLayout,
            openSession: () => ({
              resolve(request) {
                if (
                  request.kind !== 'audio' ||
                  request.path !== (fixture.looped ? 'loop mono.wav' : 'mono.wav')
                )
                  throw new Error('Unexpected initial request');
                throw new Error('Playback was denied');
              },
              dispose() {},
            }),
          }),
          /Playback was denied/,
        );
      }
      for (const disk of [false, true]) {
        const log = [];
        const openSession = (signal) => {
          const session = fixture.request || fixture.audio ? null : quickJSHost(quickjs)(signal);
          return {
            async resolve(request) {
              if (fixture.audio) {
                if (request.kind !== 'audio' || !Object.hasOwn(fixture.audio, request.path))
                  throw new Error('Unexpected Track audio request');
                log.push('audio:' + request.path);
                return fixture.audio[request.path];
              }
              log.push(request.phase ?? request.kind);
              if (session) return session.resolve(request);
              if (request.kind !== fixture.request.kind || request.path !== fixture.request.path)
                throw new Error('Unexpected resource request');
              return fixture.reply;
            },
            dispose() {
              session?.dispose();
              log.push('disposed');
            },
          };
        };
        const csd = await project.compile({ disk, openSession, audioLayout: fixture.audioLayout });
        if (saved !== project.saveXml()) throw new Error('Compilation changed XML');
        const result = { csd, log: [...log] };
        results.push(result);
        if (fixture.looped) {
          load(saved);
          const reloaded = await project.compile({ disk, openSession });
          if (reloaded !== csd) throw new Error('Looped Track CSD changed on canonical reload');
        }
        if (fixture.audio) {
          // Reuse the same observations, with an independent host for this request.
          const original = result.log;
          log.length = 0;
          const metered = await project.compileWithBindings({
            disk,
            openSession,
            audioLayout: fixture.audioLayout,
            emitMetering: true,
          });
          if (original.length !== log.length || original.some((entry, i) => entry !== log[i]))
            throw new Error('Metering changed the host request sequence');
          if (saved !== project.saveXml()) throw new Error('Metering changed XML');
          result.metered = metered;
        }
      }
    }
    for (const { xml, disk, replies } of java) {
      load(xml);
      const saved = project.saveXml();
      const log = [];
      const replay = (responses) => () => ({
        async resolve(request) {
          log.push(request);
          return responses[log.length - 1];
        },
        dispose() {
          log.push('disposed');
        },
      });
      const openSession = replay(replies);
      if (replies.some((reply) => reply.kind === 'notes')) {
        await expectFailure(project.compile({ disk, openSession }), /PythonProcessor/);
        if (log.some((request) => request !== 'disposed'))
          throw new Error('Processor preflight dispatched a host request');
        log.length = 0;
        const invalid = replay(
          replies.map((reply) =>
            reply.kind === 'notes'
              ? { kind: 'notes', notes: [{ ...reply.notes[0], pfields: ['1'] }] }
              : reply,
          ),
        );
        await expectFailure(
          project.compile({ disk, openSession: invalid, pythonProcessor: true }),
          /Invalid returned note/,
        );
        if (log.at(-1) !== 'disposed') throw new Error('Failed session leaked');
        log.length = 0;
      }
      const csd = await project.compile({ disk, openSession, pythonProcessor: true });
      if (saved !== project.saveXml()) throw new Error('Java replay changed XML');
      results.push({ csd, log });
    }
    return results;
  } finally {
    project.close();
  }
}
