// Keep both output pipes draining while the native reader waits for stdin EOF.
// The synchronous process runner can stall on large projects on macOS.
import { execFile } from 'node:child_process';
import { pipeline } from 'node:stream/promises';

function* chunks(input) {
  const bytes = Buffer.from(input);
  const size = 64 * 1024;
  for (let offset = 0; offset < bytes.length; offset += size) {
    yield bytes.subarray(offset, offset + size);
  }
}

export async function runCorpus(
  executable,
  args,
  input,
  { maxBuffer = 64 * 1024 * 1024, timeout = 120_000 } = {},
) {
  const { promise, resolve, reject } = Promise.withResolvers();
  const child = execFile(
    executable,
    args,
    { encoding: 'buffer', maxBuffer, timeout, killSignal: 'SIGKILL' },
    (error, stdout) => {
      // execFile errors can include stderr containing authored project text.
      if (error) reject(new Error(`Native corpus failed (${error.code ?? error.signal})`));
      else resolve(stdout);
    },
  );
  const sent = pipeline(chunks(input), child.stdin).catch(() => {
    child.kill('SIGKILL');
    throw new Error('Native corpus input pipe failed');
  });
  const [result, write] = await Promise.allSettled([promise, sent]);
  if (result.status === 'rejected') throw result.reason;
  if (write.status === 'rejected') throw write.reason;
  if (args.includes('--replacements')) {
    if (result.value.length) throw new Error('Unexpected native replacement output');
    return;
  }
  try {
    return JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(result.value));
  } catch {
    throw new Error('Invalid native corpus JSON');
  }
}
