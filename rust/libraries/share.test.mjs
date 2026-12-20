import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { after, before, test } from 'node:test';
import { createRequire } from 'node:module';
import { buildLibraryHelper, bundleLibrarySource } from './build.mjs';

const account = { id: 'local-user', name: 'Fixture Account', username: 'fixture' };
const other = { id: 'other-user', name: 'Fixture Author', username: 'other' };
const email = 'fixture@example.invalid';
const password = 'non-secret fixture only';
const proof = 'fixture-proof';
const kinds = [
  [
    'instrument',
    'blue.orchestra.GenericInstrument',
    'Imported Instruments',
    '<instrument type="blue.orchestra.GenericInstrument"><name>Local Tone</name><instrumentText>out 0</instrumentText></instrument>',
  ],
  [
    'effect',
    null,
    'Imported Effects',
    '<effect><name>Local Gain</name><code>aout1 = ain1</code></effect>',
  ],
  [
    'soundObject',
    'blue.soundObject.GenericScore',
    'Imported SoundObjects',
    '<soundObject type="blue.soundObject.GenericScore"><name>Local Score</name><score>i1 0 1</score></soundObject>',
  ],
];
const resources = new Map(
  kinds.map(([kind, blueType, , xml]) => [
    kind,
    new Map([
      [
        1,
        {
          kind,
          id: 1,
          name: 'Remote Name',
          description: null,
          blueType,
          createdAt: null,
          category: { id: 1, name: 'Fixture' },
          author: other,
          xml,
        },
      ],
    ]),
  ]),
);

let root;
let server;
let helperPath;
let origin;
let nextId = 10;
let rejectTerms = false;
let loseReply;
let writes = 0;
let redirectHits = 0;
const requests = [];

function summary({ xml: _xml, ...resource }) {
  return resource;
}

function json(response, status, data, headers) {
  response.writeHead(status, { 'Content-Type': 'application/json', ...headers });
  response.end(JSON.stringify(data));
}

async function route(request, response) {
  const url = new URL(request.url, origin);
  const parts = url.pathname.split('/').slice(4);
  const [kind, resource, id] = parts;
  const rows = resources.get(kind);
  const cookie = request.headers.cookie ?? '';
  const authenticated =
    cookie.includes(`session_id=${proof}`) && cookie.includes('dont_remember=1');
  requests.push({ method: request.method, path: url.pathname, cookie });
  if (url.pathname === '/unexpected-redirect-target') {
    redirectHits++;
    return json(response, 200, {});
  }
  if (kind === 'session') {
    if (request.method === 'POST') {
      const chunks = [];
      for await (const chunk of request) chunks.push(chunk);
      const posted = JSON.parse(Buffer.concat(chunks).toString('utf8'));
      if (posted.email !== email || posted.password !== password) {
        return json(response, 401, {
          error: { code: 'INVALID_CREDENTIALS', message: posted.password },
        });
      }
      assert.equal(request.headers.origin, origin);
      assert.equal(posted.rememberMe, undefined);
      return json(
        response,
        200,
        { user: account },
        {
          'Set-Cookie': [
            `session_id=${proof}; HttpOnly; Path=/`,
            'dont_remember=1; Path=/; SameSite=Lax',
            'private_cookie=1; Path=/non-api',
            'insecure_secure_cookie=1; Secure; Path=/',
            'expired_cookie=1; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Path=/',
            'domain_cookie=1; Domain=example.invalid; Path=/',
          ],
        },
      );
    }
    if (request.method === 'DELETE') {
      return authenticated
        ? json(response, 200, { signedOut: true })
        : json(response, 401, { code: 'UNAUTHENTICATED' });
    }
  }
  if (!rows) return json(response, 404, {});
  if (resource === 'categories') {
    return json(response, 200, {
      items: [{ id: 1, kind, parentId: null, name: 'Fixture', description: null }],
    });
  }
  if (resource === 'mine') {
    if (!authenticated) return json(response, 401, { code: 'UNAUTHENTICATED' });
    const beforeId = url.searchParams.get('beforeId');
    const items = [...rows.values()]
      .filter((r) => r.author.id === account.id && (beforeId === null || r.id < Number(beforeId)))
      .sort((a, b) => b.id - a.id)
      .map(summary);
    return json(response, 200, { items, nextBeforeId: null });
  }
  if (resource === 'latest') return json(response, 200, { items: [summary(rows.get(1))] });
  if (resource === 'resources' && request.method === 'POST') {
    assert.equal(request.headers.origin, origin);
    if (!authenticated) return json(response, 401, { code: 'UNAUTHENTICATED' });
    if (rejectTerms) return json(response, 403, { code: 'TERMS_NOT_ACCEPTED' });
    writes++;
    const chunks = [];
    for await (const chunk of request) chunks.push(chunk);
    const { categoryId, ...posted } = JSON.parse(Buffer.concat(chunks).toString('utf8'));
    const detail = {
      ...posted,
      kind,
      id: nextId++,
      createdAt: null,
      author: account,
      category: { id: categoryId, name: 'Fixture' },
    };
    rows.set(detail.id, detail);
    if (loseReply === 'publish') {
      loseReply = undefined;
      return response.destroy();
    }
    return json(response, 201, detail);
  }
  if (resource === 'resources' && id !== undefined) {
    const found = rows.get(Number(id));
    if (id === '8') {
      return json(response, 302, {}, { Location: `${origin}/unexpected-redirect-target` });
    }
    if (id === '9') {
      return json(response, 200, { ...rows.get(1), id: 9, xml: '<blueData/>' });
    }
    if (request.method === 'DELETE') {
      assert.equal(request.headers.origin, origin);
      if (!authenticated || (found && found.author.id !== account.id)) {
        return json(response, 403, { code: 'FORBIDDEN' });
      }
      if (!found) return json(response, 410, { code: 'RESOURCE_REMOVED' });
      writes++;
      rows.delete(Number(id));
      if (loseReply === 'remove') {
        loseReply = undefined;
        return response.destroy();
      }
      return json(response, 200, { kind, id: Number(id), removed: true });
    }
    return found ? json(response, 200, found) : json(response, 404, {});
  }
  return json(response, 200, { items: [summary(rows.get(1))], nextBeforeId: null });
}

before(async () => {
  server = createServer((request, response) => {
    route(request, response).catch((error) => {
      response.destroy();
      // Fail the fixture rather than accidentally passing on a generic service error.
      queueMicrotask(() => {
        throw error;
      });
    });
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  origin = `http://127.0.0.1:${server.address().port}`;
  root = await mkdtemp(join(tmpdir(), 'blue-share-fixture-'));
  helperPath = await buildLibraryHelper(join(root, 'helper'), { fixtureOrigin: origin });
});

after(async () => {
  if (server?.listening) {
    server.closeAllConnections();
    await new Promise((resolve) => server.close(resolve));
  }
  if (root) await rm(root, { force: true, recursive: true });
});

test('returns a committed import when only the subsequent snapshot fails', async () => {
  const file = join(root, 'repository.cjs');
  const { outputFiles } = await bundleLibrarySource(
    { entryPoints: ['rust/libraries/share-repository.ts'] },
    file,
  );
  await writeFile(file, outputFiles[0].contents);
  const { shareRepository } = createRequire(import.meta.url)(file);
  let inserted = 0;
  const repository = shareRepository({
    async getSnapshot() {
      if (inserted) throw new Error('refresh unavailable');
      return { contentRevision: 12 };
    },
    async importResource({ displayName }) {
      inserted++;
      return {
        item: { id: 'item', displayName, revision: 1 },
        folder: { id: 'folder', displayName: 'Imported Instruments' },
      };
    },
  });
  const result = await repository.importStandaloneResource(
    'instrument',
    kinds[0][3],
    1,
    'Remote Name',
  );
  assert.equal(inserted, 1);
  assert.equal(result.ok, true);
  assert.equal(result.value.contentRevision, 13);
  assert.equal(result.value.affectedNodes[0].nodeId, 'item');
});

async function openHelper(t, paths) {
  const directory = paths ?? (await mkdtemp(join(root, 'profile-')));
  const database = join(directory, 'library.sqlite');
  const state = join(directory, 'state.json');
  const child = spawn(
    process.execPath,
    [helperPath, '--database', database, '--legacy', join(directory, 'legacy'), '--state', state],
    { cwd: directory, env: { ...process.env, NODE_OPTIONS: '', NODE_PATH: '' } },
  );
  const output = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  let stderr = '';
  child.stderr.setEncoding('utf-8').on('data', (chunk) => {
    stderr += chunk;
  });
  const exited = once(child, 'close');
  t.after(async () => {
    child.kill();
    await exited;
  });
  let id = 0;
  async function send(operation, ...args) {
    child.stdin.write(JSON.stringify({ version: 1, id: ++id, operation, args }) + '\n');
    const line = await output.next();
    assert.equal(line.done, false, stderr);
    const reply = JSON.parse(line.value);
    assert.equal(reply.id, id);
    assert.equal(reply.ok, true, reply.error);
    return reply.value;
  }
  async function share(type, fields = {}) {
    const reply = await send('share', { type, ...fields });
    return reply.type === 'response' ? reply.value : { error: reply.value };
  }
  const close = async () => {
    await send('close');
    assert.deepEqual(await exited, [0, null]);
  };
  const open = await share('open');
  assert.equal(open.value.state, 'signedOut');
  return { share, send, close, directory, database, state, stderr: () => stderr };
}

if (process.env.BLUE_SHARE_GPUI_TEST === '1') {
  test('imports from the GPUI dialog without touching project history', async () => {
    const child = spawn(
      'cargo',
      [
        'test',
        '--locked',
        '--features',
        'gpui-kit/test-support',
        'share_catalog_into_sqlite_leaves_project_untouched',
        '--',
        '--ignored',
        '--nocapture',
      ],
      {
        cwd: join(process.cwd(), 'apps', 'blue-gpui'),
        env: {
          ...process.env,
          BLUE_SHARE_TEST_NODE: process.execPath,
          BLUE_SHARE_TEST_HELPER: helperPath,
        },
        stdio: ['ignore', 'pipe', 'inherit'],
      },
    );
    let output = '';
    child.stdout.setEncoding('utf8').on('data', (data) => {
      output += data;
    });
    assert.deepEqual(await once(child, 'close'), [0, null], output);
    assert.match(output, /1 passed/, output);
  });
}

async function signIn(share) {
  const login = await share('signIn', { email, password });
  assert.equal(login.type, 'account');
  assert.deepEqual(login.value.user, account);
  return login;
}

test('browses, imports, publishes and manages all three kinds through a disposable profile', async (t) => {
  const host = await openHelper(t);
  const { share, send, close, directory } = host;
  const ids = [];
  for (const [kind, , folderName, xml] of kinds) {
    const categories = await share('categories', { kind });
    assert.deepEqual(categories.value, [
      { id: 1, kind, parentId: null, name: 'Fixture', description: null },
    ]);
    assert.equal((await share('latest', { kind })).value.items[0].id, 1);
    assert.equal(
      (await share('list', { kind, categoryId: 1, beforeId: null })).value.items[0].id,
      1,
    );
    const key = { kind, id: 1 };
    assert.deepEqual((await share('detail', { key })).value, summary(resources.get(kind).get(1)));
    const imported = (await share('import', { key })).value;
    const rootNode = await send('getRoot', kind);
    const [folder] = await send('listChildren', rootNode.id);
    assert.equal(folder.displayName, folderName);
    const [item] = await send('listChildren', folder.id);
    assert.equal(imported.nodeId, item.id);
    assert.equal(imported.displayName, item.displayName);
    assert.equal((await send('getItemPayload', item.id)).payloadXml, xml);
    ids.push({ kind, item });
  }
  await signIn(share);
  for (const { kind, item } of ids) {
    const { value: prepared } = await share('prepare', {
      kind,
      nodeId: item.id,
      expectedRevision: item.revision,
    });
    assert.equal(prepared.name, item.displayName);
    assert.equal(prepared.kind, kind);
    assert.ok(prepared.byteLength > 0);
    assert.equal(prepared.xml, undefined);
    const posted = await share('publish', {
      sourceToken: prepared.sourceToken,
      name: 'Published fixture',
      categoryId: 1,
      description: 'Review text',
    });
    assert.equal(posted.type, 'published');
    assert.equal(posted.value.xml, undefined);
    assert.deepEqual(posted.value.author, account);
    const mine = await share('mine', { kind, beforeId: null });
    assert.deepEqual(mine.value.items, [posted.value]);
    const key = { kind, id: posted.value.id };
    assert.deepEqual((await share('remove', { key })).value, {
      ...key,
      removed: true,
      alreadyRemoved: false,
    });
    assert.equal((await share('remove', { key })).value.alreadyRemoved, true);
  }
  assert.equal((await share('close')).type, 'closed');
  assert.equal((await share('account')).error.code, 'closed');
  assert.deepEqual((await share('open')).value.user, account);
  assert.deepEqual((await share('signOut')).value, {
    signedOut: true,
    remoteRevocationConfirmed: true,
  });
  assert.equal((await share('account')).value.state, 'signedOut');
  await close();
  const reopened = await openHelper(t, directory);
  for (const { item } of ids) assert.equal((await reopened.send('getNode', item.id)).id, item.id);
  assert.equal(
    (await reopened.share('mine', { kind: 'effect', beforeId: null })).error.status,
    401,
  );
  await reopened.close();
  assert.ok(requests.some(({ cookie }) => cookie.includes('dont_remember=1')));
  for (const { cookie } of requests) {
    assert.doesNotMatch(
      cookie,
      /private_cookie|insecure_secure_cookie|expired_cookie|domain_cookie/,
    );
  }
  for (const contents of [
    await readFile(host.state),
    await readFile(host.database),
    host.stderr(),
  ]) {
    assert.doesNotMatch(
      contents.toString(),
      /fixture-proof|non-secret fixture only|fixture@example\.invalid/,
    );
  }
});

test('rejects missing authority, wrong ownership, invalid XML, stale sources and redirects', async (t) => {
  const { share, send } = await openHelper(t);
  const kind = 'instrument';
  const key = { kind, id: 1 };
  const startWrites = writes;
  const denied = await share('signIn', { email, password: 'Never echoed on failure' });
  assert.equal(denied.error.status, 401);
  assert.doesNotMatch(JSON.stringify(denied), /Never echoed/);
  assert.equal((await share('remove', { key })).error.status, 401);
  assert.equal(
    (await share('prepare', { kind, nodeId: 'bogus', expectedRevision: 1 })).error.status,
    401,
  );
  await signIn(share);
  assert.equal((await share('remove', { key })).error.status, 403);
  assert.equal((await share('detail', { key: { kind, id: 8 } })).error.status, 302);
  assert.equal(redirectHits, 0);
  assert.equal((await share('import', { key: { kind, id: 9 } })).error.code, 'validation_failed');
  assert.equal((await send('getSnapshot')).contentRevision, 0);
  const { value: imported } = await share('import', { key });
  const fields = { kind, nodeId: imported.nodeId, expectedRevision: 1 };
  const { value: first } = await share('prepare', fields);
  assert.equal((await share('reset')).type, 'reset');
  const publish = (sourceToken) =>
    share('publish', { sourceToken, categoryId: 1, name: 'Fixture', description: null });
  assert.equal((await publish(first.sourceToken)).error.code, 'invalid_source_token');
  const { value: second } = await share('prepare', fields);
  const { value: third } = await share('prepare', fields);
  assert.equal((await publish(second.sourceToken)).error.code, 'invalid_source_token');
  rejectTerms = true;
  try {
    assert.equal((await publish(third.sourceToken)).error.code, 'TERMS_NOT_ACCEPTED');
  } finally {
    rejectTerms = false;
  }
  await send('renameNode', imported.nodeId, 1, 'Changed by other editor');
  assert.equal((await publish(third.sourceToken)).error.code, 'stale_source');
  assert.equal(writes, startWrites);
});

test('keeps uncertain writes fenced through close and reopen until My Submissions reconciliation', async (t) => {
  const { share } = await openHelper(t);
  const kind = 'effect';
  await signIn(share);
  const { value: imported } = await share('import', { key: { kind, id: 1 } });
  const prepare = { kind, nodeId: imported.nodeId, expectedRevision: 1 };
  const { value: source } = await share('prepare', prepare);
  const publish = {
    sourceToken: source.sourceToken,
    categoryId: 1,
    name: 'Ambiguous',
    description: null,
  };
  const startWrites = writes;
  loseReply = 'publish';
  assert.equal((await share('publish', publish)).error.outcome, 'unknown');
  assert.equal((await share('publish', publish)).error.code, 'reconciliation_required');
  await share('close');
  await share('open');
  assert.equal((await share('prepare', prepare)).error.code, 'reconciliation_required');
  await share('mine', { kind: 'instrument', beforeId: null });
  assert.equal((await share('prepare', prepare)).error.code, 'reconciliation_required');
  const { value: mine } = await share('mine', { kind, beforeId: null });
  assert.equal(mine.items[0].name, 'Ambiguous');
  assert.equal((await share('prepare', prepare)).type, 'prepared');
  const key = { kind, id: mine.items[0].id };
  loseReply = 'remove';
  assert.equal((await share('remove', { key })).error.outcome, 'unknown');
  assert.equal((await share('remove', { key })).error.code, 'reconciliation_required');
  assert.deepEqual((await share('mine', { kind, beforeId: null })).value.items, []);
  assert.equal((await share('remove', { key })).value.alreadyRemoved, true);
  assert.equal(writes, startWrites + 2);
});
