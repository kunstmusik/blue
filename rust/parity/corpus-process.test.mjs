import assert from 'node:assert/strict';
import test from 'node:test';
import { runCorpus } from './corpus-process.mjs';

const large = 'α漢🎵'.repeat(300_000);
const probe = (source, input = '', limits) =>
  runCorpus(process.execPath, ['-e', source], input, limits);

test('native corpus drains both pipes before a large UTF-8 input reaches EOF', async () => {
  const result = await probe(
    `process.stderr.write('e'.repeat(1024 * 1024), () => {
      process.stdout.write(' '.repeat(1024 * 1024), () => {
        let text = '';
        process.stdin.setEncoding('utf8');
        process.stdin.on('data', part => text += part);
        process.stdin.on('end', () => process.stdout.write(JSON.stringify({ saved: text })));
      });
    });`,
    large,
    { timeout: 15_000 },
  );
  assert.ok(result.saved === large);
});

test('native corpus accepts silent replacement checks', async () => {
  await runCorpus(process.execPath, ['-e', 'process.stdin.resume()', '--', '--replacements'], '[]');
});

test('native corpus rejects the wrong response mode and invalid UTF-8', async () => {
  await assert.rejects(
    runCorpus(process.execPath, ['-e', "process.stdout.write('{}')", '--', '--replacements'], ''),
    /Unexpected native replacement output/,
  );
  await assert.rejects(
    probe('process.stdout.write(Buffer.from([34, 255, 34]))'),
    /Invalid native corpus JSON/,
  );
});

test('native corpus rejects an early exit even with valid JSON', async () => {
  await assert.rejects(probe("process.stdout.write('{}')", large), /Native corpus/);
});

test('native corpus reports nonzero exits and partial JSON without leaking project text', async () => {
  await assert.rejects(probe("process.stderr.write('private'); process.exitCode = 7"), {
    message: 'Native corpus failed (7)',
  });
  await assert.rejects(probe(`process.stdout.write('{"private":')`), {
    message: 'Invalid native corpus JSON',
  });
});

test('native corpus bounds stdout and stderr in bytes', async () => {
  for (const stream of ['stdout', 'stderr']) {
    await assert.rejects(
      probe(`process.${stream}.write('α'.repeat(600))`, '', { maxBuffer: 1024 }),
      /ERR_CHILD_PROCESS_STDIO_MAXBUFFER/,
    );
  }
});

test('native corpus terminates a stalled reader', async () => {
  await assert.rejects(
    probe(
      `setTimeout(() => {
        process.stdin.on('end', () => process.stdout.write('{}'));
        process.stdin.resume();
      }, 5000);`,
      large,
      { timeout: 250 },
    ),
    /Native corpus failed \(SIGKILL\)/,
  );
});

test('native corpus rejects a missing executable', async () => {
  await assert.rejects(runCorpus(process.execPath + '.missing', [], large), /ENOENT/);
});
