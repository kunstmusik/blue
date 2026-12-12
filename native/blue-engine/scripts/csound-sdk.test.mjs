import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdir, mkdtemp, readFile, realpath, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

test('desktop configuration rediscovers a moved SDK and rejects stale or incompatible headers', async (t) => {
  const root = await mkdtemp(join(tmpdir(), 'blue-csound-sdk-'));
  t.after(() => rm(root, { recursive: true, force: true }));
  const module = fileURLToPath(new URL('../cmake/CsoundSdk.cmake', import.meta.url)).replaceAll(
    '\\',
    '/',
  );
  await writeFile(
    join(root, 'CMakeLists.txt'),
    [
      'cmake_minimum_required(VERSION 3.21)',
      'project(DetectSdk NONE)',
      'set(CMAKE_FIND_ROOT_PATH "${CMAKE_CURRENT_SOURCE_DIR}/sdk")',
      'set(CMAKE_FIND_ROOT_PATH_MODE_INCLUDE ONLY)',
      'set(CMAKE_INCLUDE_PATH /first /second)',
      `include("${module}")`,
      'file(WRITE "${CMAKE_BINARY_DIR}/detected" "${BLUE_CSOUND_INCLUDE_DIR}")',
    ].join('\n'),
  );
  const build = join(root, 'build');
  const configure = (required = true) =>
    spawnSync(
      'cmake',
      ['-S', root, '-B', build, '-DBLUE_REQUIRE_CSOUND_SDK=' + (required ? 'ON' : 'OFF')],
      { encoding: 'utf8' },
    );
  for (const location of ['first', 'second']) {
    const include = join(root, 'sdk', location);
    await mkdir(include, { recursive: true });
    await writeFile(join(include, 'csdl.h'), '');
    await writeFile(join(include, 'version.h'), '#define CS_VERSION (7)\n');
    const result = configure();
    assert.equal(result.status, 0, result.stderr);
    // CMake can expand an 8.3 alias in the Windows temporary directory.
    const detected = await readFile(join(build, 'detected'), 'utf8');
    assert.equal(await realpath(detected), await realpath(include));
    await rm(include, { recursive: true });
  }
  assert.match(configure().stderr, /Desktop playback requires the Csound 7 plugin SDK/);
  assert.equal(configure(false).status, 0);
  const incompatible = join(root, 'sdk', 'first');
  await mkdir(incompatible);
  await writeFile(join(incompatible, 'csdl.h'), '');
  await writeFile(join(incompatible, 'version.h'), '#define CS_VERSION (6)\n');
  assert.match(configure().stderr, /Desktop playback requires the Csound 7 plugin SDK/);
});
