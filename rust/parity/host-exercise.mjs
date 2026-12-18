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
export async function exercise(bindings, quickjs, { fixtures, failure, loop }) {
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
      for (const disk of [false, true]) {
        const log = [];
        const openSession = (signal) => {
          const session = fixture.request ? null : quickJSHost(quickjs)(signal);
          return {
            async resolve(request) {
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
        const csd = await project.compile({ disk, openSession });
        if (saved !== project.saveXml()) throw new Error('Compilation changed XML');
        results.push({ csd, log });
      }
    }
    return results;
  } finally {
    project.close();
  }
}
