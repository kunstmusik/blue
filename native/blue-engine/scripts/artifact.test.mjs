import assert from 'node:assert/strict';
import { mkdtemp, readdir, readFile, rm, stat, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { copyExecutableAtomically } from './artifact.mjs';

test('copyExecutableAtomically replaces the executable and leaves no temporary files', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'blue-engine-artifact-test-'));
  try {
    const src1 = join(dir, 'src1');
    const src2 = join(dir, 'src2');
    const dest = join(dir, 'src-dest');
    await writeFile(src1, 'binary-v1');
    await writeFile(src2, 'binary-v2');

    await copyExecutableAtomically(src1, dest);
    const firstStat = await stat(dest);
    assert.equal(await readFile(dest, 'utf8'), 'binary-v1');

    await copyExecutableAtomically(src2, dest);
    const secondStat = await stat(dest);
    assert.equal(await readFile(dest, 'utf8'), 'binary-v2');
    if (process.platform !== 'win32') {
      assert.equal(firstStat.mode & 0o111, 0o111);
      assert.equal(secondStat.mode & 0o111, 0o111);
    }
    if (process.platform === 'darwin') {
      assert.notEqual(secondStat.ino, firstStat.ino);
    }

    const remaining = await readdir(dir);
    assert.deepEqual(remaining.sort(), ['src-dest', 'src1', 'src2']);
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});
