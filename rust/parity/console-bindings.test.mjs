// One project gives the same console bindings in Electron and Rust. Both run
// the same expression in their own JavaScript console. The Java `bindings`
// parameter is compared with what the coordinator hands a stub Java client.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { toolchain } from '../toolchain.mjs';
import { referenceRequire } from './reference-build.mjs';

const root = fileURLToPath(new URL('../../', import.meta.url));
const data = createRequire(new URL('../../packages/blue-data/package.json', import.meta.url));
const sine = readFileSync(new URL('../fixtures/sine.blue', import.meta.url), 'utf8');

// The live coordinator. Its other imports are types only.
function electronCoordinator(directory) {
  const typescript = data('typescript');
  for (const name of [
    'main/repl-console-coordinator',
    'main/repl-console-runtime',
    'shared/repl-console',
  ]) {
    const source = readFileSync(join(root, 'packages/blue-app/src', name + '.ts'), 'utf8');
    const output = typescript.transpileModule(source, {
      compilerOptions: {
        module: typescript.ModuleKind.CommonJS,
        target: typescript.ScriptTarget.ES2022,
      },
    });
    mkdirSync(join(directory, name, '..'), { recursive: true });
    writeFileSync(join(directory, name + '.js'), output.outputText);
  }
  return createRequire(join(directory, 'main/x.js'))('./repl-console-coordinator.js');
}

const hostile =
  '"}); throw 1; //\' """ ${x} #{y} (System/exit 0) \\ </script> 🎵\u2028\n\t__proto__';

// Authored through the TypeScript model, so both readers see its own XML.
function fixture(reference, title) {
  const project = reference.readProjectXml(sine).value;
  const properties = project.getProjectProperties();
  properties.title = title;
  properties.author = `author ${hostile}`;
  properties.notes = `notes ${hostile}`;
  properties.sampleRate = '96000';
  properties.ksmps = '16';
  properties.useZeroDbFS = false;
  project.getGlobalOrcSco().setGlobalOrc(`  gkOrc init 1 ; ${hostile}  `);
  project.getGlobalOrcSco().setGlobalSco(`f1 0 8192 10 1 ; ${hostile}`);
  project.getTableSet().setTables(`tables ${hostile}`);
  project.getScratchPadData().setScratchText(`scratch ${hostile}`);
  project.getScratchPadData().setWordWrapEnabled(false);
  return project.saveToString();
}

test('console bindings match the Electron coordinator', async (context) => {
  const reference = referenceRequire('index.js');
  await reference.initializeJavaScriptRuntime();
  const directory = mkdtempSync(join(tmpdir(), 'blue-console-bindings-'));
  context.after(() => rmSync(directory, { recursive: true, force: true }));
  const { createReplConsoleCoordinator } = electronCoordinator(directory);
  const { env } = toolchain('portable', {});
  const native = (...args) =>
    execFileSync(
      'cargo',
      ['run', '-q', '--locked', '--manifest-path', 'rust/Cargo.toml', '-p', 'blue-host'].concat(
        '--example',
        'console_bindings',
        '--',
        args,
      ),
      { cwd: root, env, encoding: 'utf8' },
    ).trim();

  const saved = join(directory, 'Saved "study".blue');
  for (const [name, xml, filePath] of [
    ['unsaved', sine, null],
    ['saved', fixture(reference, `  Study ${hostile}  `), saved],
    ['saved without a title', fixture(reference, '   '), saved],
    ['unsaved without a title', fixture(reference, ''), null],
  ]) {
    const source = join(directory, 'source.blue');
    writeFileSync(source, xml);
    const [actual, javaBindings] = native(source, ...(filePath ? [filePath] : [])).split('\n');
    const session = new reference.JavaScriptSession();
    const project = reference.readProjectXml(xml).value;
    let sent;
    const evaluate = async ({ bindings }) => {
      sent = bindings;
      return { ok: true, result: { value: '' }, stdout: '', stderr: '' };
    };
    const coordinator = createReplConsoleCoordinator({
      getJavaRuntimeSessionManager: () => ({
        ensureReady: async () => ({ evaluateJythonScript: evaluate }),
      }),
      getCurrentData: () => project,
      getCurrentFilePath: () => filePath,
      // Session numbers are private to each application.
      getCurrentProjectSessionId: () => JSON.parse(actual)[0].sessionId,
      ensureJavaScriptSession: async () => session,
    });
    const result = await coordinator.evaluateReplConsole({
      language: 'javascript',
      code: 'JSON.stringify([blueData, blueProject, blueProjectDir])',
    });
    session.dispose();
    assert.equal(result.ok, true, result.error?.message);
    assert.equal(actual, result.value, name);
    const java = await coordinator.evaluateReplConsole({ language: 'python', code: '1' });
    assert.equal(java.ok, true, java.error?.message);
    // Parsing and writing again drops only the difference in number or escape forms.
    assert.equal(JSON.stringify(JSON.parse(javaBindings)), JSON.stringify(sent), name);
  }
});
