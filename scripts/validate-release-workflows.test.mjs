import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { parse } from 'yaml';
import { checkDesktopWorkflow } from './validate-release-workflows.mjs';

const originals = new Map();
function workflow(name) {
  if (!originals.has(name))
    originals.set(
      name,
      parse(
        readFileSync(new URL('../.github/workflows/' + name + '.yml', import.meta.url), 'utf8'),
      ),
    );
  return structuredClone(originals.get(name));
}

function rejected(name, code, mutate) {
  const draft = workflow(name);
  mutate(draft);
  assert.ok(
    checkDesktopWorkflow(name, draft).some((check) => !check.ok && check.code === code),
    name + ' should reject ' + code,
  );
}

const packages = 'desktop-packages';
const checks = 'desktop-checks';
const audio = 'audio-clip-correctness';
const lanes = ['pr', 'develop', checks, packages, audio];

test('the committed branch workflows and both desktop lanes satisfy the tester contract', () => {
  for (const name of lanes) {
    assert.deepEqual(
      checkDesktopWorkflow(name, workflow(name)).filter((check) => !check.ok),
      [],
    );
  }
});

test('each entry point covers the same three branches and invokes both lanes', () => {
  for (const name of ['pr', 'develop']) {
    rejected(name, 'DESKTOP_TRIGGER', (draft) => {
      draft.on[name === 'pr' ? 'pull_request' : 'push'].branches.pop();
    });
    for (const id of ['checks', 'installers']) {
      for (const change of [
        { if: 'false' },
        { needs: id === 'checks' ? 'installers' : 'checks' },
        { strategy: { matrix: { repeat: [1, 2] } } },
        { 'continue-on-error': true },
      ]) {
        rejected(name, 'DESKTOP_CALL', (draft) => Object.assign(draft.jobs[id], change));
      }
      rejected(name, 'DESKTOP_CALL', (draft) => {
        draft.jobs.duplicate = draft.jobs[id];
      });
    }
    rejected(name, 'DESKTOP_TRIGGER', (draft) => {
      draft.on.push = {};
    });
  }
  rejected('pr', 'DESKTOP_TRIGGER', (draft) => {
    draft.on.pull_request_target = {};
  });
  rejected('develop', 'DESKTOP_TRIGGER', (draft) => {
    delete draft.on.workflow_dispatch;
  });
  for (const name of [checks, packages]) {
    rejected(name, 'DESKTOP_TRIGGER', (draft) => {
      draft.on.push = {};
    });
  }
});

test('job permissions, signing credentials, environments and publishing cannot leak into test lanes', () => {
  for (const name of lanes) {
    for (const [code, change] of [
      ['DESKTOP_PERMISSIONS', { permissions: { contents: 'write' } }],
      ['DESKTOP_NO_RELEASE', { environment: { name: 'release' } }],
      ['DESKTOP_NO_RELEASE', { secrets: 'inherit' }],
      ['DESKTOP_NO_RELEASE', { env: { CSC_LINK: 'private' } }],
      ['DESKTOP_NO_RELEASE', { steps: [{ run: 'gh release create v1.2.3' }] }],
    ]) {
      rejected(name, code, (draft) => {
        draft.jobs.extra = change;
      });
    }
  }
});

test('each check job must run and failures must block success on all required platforms', () => {
  for (const id of ['parity', 'reference', 'physical-midi', 'gpui', 'gpui-cross-platform']) {
    for (const change of [{ if: false }, { 'continue-on-error': true }]) {
      rejected(checks, 'DESKTOP_CHECKS', (draft) => Object.assign(draft.jobs[id], change));
    }
  }
  for (const id of ['reference', 'physical-midi', 'gpui-cross-platform']) {
    rejected(checks, 'DESKTOP_CHECKS', (draft) => {
      draft.jobs[id].strategy.matrix.os.splice(1, 1);
    });
  }
});

function requireCommand(name, code, job, fragment) {
  for (const change of [
    (step) => {
      step.run = step.run.replace(fragment, 'echo skipped');
    },
    (step) => {
      step.if = false;
    },
    (step) => {
      step['continue-on-error'] = true;
    },
  ]) {
    rejected(name, code, (draft) => {
      const step = job(draft).steps.find((entry) => entry.run?.includes(fragment));
      assert.ok(step, fragment);
      change(step);
    });
  }
}

test('required checks cannot be dropped or made optional while keeping setup steps', () => {
  for (const [id, command] of [
    ['reference', 'pnpm test'],
    ['reference', 'pnpm lint'],
    ['parity', 'pnpm rust:verify'],
    ['parity', 'pnpm rust:libraries:test'],
    ['physical-midi', 'physical-midi midi::'],
    ['physical-midi', 'physical-midi -- engine::'],
    ['gpui', 'workbench::midi::'],
    ['gpui', 'ui-verify'],
    ['gpui-cross-platform', 'cargo test --locked --bin Blue'],
    ['gpui-cross-platform', 'gpui-kit/test-support -- --exact'],
  ]) {
    requireCommand(checks, 'DESKTOP_CHECKS', (draft) => draft.jobs[id], command);
  }
});

test('Linux and Windows lint all default targets and the Blue zoom probe binary', () => {
  const probe = '--bin Blue --features zoom-probe,gpui-kit/test-support';
  for (const platform of ['Linux', 'Windows']) {
    for (const [from, to] of [
      ['--all-targets -- -D warnings', '--bin Blue -- -D warnings'],
      [probe, '--bin Blue --features zoom-probe'],
      [probe, '--bin Blue --features gpui-kit/test-support'],
      [probe, '--tests --features zoom-probe,gpui-kit/test-support'],
    ]) {
      rejected(checks, 'DESKTOP_CHECKS', (draft) => {
        const step = draft.jobs['gpui-cross-platform'].steps.find(
          (entry) => entry.if?.includes(platform) && entry.run?.includes(from),
        );
        assert.ok(step, platform + ' ' + from);
        step.run = step.run.replace(from, to);
      });
    }
  }
});

test('Windows lint and headless steps cannot be dropped or made optional', () => {
  const windows = (draft) =>
    draft.jobs['gpui-cross-platform'].steps.filter((step) =>
      step.if?.includes('steps.desktop_build.outcome'),
    );
  assert.equal(windows(workflow(checks)).length, 3);
  rejected(checks, 'DESKTOP_CHECKS', (draft) => {
    const steps = draft.jobs['gpui-cross-platform'].steps;
    steps.unshift(...steps.splice(steps.indexOf(windows(draft)[0]), 1));
  });
  for (const index of [0, 1, 2]) {
    for (const change of [{ run: 'echo skipped' }, { 'continue-on-error': true }, { if: false }]) {
      rejected(checks, 'DESKTOP_CHECKS', (draft) => Object.assign(windows(draft)[index], change));
    }
  }
});

test('Windows loopback keeps the reviewed client, probe, test and cleanup linked', () => {
  const job = (draft) => draft.jobs.acoustic;
  for (const fragment of [
    'bash apps/blue-gpui/packaging/zmq.sh windows-x64',
    '--probe-csound --json',
    '--test loopback_tcp',
    'Get-Process',
  ]) {
    requireCommand(audio, 'WINDOWS_LOOPBACK', job, fragment);
  }
  for (const id of ['build_audio', 'loopback_client', 'loopback_probe']) {
    rejected(audio, 'WINDOWS_LOOPBACK', (draft) => {
      job(draft).steps.find((step) => step.id === id).id = 'renamed';
    });
  }
  for (const change of [{ 'working-directory': '.' }, { env: {} }]) {
    rejected(audio, 'WINDOWS_LOOPBACK', (draft) => {
      Object.assign(
        job(draft).steps.find((step) => step.run?.includes('--test loopback_tcp')),
        change,
      );
    });
  }
});

// Exercise the actual GitHub Bash steps with synthetic libtest output and no build.
function cargoResult(step, output, status = 0) {
  const cwd = mkdtempSync(join(tmpdir(), 'blue-workflow-'));
  try {
    const stub = 'cargo() { printf "%s\\n" "$RESULT"; return "$STATUS"; }\n';
    const run = spawnSync('bash', ['-eo', 'pipefail', '-c', stub + step.run], {
      cwd,
      encoding: 'utf8',
      env: {
        PATH: process.env.PATH,
        RUNNER_TEMP: '.',
        GITHUB_STEP_SUMMARY: 'summary',
        RESULT: output,
        STATUS: String(status),
      },
    });
    assert.ifError(run.error);
    if (run.status === 0) {
      const summary = readFileSync(join(cwd, 'summary'), 'utf8');
      assert.ok(summary.includes(output.split('\n').at(-1)));
      for (const line of output.split('\n').filter((line) => line.includes('... ignored'))) {
        assert.ok(summary.includes(line));
      }
    }
    return run.status;
  } finally {
    rmSync(cwd, { recursive: true, force: true });
  }
}

test('Windows headless results require an unfiltered run and report the counts', () => {
  const { steps } = workflow(checks).jobs['gpui-cross-platform'];
  const full = steps.find((step) => step.run?.includes('cargo test --locked --bin Blue |'));
  assert.match(full.if, /runner\.os == 'Windows'/);
  const summary = 'test result: ok. 10 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out;';
  assert.equal(
    cargoResult(
      full,
      'test device ... ignored, requires speakers\ntest manual ... ignored, requires SDK\n' +
        summary,
    ),
    0,
  );
  assert.notEqual(cargoResult(full, summary, 1), 0);
  assert.notEqual(cargoResult(full, summary.replace('10 passed', '0 passed')), 0);
  assert.notEqual(cargoResult(full, summary.replace('0 filtered', '7 filtered')), 0);
});

test('Windows loopback requires both named ignored cases to run serially and pass', () => {
  const { steps } = workflow('audio-clip-correctness').jobs.acoustic;
  const loop = steps.find((step) => step.run?.includes('--test loopback_tcp'));
  assert.match(loop.run, /--ignored --exact --test-threads=1/);
  const source = readFileSync(
    new URL('../rust/crates/blue-host/tests/loopback_tcp.rs', import.meta.url),
    'utf8',
  );
  const names = Array.from(source.matchAll(/^fn (loopback_tcp_\w+)\(\)/gm), ([, name]) => name);
  assert.equal(names.length, 2);
  const output = names.map((name) => 'test ' + name + ' ... ok');
  output.push('test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;');
  const passed = output.join('\r\n');
  assert.equal(cargoResult(loop, passed), 0);
  assert.notEqual(cargoResult(loop, passed, 1), 0);
  assert.notEqual(cargoResult(loop, passed.replace('2 passed', '0 passed')), 0);
  for (const name of names) assert.notEqual(cargoResult(loop, passed.replace(name, 'other')), 0);
  assert.notEqual(cargoResult(loop, passed.replace('... ok', '... ignored')), 0);
});

function packageJob(draft) {
  return Object.values(draft.jobs).find((job) => job.strategy?.matrix?.include);
}

test('package each target on its reviewed runner with the matrix target ID', () => {
  for (const [target, replacement] of [
    ['macos-arm64', 'macos-15'],
    ['windows-x64', 'windows-latest'],
    ['linux-x64', 'ubuntu-latest'],
  ]) {
    rejected(packages, 'DESKTOP_MATRIX', (draft) => {
      const rows = Object.values(draft.jobs).flatMap((job) => job.strategy?.matrix.include ?? []);
      rows.find((row) => row['target-id'] === target)['runs-on'] = replacement;
    });
  }
  rejected(packages, 'DESKTOP_MATRIX', (draft) => {
    for (const id of ['package', 'package-linux']) draft.jobs[id].env.TARGET_ID = 'linux-x64';
  });
});

test('retain the macOS deployment target and isolate caches when runner images change', () => {
  requireCommand(
    packages,
    'DESKTOP_BUILD_ENVIRONMENT',
    packageJob,
    'MACOSX_DEPLOYMENT_TARGET=15.0',
  );
  rejected(packages, 'DESKTOP_BUILD_ENVIRONMENT', (draft) => {
    const cache = packageJob(draft).steps.find((step) => step.uses?.startsWith('actions/cache@'));
    cache.with.key = cache.with.key.replace('${{ matrix.runs-on }}-', '');
  });
});

test('the target matrix, release payload and installer verification are required', () => {
  rejected(packages, 'DESKTOP_MATRIX', (draft) => {
    packageJob(draft).strategy.matrix.include[0]['target-id'] = 'macos-x64';
  });
  rejected(packages, 'DESKTOP_MATRIX', (draft) => {
    packageJob(draft).strategy.matrix.include[0]['runs-on'] = 'ubuntu-24.04';
  });
  rejected(packages, 'DESKTOP_VERSION', (draft) => {
    delete packageJob(draft).steps.find((step) => step.env?.PR_NUMBER).env.PR_NUMBER;
  });
  rejected(packages, 'DESKTOP_VERSION', (draft) => {
    const step = packageJob(draft).steps.find((entry) => entry.env?.PR_NUMBER);
    step.run = step.run.replace('pr$PR_NUMBER-$suffix', 'pr$PR_NUMBER');
  });
  for (const script of [
    '@blue/engine-native build',
    'mvn -q',
    'quarto render',
    '/packaging/appimage-tools.sh',
    '@blue/engine-native verify',
    'gpui build',
    '/packaging/zmq.sh',
    '/packaging/stage.sh',
    '/packaging/installers.sh',
  ]) {
    requireCommand(packages, 'DESKTOP_BUILD', packageJob, script);
  }
});

test('only the AppImage input step receives the read-only token for GitHub asset requests', () => {
  const steps = packageJob(workflow(packages)).steps;
  assert.deepEqual(
    steps.filter((step) => step.env?.GH_TOKEN).map((step) => [step.run, step.env.GH_TOKEN]),
    [['bash apps/blue-gpui/packaging/appimage-tools.sh', '${{ github.token }}']],
  );
});

test('AppImage checks require only a successful Linux package and respect cancellation', () => {
  for (const change of [
    { needs: 'package' },
    { needs: ['package-linux', 'package'] },
    { if: 'always()' },
    { 'continue-on-error': true },
    { strategy: { matrix: { repeat: [1, 2] } } },
  ]) {
    rejected(packages, 'DESKTOP_APPIMAGE_COMPATIBILITY', (draft) => {
      Object.assign(draft.jobs['linux-compatibility'], change);
    });
  }
  rejected(packages, 'DESKTOP_APPIMAGE_COMPATIBILITY', (draft) => {
    draft.jobs['package-linux'].strategy.matrix.include.push(
      draft.jobs.package.strategy.matrix.include.pop(),
    );
  });
  for (const change of [{ needs: 'package' }, { 'continue-on-error': true }, { steps: [] }]) {
    rejected(packages, 'DESKTOP_MATRIX', (draft) =>
      Object.assign(draft.jobs['package-linux'], change),
    );
  }
});

test('every installer has its own direct, success-only, required upload', () => {
  for (const extension of ['dmg', 'exe', 'AppImage', 'deb']) {
    for (const change of [
      (step) => {
        step.if = 'always()';
      },
      (step) => {
        step.uses = 'actions/upload-artifact@v6';
      },
      (step) => {
        delete step.with.overwrite;
      },
      (step) => {
        step.with.archive = true;
      },
      (step) => {
        step.with['if-no-files-found'] = 'warn';
      },
      (step) => {
        step.with.path = 'dist/testers/*';
      },
    ]) {
      rejected(packages, 'DESKTOP_ARTIFACT', (draft) => {
        change(packageJob(draft).steps.find((step) => step.with?.path?.endsWith('.' + extension)));
      });
    }
  }
});
