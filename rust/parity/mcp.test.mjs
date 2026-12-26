// Electron's MCP tools and resources against the native ones, over one
// project. The TypeScript sources are loaded live through Vite.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import test from 'node:test';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { toolchain } from '../toolchain.mjs';

const root = fileURLToPath(new URL('../../', import.meta.url));
const app = join(root, 'packages', 'blue-app');
const data = join(root, 'packages', 'blue-data', 'src', 'index.ts');
const engineClient = join(root, 'packages', 'blue-engine-client', 'src', 'index.ts');

/** A project with every instrument form, nested and unsorted objects, and each group type. */
function fixture(blue) {
  const project = new blue.BlueData();
  const props = project.getProjectProperties();
  props.title = 'Inspection "Fixture" é';
  props.author = 'Ada';
  props.notes = 'First line\nSecond line';
  const arrangement = project.getArrangement();
  const generic = new blue.GenericInstrument();
  generic.setName('Lead');
  generic.setText('a1 oscili 0.3, 440\nouts a1, a1');
  generic.setGlobalOrc('giSine ftgen 0, 0, 4096, 10, 1');
  generic.setGlobalSco('f0 8');
  arrangement.addInstrument(generic, '1');
  const builder = new blue.BlueSynthBuilder();
  builder.setName('Bass');
  builder.setInstrumentText('a1 oscili 0.2, 110\nouts a1, a1');
  builder.setAlwaysOnInstrumentText('gkLevel init 0.5');
  builder.setGlobalOrc('gkGlobal init 1');
  builder.setGlobalSco('; builder');
  arrangement.addInstrument(builder, '2');
  const fm = new blue.BlueX7();
  fm.setName('FM Keys');
  arrangement.addInstrument(fm, 'Keys');

  const score = (name, start, duration, text) => {
    const object = new blue.GenericScore();
    object.setName(name);
    object.setStartTime(blue.TimePosition.beats(start));
    object.setSubjectiveDuration(blue.TimeDuration.beats(duration));
    object.setScoreText(text);
    return object;
  };
  const poly = project.getScore()[0];
  poly.setName('Root Group');
  poly[0].setName('Layer A');
  const nested = new blue.PolyObject();
  nested.setName('Nested Group');
  nested.setStartTime(blue.TimePosition.beats(12));
  nested.setSubjectiveDuration(blue.TimeDuration.beats(4));
  const inner = new blue.SoundLayer();
  inner.setName('Nested Layer');
  inner.push(score('Nested Note', 1, 2, 'i2 0 1 550'));
  nested.push(inner);
  poly[0].push(
    score('Note A', 8, 2, 'i1 0 1 440'),
    score('Note B', 2, 2, 'i1 0 1 220'),
    score('Note C', 4, 3, 'i1 0 1 330'),
    nested,
  );
  const tracks = new blue.TrackLayerGroup();
  tracks.setName('Track Group');
  const track = new blue.TrackLayer();
  track.setName('Track 1');
  track.push(score('Track Phrase', 0, 4, 'i1 0 2 880'));
  tracks.push(track);
  project.getScore().push(tracks);
  const patterns = new blue.PatternsLayerGroup();
  patterns.setName('Pattern Group');
  const pattern = new blue.PatternLayer();
  pattern.setName('Pattern 1');
  patterns.push(pattern);
  project.getScore().push(patterns);
  return project;
}

async function electron(vite, project, path) {
  const load = (id) => vite.ssrLoadModule(id);
  const { createBlueMcpServer } = await load('/src/main/mcp-tools.ts');
  const { McpBridge } = await load('/src/main/mcp-bridge.ts');
  const { ProjectSession } = await load('/src/main/project-session.ts');
  const { createMcpHandler } = await load('@modelcontextprotocol/server');
  const { createProjectHistory } = await load('/src/main/project-history.ts');
  const session = new ProjectSession();
  session.replace(project, path);
  const history = createProjectHistory({ session });
  history.checkpointSave(session.read().stateId ?? undefined);
  const bridge = new McpBridge({
    history,
    readSession: () => session.read(),
    getSaveState: () => 'saved',
    isDirty: () => false,
    getEngineStatus: () => ({
      connected: false,
      available: true,
      playbackState: 'stopped',
      activeDocumentId: null,
      consoleTail: [],
    }),
  });
  const auth = (action, signal) => ({
    listenerGeneration: 1,
    credentialEpoch: 1,
    accessMode: 'read-write',
    action,
    signal: signal ?? new AbortController().signal,
    isAuthorized: () => true,
  });
  const handler = createMcpHandler(() => createBlueMcpServer(bridge, auth, '1'), {
    legacy: 'stateless',
  });
  return async (request) => {
    const response = await handler.fetch(new Request('http://127.0.0.1/mcp', request));
    const text = await response.text();
    return JSON.parse(text.slice(text.indexOf('{')));
  };
}

async function native(path, children) {
  const { cwd, env } = toolchain('portable', { job: 'mcp-parity' });
  const child = spawn(
    'cargo',
    [
      'run',
      '--quiet',
      '--locked',
      '-p',
      'blue-host',
      '--features',
      'local-control',
      '--example',
      'mcp_fixture',
      '--',
      path,
    ],
    { cwd, env, stdio: ['pipe', 'pipe', 'inherit'] },
  );
  children.push(child);
  const lines = await new Promise((resolve, reject) => {
    const received = [];
    createInterface({ input: child.stdout }).on('line', (line) => {
      if (received.push(line) === 2) resolve(received);
    });
    child.once('exit', (code) => reject(new Error('The native server stopped with ' + code)));
  });
  const [port, key] = lines[0].split(' ');
  const send = async (request) => {
    const response = await fetch(`http://127.0.0.1:${port}/mcp`, {
      ...request,
      headers: { ...request.headers, authorization: 'Bearer ' + key },
    });
    assert.equal(response.status, 200);
    return response.json();
  };
  return { send, port, key, configs: JSON.parse(lines[1]) };
}

const request = (method, params = {}) => ({
  method: 'POST',
  headers: { 'content-type': 'application/json', accept: 'application/json, text/event-stream' },
  body: JSON.stringify({ jsonrpc: '2.0', id: 1, method, params }),
});

/**
 * Document identities differ by design. Text results are compared as JSON, and
 * only Electron adds the schema library's reasons to rejected arguments.
 */
function comparable(value) {
  if (typeof value === 'string') {
    const rejected = value.match(/^Input validation error: Invalid arguments for tool \w+/);
    if (rejected) return rejected[0];
    try {
      const parsed = JSON.parse(value);
      return parsed && typeof parsed === 'object' ? comparable(parsed) : value;
    } catch {
      return value;
    }
  }
  if (Array.isArray(value)) return value.map(comparable);
  if (!value || typeof value !== 'object') return value;
  return Object.fromEntries(
    Object.entries(value).map(([key, item]) => {
      if (key === 'receipt') {
        assert.deepEqual(Object.keys(item).sort(), ['documentId', 'revision', 'stateId']);
        return [key, 'receipt'];
      }
      return [key, key === 'activeDocumentId' && item ? 'document' : comparable(item)];
    }),
  );
}

test('MCP tools and resources match Electron', { timeout: 600_000 }, async (t) => {
  const require = createRequire(join(app, 'package.json'));
  const { createServer } = await import(pathToFileURL(require.resolve('vite')));
  const vite = await createServer({
    root: app,
    configFile: false,
    logLevel: 'error',
    appType: 'custom',
    server: { middlewareMode: true, hmr: false, ws: false, watch: null },
    optimizeDeps: { noDiscovery: true },
    resolve: {
      alias: [
        { find: /^@blue\/data$/, replacement: data },
        { find: /^@blue\/engine-client$/, replacement: engineClient },
      ],
    },
    // Native hosts that these tools never call.
    ssr: {
      external: ['@blue/score-host', '@blue/java-runtime', '@blue/engine-native'],
    },
  });
  const folder = mkdtempSync(join(tmpdir(), 'blue-mcp-parity-'));
  const children = [];
  try {
    const blue = await vite.ssrLoadModule(data);
    const open = async (name, project) => {
      const path = join(folder, name + '.blue');
      writeFileSync(path, project.saveToString());
      const saved = blue.BlueData.loadFromString(project.saveToString());
      return {
        reference: await electron(vite, saved, path),
        server: await native(path, children),
      };
    };
    const { reference, server } = await open('fixture', fixture(blue));
    const port = server.send;
    const both = async (method, params) => ({
      expected: comparable(await reference(request(method, params))),
      actual: comparable(await port(request(method, params))),
    });
    const same = async (method, params) => {
      const { expected, actual } = await both(method, params);
      assert.deepEqual(actual, expected, method + ' ' + JSON.stringify(params));
      return actual;
    };
    const call = (name, args = {}) => same('tools/call', { name, arguments: args });

    await t.test('tool and resource descriptions', async () => {
      const { expected, actual: tools } = await both('tools/list');
      // Blue marks existing-data overwrites as potentially destructive.
      for (const tool of expected.result.tools) {
        if (
          [
            'update_instrument_code',
            'upsert_instrument',
            'update_score_object',
            'set_project_properties',
          ].includes(tool.name)
        ) {
          assert.equal(tool.annotations.destructiveHint, false, tool.name);
          tool.annotations.destructiveHint = true;
        }
      }
      assert.deepEqual(tools, expected);
      assert.deepEqual(
        tools.result.tools.map((tool) => tool.name),
        [
          'get_project_summary',
          'get_instrument',
          'list_score_objects',
          'generate_csd',
          'update_instrument_code',
          'upsert_instrument',
          'update_score_object',
          'set_project_properties',
          'transport_play',
          'transport_stop',
          'render_to_disk',
        ],
      );
      assert.equal((await same('resources/list')).result.resources.length, 4);
      await same('resources/templates/list');
      assert.ok((await same('resources/read', { uri: 'blue://project/other' })).error);
    });

    await t.test('tool results', async () => {
      const summary = await call('get_project_summary');
      assert.equal(summary.result.structuredContent.soundLayers.length, 4);
      for (const instrumentId of ['1', '2', 'Keys']) {
        const found = await call('get_instrument', { instrumentId });
        assert.equal(found.result.structuredContent.id, instrumentId);
      }
      assert.ok((await call('get_instrument', { instrumentId: '999' })).result.isError);
      for (const layerGroupPath of [[0], [1], [2], [0, 0, 3]]) {
        await call('list_score_objects', { layer: { layerGroupPath, layerIndex: 0 } });
      }
      const layer = { layerGroupPath: [0], layerIndex: 0 };
      const page = await call('list_score_objects', { layer, start: 2, end: 8, limit: 1 });
      assert.equal(page.result.structuredContent.objects[0].text, 'i1 0 1 220');
      await call('list_score_objects', { layer, offset: 2 });
      const missing = await call('list_score_objects', {
        layer: { layerGroupPath: [0], layerIndex: 9 },
      });
      assert.ok(missing.result.isError);
      const csd = await call('generate_csd');
      assert.match(csd.result.structuredContent.csd, /oscili 0\.3, 440/);
    });

    await t.test('resources', async () => {
      for (const uri of [
        'blue://project/summary',
        'blue://project/csd',
        'blue://project/instruments',
        'blue://engine/status',
      ]) {
        assert.ok((await same('resources/read', { uri })).result.contents[0].text, uri);
      }
    });

    await t.test('client configurations', async () => {
      const { buildMcpClientConfig } = await vite.ssrLoadModule('/src/main/mcp-client-config.ts');
      const url = `http://127.0.0.1:${server.port}/mcp`;
      for (const target of ['cursor', 'vscode', 'codex', 'opencode', 'antigravity']) {
        const expected = buildMcpClientConfig(target, url, server.key);
        assert.equal(server.configs[target], expected, target);
      }
    });

    await t.test('edits, their errors and the project after them', async () => {
      // Objects whose kind limits what an edit can change.
      const kinds = fixture(blue);
      const target = new blue.GenericScore();
      target.setName('Shared');
      target.setScoreText('i1 0 1 440');
      kinds.getSoundObjectLibrary().addObject(target);
      const instance = new blue.Instance();
      instance.setSoundObject(target);
      instance.setStartTime(blue.TimePosition.beats(20));
      instance.setSubjectiveDuration(blue.TimeDuration.beats(2));
      kinds.getScore()[0][0].push(instance);
      const clip = new blue.AudioClip();
      clip.setName('Clip');
      clip.setAudioFile('clip.wav');
      clip.setNumChannels(1);
      clip.setAudioDuration(10);
      clip.setStartTime(blue.TimePosition.beats(8));
      clip.setSubjectiveDuration(blue.TimeDuration.beats(2));
      kinds.getScore()[1][0].push(clip);
      const edited = await open('edited', kinds);
      const sides = [edited.reference, edited.server.send];
      const tool = async (answer, name, args) =>
        answer(request('tools/call', { name, arguments: args }));
      const receipt = async (answer) =>
        (await tool(answer, 'get_project_summary', {})).result.structuredContent.receipt;
      // Each side answers with its own receipt.
      const write = async (name, args, expected) => {
        const [reference, actual] = await Promise.all(
          sides.map(async (answer) =>
            comparable(
              await tool(answer, name, { expected: expected ?? (await receipt(answer)), ...args }),
            ),
          ),
        );
        assert.deepEqual(actual, reference, name + ' ' + JSON.stringify(args));
        return actual.result;
      };
      const same = async (name, args = {}) => {
        const [reference, actual] = await Promise.all(
          sides.map(async (answer) => comparable(await tool(answer, name, args))),
        );
        assert.deepEqual(actual, reference, name + ' ' + JSON.stringify(args));
      };
      const inspect = async () => {
        await same('get_project_summary');
        for (const instrumentId of ['1', '2', 'Keys', '7', 'pad']) {
          await same('get_instrument', { instrumentId });
        }
        for (const layerGroupPath of [[0], [1], [0, 0, 3]]) {
          await same('list_score_objects', { layer: { layerGroupPath, layerIndex: 0 } });
        }
      };
      const locator = (objectIndex, layerGroupPath = [0]) => ({
        layerGroupPath,
        layerIndex: 0,
        objectIndex,
      });
      const changed = async (name, args) => {
        const result = await write(name, args);
        assert.equal(result.structuredContent.changed, true, name + ' ' + JSON.stringify(result));
        // The same change again changes nothing.
        assert.equal((await write(name, args)).structuredContent.changed, false, name);
        await inspect();
      };
      await changed('update_instrument_code', {
        instrumentId: '1',
        changes: { text: 'outs 0, 0', globalOrc: '', globalSco: 'f0 1' },
      });
      await changed('update_instrument_code', {
        instrumentId: '2',
        changes: { instrumentText: 'outs 1, 1', alwaysOnInstrumentText: 'gkA = 1' },
      });
      await changed('upsert_instrument', {
        instrumentId: '7',
        changes: { name: 'Seven', enabled: false },
      });
      await changed('upsert_instrument', { instrumentId: 'pad', changes: { name: 'Pad' } });
      await changed('upsert_instrument', { instrumentId: '1', changes: { name: 'Solo' } });
      await changed('update_score_object', {
        locator: locator(0),
        changes: { start: 9, duration: 3, name: 'Moved', text: 'i1 0 1 100' },
      });
      await changed('update_score_object', {
        locator: locator(0, [0, 0, 3]),
        changes: { duration: 1.5 },
      });
      await changed('update_score_object', { locator: locator(0, [1]), changes: { start: 1 } });
      await changed('set_project_properties', {
        changes: {
          title: 'T',
          author: 'B',
          notes: 'N\n2',
          sampleRate: 48000,
          ksmps: 16,
          nchnls: 4,
        },
      });
      for (const [name, args] of [
        ['update_instrument_code', { instrumentId: '99', changes: { text: '' } }],
        ['update_instrument_code', { instrumentId: '1', changes: { instrumentText: '' } }],
        ['update_instrument_code', { instrumentId: '2', changes: { text: '' } }],
        ['update_instrument_code', { instrumentId: 'Keys', changes: { text: '' } }],
        ['update_instrument_code', { instrumentId: '1', changes: {} }],
        ['upsert_instrument', { instrumentId: '8', changes: { enabled: true } }],
        ['upsert_instrument', { instrumentId: '08', changes: { name: 'n' } }],
        ['update_score_object', { locator: locator(99), changes: { start: 1 } }],
        ['update_score_object', { locator: locator(0, [9]), changes: { start: 1 } }],
        ['update_score_object', { locator: locator(0, [2]), changes: { start: 1 } }],
        ['update_score_object', { locator: locator(3), changes: { text: 'i1 0 1' } }],
        ['update_score_object', { locator: locator(0), changes: { duration: 0 } }],
        ['set_project_properties', { changes: { nchnls: 300 } }],
        ['set_project_properties', { changes: { ksmps: 2147483647, nchnls: 2 } }],
        ['render_to_disk', { filename: '../out.wav' }],
      ]) {
        assert.equal((await write(name, args)).isError, true, name + ' ' + JSON.stringify(args));
      }
      await changed('update_score_object', { locator: locator(4), changes: { start: 22 } });
      await changed('update_score_object', { locator: locator(1, [1]), changes: { duration: 3 } });
      for (const at of [locator(3), locator(4), locator(1, [1])]) {
        const refused = await write('update_score_object', {
          locator: at,
          changes: { text: 'i1 0 1' },
        });
        assert.equal(refused.structuredContent.code, 'UNSUPPORTED_CONTENT', JSON.stringify(at));
      }
      // Intended difference: the port resizes only what the window can resize.
      const resize = { locator: locator(4), changes: { duration: 5 } };
      const answer = await tool(edited.server.send, 'update_score_object', {
        expected: await receipt(edited.server.send),
        ...resize,
      });
      assert.equal(answer.result.structuredContent.code, 'UNSUPPORTED_CONTENT');
      const stale = { documentId: 'other', revision: 0, stateId: 'other' };
      for (const [name, args] of [
        ['set_project_properties', { changes: { title: 'Stale' } }],
        ['transport_stop', {}],
      ]) {
        assert.equal((await write(name, args, stale)).structuredContent.code, 'CONFLICT', name);
      }
      await inspect();
    });

    await t.test('a project that needs a script is refused', async () => {
      const project = fixture(blue);
      const script = new blue.PythonObject();
      script.setStartTime(blue.TimePosition.beats(0));
      script.setSubjectiveDuration(blue.TimeDuration.beats(2));
      project.getScore()[0][0].push(script);
      const scripted = await open('scripted', project);
      for (const answer of [scripted.reference, scripted.server.send]) {
        const tool = await answer(request('tools/call', { name: 'generate_csd', arguments: {} }));
        assert.equal(tool.result.structuredContent.code, 'EXECUTION_REQUIRED');
        const resource = await answer(request('resources/read', { uri: 'blue://project/csd' }));
        assert.equal(resource.error.code, -32602);
        assert.equal(resource.error.data.code, 'EXECUTION_REQUIRED');
      }
    });
  } finally {
    for (const child of children) child.stdin.end();
    await vite.close();
    rmSync(folder, { recursive: true, force: true });
  }
});
