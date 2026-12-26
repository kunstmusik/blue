import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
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
const lanes = ['pr', 'develop', checks, packages];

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
    rejected(name, 'DESKTOP_CALL', (draft) => {
      Object.values(draft.jobs).find((job) => job.uses?.endsWith('desktop-packages.yml')).if =
        'false';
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

function packageJob(draft) {
  return Object.values(draft.jobs).find((job) => job.strategy?.matrix?.include);
}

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
