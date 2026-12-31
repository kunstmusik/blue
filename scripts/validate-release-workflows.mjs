#!/usr/bin/env node
/**
 * Release workflow contract validator.
 *
 * Statically validates that the release workflow/action files declared
 * in this repository satisfy the release-workflow contract:
 *
 *   - .github/actions/setup-blue-build/action.yml exists and uses composite.
 *   - pr.yml and develop.yml call the read-only desktop workflows.
 *   - desktop-packages.yml builds the native GPUI matrix and uploads each
 *     installer only after successful package verification.
 *   - .github/workflows/release.yml:
 *       * triggered by release tags.
 *       * publishes unsigned native packages with exact versioned names.
 *       * validates the complete verified package manifest before publication.
 *       * references the protected `release` Environment only for publishing.
 *       * does not reference signing credentials or Azure OIDC.
 *       * final publisher job has `contents: write`.
 *   - packages/blue-app/electron-builder.yml:
 *       * disables macOS identity auto-discovery so local package scripts are
 *         unsigned by default too.
 *       * packages the shared runtime modules imported by main and preload.
 *
 * The validator is YAML-structural only. It removes full-line YAML comments
 * before checking required substrings/anchors so disabled matrix entries cannot
 * satisfy coverage checks.
 *
 * Usage: node scripts/validate-release-workflows.mjs
 */

import { existsSync, readFileSync } from 'node:fs';
import { resolve, join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isDeepStrictEqual } from 'node:util';
import { parse } from 'yaml';

const __dirname = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(__dirname, '..');

/** @typedef {{ ok: boolean, file: string, code: string, message: string }} Finding */

/** @type {Finding[]} */
const findings = [];
const isMain = process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url);

/**
 * @param {string} relPath
 * @returns {string}
 */
function readRepoFile(relPath) {
  const fullPath = join(repoRoot, relPath);
  if (!existsSync(fullPath)) {
    throw new Error(`Required file not found: ${relPath}`);
  }
  const text = readFileSync(fullPath, 'utf-8');
  if (!/\.ya?ml$/i.test(relPath)) {
    return text;
  }
  return text
    .split(/\r?\n/)
    .filter((line) => !/^\s*#/.test(line))
    .join('\n');
}

/**
 * @param {string} file
 * @param {string} needle
 * @param {string} code
 * @param {string} message
 */
function requireSubstring(file, needle, code, message) {
  const text = readRepoFile(file);
  if (!text.includes(needle)) {
    findings.push({ ok: false, file, code, message });
  } else {
    findings.push({ ok: true, file, code, message: `${message} (found: "${needle.trim()}")` });
  }
}

/**
 * @param {string} file
 * @param {RegExp} pattern
 * @param {string} code
 * @param {string} message
 */
function requireRegex(file, pattern, code, message) {
  const text = readRepoFile(file);
  if (!pattern.test(text)) {
    findings.push({ ok: false, file, code, message });
  } else {
    findings.push({ ok: true, file, code, message: `${message} (matched: ${pattern})` });
  }
}

/**
 * @param {string} file
 * @param {RegExp} pattern
 * @param {string} code
 * @param {string} message
 */
function forbidRegex(file, pattern, code, message) {
  const text = readRepoFile(file);
  if (pattern.test(text)) {
    findings.push({ ok: false, file, code, message });
  } else {
    findings.push({ ok: true, file, code, message });
  }
}

// === setup-blue-build action.yml ===
for (const file of [
  '.github/actions/setup-blue-build/action.yml',
  '.github/workflows/release.yml',
  '.github/workflows/appimage-compat.yml',
]) {
  const steps = readRepoFile(file).split(/^\s*- (?=name:|uses:)/m);
  const nodeSteps = steps.filter((step) => /uses: actions\/setup-node@/.test(step));
  const ok = nodeSteps.every((step) => /^\s*package-manager-cache: false\s*$/m.test(step));
  findings.push({
    ok,
    file,
    code: 'SETUP_NODE_NO_IMPLICIT_CACHE',
    message:
      'Node setup must disable implicit package-manager caching; pnpm may not be installed yet',
  });
}

requireSubstring(
  '.github/actions/setup-blue-build/action.yml',
  'using: composite',
  'SETUP_COMPOSITE',
  'setup-blue-build action must be a composite action',
);
forbidRegex(
  '.github/actions/setup-blue-build/action.yml',
  /actions\/checkout/,
  'SETUP_NO_CHECKOUT',
  'setup-blue-build must preserve the caller-selected checkout ref',
);
requireSubstring(
  '.github/actions/setup-blue-build/action.yml',
  'pnpm install --frozen-lockfile',
  'SETUP_FROZEN',
  'setup-blue-build must install from the lockfile',
);

// Both branch entry points delegate to the same read-only reusable workflows.
// Parse these as YAML so a commented step, another job or a second upload's
// settings cannot accidentally satisfy a missing requirement.
const loopbackAction = './.github/actions/verify-rust-loopback';
const branches = ['develop', 'main', 'codex/rust-gpui'];
const triggers = {
  pr: { pull_request: { branches } },
  develop: { push: { branches }, workflow_dispatch: null },
  'desktop-checks': { workflow_call: null },
  'audio-clip-correctness': {
    workflow_call: null,
    workflow_dispatch: null,
  },
  'desktop-packages': { workflow_call: null },
};

const linux = "runner.os == 'Linux'";
const windows = "runner.os == 'Windows'";

const exfatRefs = ["'refs/heads/codex/rust-gpui'", "'refs/heads/develop'"];

// Require the preflight before any commands that could touch a disk.
export function hasWindowsExfatPreflight(source) {
  const preflight = [
    'Set-StrictMode -Version Latest',
    "$ErrorActionPreference = 'Stop'",
    "if ($args.Count -or !$IsWindows -or $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or",
    "    $env:GITHUB_EVENT_NAME -cne 'push' -or",
    `    $env:GITHUB_REF -cnotin @(${exfatRefs.join(', ')}) -or`,
    "    $env:GITHUB_REPOSITORY -cne 'kunstmusik/blue' -or $env:BLUE_TEST_EXPORT_DIR) {",
    "    throw 'Expected a clean hosted Windows push on codex/rust-gpui or develop.'",
    '}',
    '',
  ].join('\n');
  return source
    .replaceAll('\r\n', '\n')
    .replace(/^(?:#[^\n]*\n)*/, '')
    .startsWith(preflight);
}

const exfatScript = 'scripts/test-windows-exfat.ps1';
findings.push({
  file: exfatScript,
  code: 'WINDOWS_EXFAT_PREFLIGHT',
  ok: hasWindowsExfatPreflight(readRepoFile(exfatScript)),
  message: 'Require trusted hosted Windows pushes before creating the disposable image',
});

function required(item, condition) {
  return item != null && item.if === condition && !item['continue-on-error'];
}

function commandIndex(steps, pattern, condition) {
  return steps.findIndex((step) => required(step, condition) && pattern.test(step.run ?? ''));
}

export function checkDesktopWorkflow(name, workflow) {
  const file = '.github/workflows/' + name + '.yml';
  const checks = [];
  function check(code, ok, message) {
    checks.push({ file, code, ok: Boolean(ok), message });
  }

  const jobs = Object.values(workflow.jobs ?? {});
  const readOnly = { contents: 'read' };
  check(
    'DESKTOP_TRIGGER',
    isDeepStrictEqual(workflow.on, triggers[name]),
    'Use the designated branch or reusable workflow triggers',
  );
  check(
    'DESKTOP_PERMISSIONS',
    isDeepStrictEqual(workflow.permissions, readOnly) &&
      jobs.every((job) => !job.permissions || isDeepStrictEqual(job.permissions, readOnly)),
    'Only read-only contents permissions are allowed',
  );
  check(
    'DESKTOP_NO_RELEASE',
    jobs.every((job) => !job.environment && !job.secrets) &&
      !/secrets(?:\.|\[)|CSC_LINK|APPLE_ID|AZURE_CLIENT_ID|azure\/login|softprops\/action-gh-release|gh release |prerelease"?:|@blue\/app package:|verify:packaged-app/i.test(
        JSON.stringify(workflow),
      ),
    'Keep signing credentials, protected environments and Electron publishing out of test builds',
  );

  if (name === 'pr' || name === 'develop') {
    check(
      'DESKTOP_CONCURRENCY',
      workflow.concurrency?.group ===
        '${{ github.workflow }}-${{ github.event_name }}-${{ github.event.pull_request.number || github.run_id }}' &&
        workflow.concurrency?.['cancel-in-progress'] ===
          "${{ github.event_name == 'pull_request' }}",
      'Supersede stale PR runs and keep independent pushes',
    );
    for (const lane of ['desktop-checks', 'desktop-packages', 'audio-clip-correctness']) {
      const calls = jobs.filter((job) => job.uses === './.github/workflows/' + lane + '.yml');
      check(
        'DESKTOP_CALL',
        calls.length === 1 &&
          calls[0].if == null &&
          calls[0].needs == null &&
          calls[0].strategy == null &&
          calls[0].concurrency == null &&
          !calls[0]['continue-on-error'],
        'Call ' + lane + ' once per run without depending on other jobs',
      );
    }
  } else if (name === 'audio-clip-correctness') {
    check(
      'AUDIO_SCHEDULING',
      workflow.concurrency == null &&
        workflow.jobs?.acoustic?.concurrency == null &&
        workflow.jobs?.acoustic?.strategy?.['fail-fast'] === false,
      'Let the caller own supersession and keep all acoustic targets independent',
    );
    const job = workflow.jobs?.acoustic;
    const steps = job?.steps ?? [];
    const build = steps.findIndex((step) => step.id === 'build_audio');
    const legacy = steps.find((step) => step.run?.includes('BLUE_REQUIRE_LEGACY_ENGINE_TESTS'));
    check(
      'LEGACY_SCORE_IPC',
      required(job) &&
        job['runs-on'] === '${{ matrix.runner }}' &&
        job.strategy?.matrix?.include?.some(
          (row) => row['target-id'] === 'linux-x64' && row.runner === 'ubuntu-22.04',
        ) &&
        required(legacy, "matrix.target-id == 'linux-x64'") &&
        legacy.shell === 'bash' &&
        legacy.run.includes(
          [
            'ipc_dir=$(mktemp -d /tmp/blue-ipc.XXXXXXXX)',
            `trap 'rm -rf -- "$ipc_dir"' EXIT`,
            'TMPDIR="$ipc_dir" BLUE_REQUIRE_LEGACY_ENGINE_TESTS=1 BLUE_ENGINE_TRANSPORT=ipc \\',
            "  pnpm --filter @blue/app test src/main/shared-playback-compatibility.integration.test.ts -t 'declines an old sidecar' \\",
            '    --reporter=default --reporter=json --outputFile="$ipc_dir/legacy.json"',
            `node --input-type=module - "$ipc_dir/legacy.json" <<'NODE'`,
          ].join('\n'),
        ) &&
        legacy.run.includes("cases.length !== 1 || cases[0].status !== 'passed'"),
      'Require the Linux legacy Score negotiation case on private Unix IPC',
    );
    const client = steps.findIndex((step) => step.id === 'loopback_client');
    const probe = steps.findIndex((step) => step.id === 'loopback_probe');
    const unix = steps.findIndex((step) => step.id === 'loopback_unix');
    const run = steps.findIndex((step) => step.uses === loopbackAction);
    const library = '${{ steps.loopback_client.outputs.BLUE_ZMQ_LIBRARY }}';
    const targets = [
      ['darwin-arm64', 'macos-arm64', 'macos-15'],
      ['win32-x64', 'windows-x64', 'windows-2022'],
      ['linux-x64', 'linux-x64', 'ubuntu-22.04'],
    ];
    const matrix = job?.strategy?.matrix;
    check(
      'RUST_LOOPBACK',
      required(job) &&
        job['runs-on'] === '${{ matrix.runner }}' &&
        isDeepStrictEqual(Object.keys(matrix ?? {}), ['include']) &&
        matrix?.include?.length === targets.length &&
        targets.every(([target, clientId, runner]) =>
          matrix.include.some(
            (row) =>
              row['target-id'] === target && row['client-id'] === clientId && row.runner === runner,
          ),
        ) &&
        build >= 0 &&
        build < client &&
        client < probe &&
        client < unix &&
        unix < run &&
        probe < run &&
        required(steps[build]),
      'Run the Rust acoustic steps in order after building the engine',
    );
    check(
      'RUST_LOOPBACK',
      required(steps[client], "${{ !cancelled() && steps.build_audio.outcome == 'success' }}") &&
        steps[client].shell === 'bash' &&
        !steps[client]['working-directory'] &&
        !job.defaults?.run?.['working-directory'] &&
        steps[client].env?.CLIENT_ID === '${{ matrix.client-id }}' &&
        steps[client].run ===
          'GITHUB_ENV="$GITHUB_OUTPUT" bash apps/blue/packaging/zmq.sh "$CLIENT_ID"' &&
        [probe, unix].every(
          (idx) =>
            steps[idx]?.env?.BLUE_ZMQ_LIBRARY === library &&
            !steps[idx]['working-directory'] &&
            steps[idx].run?.includes('--probe-csound --json'),
        ) &&
        required(
          steps[unix],
          "${{ !cancelled() && matrix.target-id != 'win32-x64' && steps.loopback_client.outcome == 'success' }}",
        ) &&
        steps[unix].shell === 'bash' &&
        steps[unix].env?.TARGET_ID === '${{ matrix.target-id }}' &&
        steps[unix].run.includes('native/blue-engine/dist/$TARGET_ID/blue-engine') &&
        steps[unix].run.includes('echo "engine=$engine" >> "$GITHUB_OUTPUT"') &&
        required(
          steps[probe],
          "${{ !cancelled() && matrix.target-id == 'win32-x64' && steps.loopback_client.outcome == 'success' }}",
        ) &&
        steps[probe].shell === 'pwsh' &&
        steps[probe].run.includes('native/blue-engine/dist/win32-x64/blue-engine.exe') &&
        steps[probe].run?.includes('$env:BLUE_ZMQ_LIBRARY') &&
        steps[probe].run.includes('"engine=$engine" >> $env:GITHUB_OUTPUT'),
      'Build the reviewed client and probe Csound',
    );
    check(
      'RUST_LOOPBACK',
      required(
        steps[run],
        "${{ !cancelled() && (steps.loopback_probe.outcome == 'success' || steps.loopback_unix.outcome == 'success') }}",
      ) &&
        steps[run].with?.engine ===
          '${{ steps.loopback_probe.outputs.engine || steps.loopback_unix.outputs.engine }}' &&
        steps[run].with?.library === library,
      'Run Rust loopback against the freshly built engine and client',
    );
  } else if (name === 'desktop-checks') {
    const extraJobs = new Set(Object.keys(workflow.jobs ?? {}));
    function requireChecks(id, platforms, commands, jobCondition) {
      extraJobs.delete(id);
      const job = workflow.jobs?.[id];
      const coverage =
        platforms.length === 1
          ? job?.['runs-on'] === platforms[0] && job.strategy == null
          : job?.['runs-on'] === '${{ matrix.os }}' &&
            job.strategy?.['fail-fast'] === false &&
            isDeepStrictEqual(job.strategy.matrix, { os: platforms });
      check(
        'DESKTOP_CHECKS',
        required(job, jobCondition) && coverage,
        'Run ' + id + ' on ' + platforms.join(', '),
      );
      for (const [pattern, condition] of commands) {
        check(
          'DESKTOP_CHECKS',
          commandIndex(job?.steps ?? [], pattern, condition) >= 0,
          'Keep the required ' + id + ' command ' + pattern,
        );
      }
    }

    requireChecks(
      'parity',
      ['ubuntu-24.04'],
      [
        [/^node scripts\/validate-release-workflows\.mjs$/m],
        [/^node --test scripts\/validate-release-workflows\.test\.mjs$/m],
        [
          /^python3 -B -m unittest discover -s scripts\/performance -p 'test_linux_packaged_\*\.py'$/m,
        ],
        [/^pnpm spec:check$/m],
        [/^pnpm test:governance$/m],
        [/^node scripts\/check-electron-parity\.mjs$/m],
        [/^pnpm rust:licenses portable$/m],
        [/^pnpm rust:verify$/m],
        [/^pnpm rust:libraries:test$/m],
      ],
    );
    requireChecks(
      'reference',
      ['macos-26', 'ubuntu-22.04', 'windows-2022'],
      [
        [/^ +node packages\/blue-app\/scripts\/verify-clips-transfers\.mjs$/m],
        [/^ +xvfb-run .* node packages\/blue-app\/scripts\/verify-clips-transfers\.mjs$/m],
        [/^pnpm verify:native-workspace$/m],
        [/^pnpm --filter @blue\/engine-native verify$/m],
        [/^pnpm test$/m],
        [/^pnpm lint$/m],
      ],
      "github.ref == 'refs/heads/develop' || github.base_ref == 'develop' || github.base_ref == 'main'",
    );
    requireChecks(
      'physical-midi',
      ['ubuntu-24.04', 'windows-2022'],
      [
        [
          /^cargo test --locked -p blue-host --lib --no-default-features --features physical-midi -- engine:: paths:: media::waveform::tests:: /m,
          windows,
        ],
      ],
    );
    const host = workflow.jobs?.['physical-midi'];
    const mac = workflow.jobs?.gpui;
    const checkout = mac?.steps?.find((step) => step.id === 'checkout');
    const macHostCondition = "${{ !cancelled() && steps.checkout.outcome == 'success' }}";
    check(
      'DESKTOP_CHECKS',
      mac?.needs == null &&
        mac?.defaults?.run?.['working-directory'] === 'apps/blue' &&
        required(checkout) &&
        checkout.uses?.startsWith('actions/checkout@'),
      'Run host MIDI on Linux and Windows independently and share the Apple silicon desktop runner',
    );
    const macSteps = mac?.steps ?? [];
    const desktopEnd = Math.max(
      macSteps.indexOf(checkout),
      commandIndex(macSteps, /workbench::midi::$/m),
      commandIndex(macSteps, /ui-verify$/m),
    );
    const hostCommands = [
      [
        'cargo check --locked -p blue-host --lib --no-default-features',
        'cargo tree --locked -p blue-host --no-default-features --prefix none > "$RUNNER_TEMP/host-deps.txt"',
        `if grep -E '^(midir|alsa|alsa-sys) v' "$RUNNER_TEMP/host-deps.txt"; then exit 1; fi`,
      ].join('\n'),
      'cargo test --locked -p blue-host --lib --no-default-features --features physical-midi midi::',
    ];
    for (const [job, condition] of [
      [host, undefined],
      [mac, macHostCondition],
    ]) {
      for (const command of hostCommands) {
        const step = job?.steps?.find((entry) => entry.run?.trim() === command);
        check(
          'DESKTOP_CHECKS',
          required(step, condition) &&
            (step.shell ?? job.defaults?.run?.shell) === 'bash' &&
            (step['working-directory'] ?? job.defaults?.run?.['working-directory']) === 'rust' &&
            (job !== mac || macSteps.indexOf(step) > desktopEnd),
          `Keep ${command.split('\n')[0]} in rust/ on ${job === mac ? 'macOS after desktop checks' : 'Linux and Windows'}`,
        );
      }
    }
    const cleanup = host?.steps?.find((step) => step.run?.includes('--test external'));
    check(
      'DESKTOP_CHECKS',
      host?.needs == null &&
        required(cleanup, windows) &&
        (cleanup.shell ?? host.defaults?.run?.shell) === 'bash' &&
        (cleanup['working-directory'] ?? host.defaults?.run?.['working-directory']) === 'rust' &&
        cleanup.run.trim() ===
          [
            'set -o pipefail',
            'case_name=powershell_job_owns_descendants_after_shell_exit',
            'log="$RUNNER_TEMP/external-cleanup.log"',
            String.raw`cargo test --locked -p blue-host --test external --no-default-features --features physical-midi -- --exact "$case_name" | tr -d '\r' | tee "$log"`,
            'grep -Fx "test $case_name ... ok" "$log" >> "$GITHUB_STEP_SUMMARY"',
            `grep -F 'test result: ok. 1 passed; 0 failed; 0 ignored;' "$log" >> "$GITHUB_STEP_SUMMARY"`,
          ].join('\n'),
      'Require the named Windows PowerShell cleanup test independently of other jobs',
    );
    const portable = host?.steps?.find((step) => step.run?.includes('blue-dev.exe'));
    check(
      'DESKTOP_CHECKS',
      required(portable, windows) &&
        (portable.shell ?? host.defaults?.run?.shell) === 'bash' &&
        (portable['working-directory'] ?? host.defaults?.run?.['working-directory']) === 'rust' &&
        portable.run.trim() ===
          [
            'set -o pipefail',
            'cargo fetch --locked --target x86_64-pc-windows-msvc',
            'rustc --edition=2024 blue-dev.rs -o target/blue-dev.exe',
            "pin=$(awk -F'\"' '/^channel = / {print $2}' rust-toolchain.toml)",
            '[[ "$pin" =~ ^[0-9]+\\.[0-9]+\\.[0-9]+$ ]]',
            'log="$RUNNER_TEMP/blue-dev-portable.log"',
            './target/blue-dev.exe portable check 2>&1 | tr -d \'\\r\' | tee "$log"',
            'sed -n \'s/^\\[.* Rust /[Rust /p\' "$log" | grep -Fx "[Rust $pin] cargo check --frozen -p blue-data -p blue-host" >> "$GITHUB_STEP_SUMMARY"',
            'grep -E \'^ +Finished `dev` profile .* target\\(s\\) in \' "$log" >> "$GITHUB_STEP_SUMMARY"',
          ].join('\n'),
      'Provision Windows dependencies and verify the pinned frozen portable launcher',
    );
    requireChecks(
      'gpui',
      ['macos-26'],
      [
        [/^node \.\.\/\.\.\/scripts\/check-desktop-dependencies\.mjs$/m],
        [/^node --test \.\.\/\.\.\/scripts\/check-desktop-dependencies\.test\.mjs$/m],
        [/^node \.\.\/\.\.\/scripts\/rust-licenses\.mjs gpui$/m],
        [
          /^node \.\.\/\.\.\/rust\/toolchain\.mjs gpui test --locked --features gpui-kit\/test-support -- workbench::midi::$/m,
        ],
        [/^node \.\.\/\.\.\/rust\/dev\.mjs ui-verify$/m],
      ],
    );
    const windowsBuilt =
      "${{ !cancelled() && runner.os == 'Windows' && steps.desktop_build.outcome == 'success' }}";
    const desktop = workflow.jobs?.['gpui-cross-platform'];
    check(
      'DESKTOP_CHECKS',
      desktop?.defaults?.run?.['working-directory'] === 'apps/blue' &&
        desktop.defaults.run.shell === 'bash' &&
        desktop.steps?.every(
          (step, index, steps) =>
            step.if !== windowsBuilt || index > steps.findIndex((s) => s.id === 'desktop_build'),
        ) &&
        desktop.steps?.some(
          (step) =>
            step.id === 'desktop_build' &&
            required(step) &&
            step.run === 'cargo build --locked --bin Blue',
        ),
      'Build the Windows desktop in its own workspace before running Windows checks',
    );
    const desktopSteps = desktop?.steps ?? [];
    const smokeCommand =
      /^cargo test --locked --bin Blue --features gpui-kit\/test-support -- --exact \\$/m;
    const smoke = desktopSteps[commandIndex(desktopSteps, smokeCommand, windows)];
    const smokeLines = smoke?.run?.split('\n') ?? [];
    check(
      'DESKTOP_CHECKS',
      required(smoke, windows) &&
        (smoke.shell ?? desktop.defaults?.run?.shell) === 'bash' &&
        (smoke['working-directory'] ?? desktop.defaults?.run?.['working-directory']) ===
          'apps/blue' &&
        [
          'engine::server::tests::managed_transport_is_checked_before_endpoint_discovery',
          'engine::server::tests::windows_zmq_library_discovery_checks_exe_and_engine_dirs_in_order',
        ].every(
          (name) =>
            smokeLines.includes(`  ${name} \\`) &&
            smokeLines.includes(
              `grep -F "test ${name} ... ok" "$RUNNER_TEMP/desktop-tests.log" >> "$GITHUB_STEP_SUMMARY"`,
            ),
        ) &&
        smokeLines.includes(
          'grep -F "test result: ok. 14 passed; 0 failed; 0 ignored;" "$RUNNER_TEMP/desktop-tests.log" >> "$GITHUB_STEP_SUMMARY"',
        ),
      'Require Windows desktop endpoint and library discovery in the named smoke checks',
    );
    const compilerIndex = desktopSteps.findIndex((s) => s.id === 'desktop_compiler');
    const compiler = desktopSteps[compilerIndex];
    check(
      'DESKTOP_CHECKS',
      required(compiler, windows) &&
        !compiler.shell &&
        !compiler['working-directory'] &&
        compilerIndex < desktopSteps.findIndex((s) => s.id === 'desktop_build') &&
        compiler.run?.trim() ===
          [
            'set -eo pipefail',
            '[[ -z "${RUSTC:-}" ]] || exit 1',
            "pin=$(awk -F'\"' '/^channel = / {print $2}' rust-toolchain.toml)",
            '[[ "$pin" =~ ^[0-9]+\\.[0-9]+\\.[0-9]+$ ]] || exit 1',
            'sysroot=$(rustup run "$pin" rustc --print sysroot | tr -d \'\\r\')',
            '[[ "$sysroot" == [A-Za-z]:\\\\* && "$sysroot" != *$\'\\n\'* ]] || exit 1',
            'compiler="$sysroot\\bin\\rustc.exe"',
            'version=$("$compiler" --version)',
            '[[ "$version" == "rustc $pin "* ]] || exit 1',
            'printf \'RUSTC=%s\\n\' "$compiler" >> "$GITHUB_ENV"',
          ].join('\n'),
      'Select the verified native Windows compiler before warming the desktop',
    );
    const fullWindowsTest = /^cargo test --locked --bin Blue \| tee "\$log" \|\| result=\$\?$/m;
    const fullIndex = commandIndex(desktopSteps, fullWindowsTest, windowsBuilt);
    const launcher = desktopSteps.findIndex((step) => step.run?.includes('blue-dev.exe'));
    const trial = desktopSteps[launcher];
    check(
      'DESKTOP_CHECKS',
      fullIndex >= 0 &&
        launcher > fullIndex &&
        required(trial, windows) &&
        (trial.shell ?? desktop.defaults?.run?.shell) === 'bash' &&
        (trial['working-directory'] ?? desktop.defaults?.run?.['working-directory']) ===
          'apps/blue' &&
        trial.run.trim() ===
          [
            'set -o pipefail',
            'mkdir -p ../../rust/target',
            'rustc --edition=2024 ../../rust/blue-dev.rs -o ../../rust/target/blue-dev.exe',
            'rustc --edition=2024 --test ../../rust/blue-dev.rs -o ../../rust/target/blue-dev-tests.exe',
            '../../rust/target/blue-dev-tests.exe',
            'if ../../rust/target/blue-dev.exe gpui check > "$RUNNER_TEMP/override.log" 2>&1; then exit 1; fi',
            "tr -d '\\r' < \"$RUNNER_TEMP/override.log\" | grep -Fx 'blue-dev: Unset RUSTC before running blue-dev'",
            'unset RUSTC',
            'case_name=launch::tests::reject_ambiguous_grants_and_compile_options_before_loading',
            'log="$RUNNER_TEMP/blue-dev-gpui.log"',
            '{',
            '  CARGO_LOG=cargo::compiler::fingerprint=info ../../rust/target/blue-dev.exe gpui test "$case_name" | tr -d \'\\r\' | tee "$log"',
            "} 2>&1 | awk '",
            '  /cargo::compiler::fingerprint:/ {',
            '    if (/package_id=cpufeatures v0\\.3\\.2 / && match($0, /dirty: [A-Za-z]+/))',
            '      print "cpufeatures v0.3.2 " substr($0, RSTART, RLENGTH) (/EnvVarChanged \\{ name: "RUSTC",/ ? " (RUSTC)" : "")',
            '    next',
            '  }',
            '  { print }',
            "'",
            'grep -Fx "test $case_name ... ok" "$log" >> "$GITHUB_STEP_SUMMARY"',
            `grep -F 'test result: ok. 1 passed; 0 failed; 0 ignored;' "$log" >> "$GITHUB_STEP_SUMMARY"`,
          ].join('\n'),
      'Exercise the Windows offline launcher after the full suite and require a named pass',
    );
    const exfatSteps = jobs
      .flatMap((job) => job.steps ?? [])
      .filter((step) => step.run?.includes('test-windows-exfat'));
    const [exfat] = exfatSteps;
    const hostedPush =
      windows +
      " && runner.environment == 'github-hosted' && github.repository == 'kunstmusik/blue' && github.event_name == 'push'" +
      ` && (${exfatRefs.map((ref) => 'github.ref == ' + ref).join(' || ')})`;
    check(
      'WINDOWS_EXFAT',
      exfatSteps.length === 1 &&
        launcher > fullIndex &&
        fullIndex >= 0 &&
        desktopSteps.indexOf(exfat) > launcher &&
        required(exfat, hostedPush) &&
        exfat.shell === 'pwsh' &&
        exfat['timeout-minutes'] === 5 &&
        !exfat['working-directory'] &&
        !exfat.env &&
        exfat.run === '../../scripts/test-windows-exfat.ps1',
      'Run the disposable exFAT test only on a warmed hosted Windows branch push',
    );
    requireChecks(
      'gpui-cross-platform',
      ['ubuntu-24.04', 'windows-2022'],
      [
        [/^cargo build --locked --bin Blue$/m],
        [/^cargo clippy --locked --all-targets -- -D warnings$/m, linux],
        [
          /^cargo clippy --locked --bin Blue --features zoom-probe,gpui-kit\/test-support -- -D warnings$/m,
          linux,
        ],
        [/^cargo test --locked --bin Blue$/m, linux],
        [/^cargo clippy --locked --all-targets -- -D warnings$/m, windowsBuilt],
        [
          /^cargo clippy --locked --bin Blue --features zoom-probe,gpui-kit\/test-support -- -D warnings$/m,
          windowsBuilt,
        ],
        [fullWindowsTest, windowsBuilt],
        [smokeCommand, windows],
      ],
    );
    check('DESKTOP_CHECKS', extraJobs.size === 0, 'Keep only reviewed desktop check jobs');
  } else {
    const targets = {
      'macos-arm64': ['dmg'],
      'windows-x64': ['exe'],
      'linux-x64': ['AppImage', 'deb'],
    };
    const runners = {
      'macos-arm64': 'macos-26',
      'linux-x64': 'ubuntu-22.04',
      'windows-x64': 'windows-2022',
    };
    const matrix = workflow.jobs?.package;
    const linuxJob = workflow.jobs?.['package-linux'];
    const compatibility = workflow.jobs?.['linux-compatibility'];
    const packages = [matrix, linuxJob];
    const rows = packages.flatMap((job) => job?.strategy?.matrix?.include ?? []);
    check(
      'DESKTOP_MATRIX',
      packages.every(
        (job) =>
          job?.['runs-on'] === '${{ matrix.runs-on }}' &&
          !job['continue-on-error'] &&
          job.if == null &&
          job.needs == null &&
          job.strategy?.['fail-fast'] === false &&
          isDeepStrictEqual(Object.keys(job.strategy.matrix ?? {}), ['include']) &&
          isDeepStrictEqual(job.steps, matrix?.steps) &&
          job.env?.TARGET_ID === '${{ matrix.target-id }}' &&
          isDeepStrictEqual(job.env, matrix?.env) &&
          isDeepStrictEqual(job.defaults, matrix?.defaults),
      ) &&
        rows.every((row) => row['runs-on'] === runners[row['target-id']]) &&
        isDeepStrictEqual(rows.map((row) => row['target-id']).sort(), Object.keys(targets).sort()),
      'Build the three native tester targets once each with the same required steps',
    );
    check(
      'DESKTOP_APPIMAGE_COMPATIBILITY',
      jobs.length === 3 &&
        isDeepStrictEqual(
          linuxJob?.strategy?.matrix?.include?.map((row) => row['target-id']),
          ['linux-x64'],
        ) &&
        compatibility?.needs === 'package-linux' &&
        compatibility.uses === './.github/workflows/appimage-compat.yml' &&
        compatibility.if == null &&
        compatibility.strategy == null &&
        !compatibility['continue-on-error'],
      'Run AppImage compatibility once after Linux succeeds, independently of other platforms',
    );
    const steps = matrix?.steps ?? [];
    const setup = steps.findIndex(
      (step) =>
        step.if == null &&
        !step['continue-on-error'] &&
        step.uses === './.github/actions/setup-blue-build' &&
        String(step.with?.['require-runtime-score-host']) === 'true',
    );
    const deployment = commandIndex(
      steps,
      /^echo "MACOSX_DEPLOYMENT_TARGET=15\.0" >> "\$GITHUB_ENV"$/,
      "runner.os == 'macOS'",
    );
    check(
      'DESKTOP_BUILD_ENVIRONMENT',
      deployment >= 0 &&
        deployment < setup &&
        steps.some(
          (step) =>
            step.uses?.startsWith('actions/cache@') &&
            step.with?.key?.includes('${{ matrix.runs-on }}-blue-test-release-'),
        ),
      'Set the macOS 15 deployment target before setup and separate release caches by runner image',
    );
    const configure = commandIndex(
      steps,
      /^echo "VCPKG_BINARY_SOURCES=clear;default,readwrite" >> "\$GITHUB_ENV"$/m,
    );
    const caches = steps.filter((step) => step.uses?.startsWith('actions/cache@'));
    const release = caches.find((step) => step.with?.key?.includes('-blue-test-release-'));
    const native = caches.find((step) => step.with?.key?.includes('-blue-installer-vcpkg-'));
    const cacheMatches = (step, inputs, paths) =>
      required(step) &&
      steps.indexOf(step) > configure &&
      !step.with['restore-keys'] &&
      step.with.key.startsWith('${{ runner.os }}-${{ runner.arch }}-${{ matrix.runs-on }}-') &&
      step.with.key.includes('${{ env.BUILD_IMAGE }}-${{ hashFiles(') &&
      inputs.every((input) => step.with.key.includes(`'${input}'`)) &&
      isDeepStrictEqual(step.with.path?.trim().split('\n'), paths);
    const target = 'apps/blue/target/release/';
    check(
      'DESKTOP_DEPENDENCY_CACHE',
      configure > setup &&
        steps[configure].env?.ARCHIVES === '${{ runner.temp }}/blue-installer-archives' &&
        steps[configure].run.includes('VCPKG_DEFAULT_BINARY_CACHE=$ARCHIVES') &&
        steps[configure].run.includes('ImageVersion') &&
        caches.length === 2 &&
        cacheMatches(
          native,
          [
            '.github/actions/setup-blue-build/action.yml',
            '.github/workflows/desktop-packages.yml',
            'native/blue-engine/vcpkg.json',
            'native/blue-engine/vcpkg-configuration.json',
            'native/blue-engine/triplets/*',
            'apps/blue/packaging/zmq.sh',
          ],
          ['${{ env.VCPKG_DEFAULT_BINARY_CACHE }}'],
        ) &&
        cacheMatches(
          release,
          [
            '.github/workflows/desktop-packages.yml',
            'apps/blue/rust-toolchain.toml',
            'apps/blue/Cargo.toml',
            'apps/blue/Cargo.lock',
            'rust/Cargo.toml',
            'rust/crates/blue-data/Cargo.toml',
            'rust/crates/blue-host/Cargo.toml',
            'rust/crates/blue-retained-derive/Cargo.toml',
          ],
          [
            '~/.cargo/registry/index/',
            '~/.cargo/registry/cache/',
            '~/.cargo/git/db/',
            target + 'build/*',
            '!' + target + 'build/blue-*',
          ],
        ),
      'Keep installer caches dependency-only, keyed by runner, toolchain and both triplets',
    );
    const java = commandIndex(steps, /^mvn -q -f packages\/blue-java\/pom\.xml clean verify$/m);
    const manual = commandIndex(steps, /^quarto render docs\/manual --to html$/m);
    const appImage = commandIndex(
      steps,
      /^bash apps\/blue\/packaging\/appimage-tools\.sh$/m,
      linux,
    );
    const engineBuild = commandIndex(steps, /^pnpm --filter @blue\/engine-native build$/m);
    const engine = commandIndex(steps, /^pnpm --filter @blue\/engine-native verify$/m);
    const build = commandIndex(
      steps,
      /^node rust\/toolchain\.mjs gpui build --locked --release --bin Blue$/m,
    );
    const zmq = commandIndex(steps, /^bash apps\/blue\/packaging\/zmq\.sh /m);
    const stage = commandIndex(steps, /^bash apps\/blue\/packaging\/stage\.sh /m);
    const verify = commandIndex(steps, /^bash apps\/blue\/packaging\/installers\.sh /m);
    const identity = steps.find(
      (step) => step.env?.PR_NUMBER === '${{ github.event.pull_request.number }}',
    );
    check(
      'DESKTOP_VERSION',
      identity &&
        identity.if == null &&
        !identity['continue-on-error'] &&
        identity.run?.includes('apps/blue/Cargo.toml') &&
        identity.run.includes('git rev-parse --short') &&
        identity.run.includes('suffix="pr$PR_NUMBER-$suffix"') &&
        steps[verify]?.run?.includes('"$BLUE_VERSION" "$BLUE_SUFFIX"'),
      'Include the GPUI version and short revision and any PR number in tester filenames',
    );
    check(
      'DESKTOP_BUILD',
      setup >= 0 &&
        caches.every((step) => steps.indexOf(step) < Math.min(engineBuild, zmq, build)) &&
        engineBuild <= engine &&
        appImage > setup &&
        appImage < verify &&
        [build, engineBuild, engine, zmq, java, manual].every(
          (index) => index > setup && index < stage,
        ) &&
        verify > stage,
      'Build GPUI, verify the engine, stage the release payload and verify installers before upload',
    );
    const uploads = steps.filter((step) => step.uses?.startsWith('actions/upload-artifact@'));
    const exe = uploads.find((step) => step.with?.path === 'dist/testers/blue-windows-x64-*.exe');
    const installed = steps.findIndex((step) => step.id === 'installed_loopback_paths');
    const test = steps.findIndex((step) => step.uses === loopbackAction);
    const windowsTarget = "matrix.target-id == 'windows-x64'";
    check(
      'INSTALLED_LOOPBACK',
      exe &&
        steps.indexOf(exe) < installed &&
        installed < test &&
        required(steps[installed], windowsTarget) &&
        steps[installed].shell === 'pwsh' &&
        steps[installed].run?.trim() ===
          [
            "$base = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Programs/Blue Test'",
            '$destination = Join-Path $base "$env:BLUE_VERSION-$env:BLUE_SUFFIX"',
            "$engine = Join-Path $destination 'blue-engine.exe'",
            "$library = Join-Path $destination 'libzmq.dll'",
            '"engine=$engine" >> $env:GITHUB_OUTPUT',
            '"library=$library" >> $env:GITHUB_OUTPUT',
          ].join('\n') &&
        required(steps[test], windowsTarget) &&
        steps[test].with?.engine === '${{ steps.installed_loopback_paths.outputs.engine }}' &&
        steps[test].with?.library === '${{ steps.installed_loopback_paths.outputs.library }}',
      'Test the installed Windows engine and client after uploading the verified EXE',
    );
    const curve = steps.find((step) => step.id === 'installed_curve');
    check(
      'INSTALLED_LOOPBACK',
      required(curve, windowsTarget) &&
        steps.indexOf(curve) > test &&
        curve.shell === 'bash' &&
        curve['working-directory'] === 'rust' &&
        curve.env?.BLUE_ZMQ_LIBRARY === '${{ steps.installed_loopback_paths.outputs.library }}' &&
        curve.run?.trim() ===
          [
            'set -o pipefail',
            'export PATH="$HOME/.cargo/bin:$PATH"',
            'case_name=engine::zmq::tests::loopback_tcp_requires_credentials_and_rotates_both_keys_per_launch',
            'log="$RUNNER_TEMP/installed-curve.log"',
            String.raw`cargo test --locked -p blue-host --lib -- --ignored --exact "$case_name" | tr -d '\r' | tee "$log"`,
            'grep -Fx "test $case_name ... ok" "$log" >> "$GITHUB_STEP_SUMMARY"',
            `grep -F 'test result: ok. 1 passed; 0 failed; 0 ignored;' "$log" >> "$GITHUB_STEP_SUMMARY"`,
          ].join('\n'),
      'Require the Rust credential and rotation test with the installed Windows client library',
    );
    check(
      'DESKTOP_UPLOAD_COUNT',
      uploads.length === 4,
      'Only the four verified installers may be uploaded',
    );
    for (const [target, extensions] of Object.entries(targets)) {
      for (const extension of extensions) {
        const path = 'dist/testers/blue-' + target + '-*.' + extension;
        check(
          'DESKTOP_ARTIFACT',
          uploads.some(
            (step) =>
              steps.indexOf(step) > verify &&
              step.uses === 'actions/upload-artifact@v7' &&
              step.if === "matrix.target-id == '" + target + "'" &&
              !step['continue-on-error'] &&
              step.with?.path === path &&
              step.with.archive === false &&
              step.with.overwrite === true &&
              step.with['if-no-files-found'] === 'error',
          ),
          'Directly upload ' + path + ' only after successful installer verification',
        );
      }
    }
  }
  return checks;
}

if (isMain) {
  for (const name of Object.keys(triggers)) {
    const source = readRepoFile('.github/workflows/' + name + '.yml');
    findings.push(...checkDesktopWorkflow(name, parse(source)));
  }
}

// === release.yml ===
requireSubstring(
  '.github/workflows/release.yml',
  'tags:',
  'RELEASE_TAG_TRIGGER',
  'release.yml must trigger on tags',
);
requireRegex(
  '.github/workflows/release.yml',
  /v\*\.\*\.\*/,
  'RELEASE_VXYZ_PATTERN',
  'release.yml tag trigger must match the release tag pattern',
);
requireSubstring(
  '.github/workflows/release.yml',
  'environment: release',
  'RELEASE_ENV',
  'release.yml publisher must reference the protected release Environment',
);
requireSubstring(
  '.github/workflows/release.yml',
  'contents: write',
  'RELEASE_PUBLISHER_WRITE',
  'release.yml publisher must receive contents: write',
);
requireSubstring(
  '.github/workflows/release.yml',
  'verify:release-version',
  'RELEASE_VERSION_VALIDATION',
  'release.yml must validate tag/version agreement via the package script',
);
requireSubstring(
  '.github/workflows/release.yml',
  'release-channel: ${{ steps.version.outputs.release-channel }}',
  'RELEASE_CHANNEL_OUTPUT',
  'release.yml must derive the release channel from the validated package version',
);
requireSubstring(
  '.github/workflows/release.yml',
  'is-prerelease: ${{ steps.version.outputs.is-prerelease }}',
  'RELEASE_PRERELEASE_OUTPUT',
  'release.yml must expose whether the tagged release is a prerelease',
);
requireSubstring(
  '.github/workflows/release.yml',
  'BLUE_RELEASE_CHANNEL: ${{ needs.validate-version.outputs.release-channel }}',
  'RELEASE_METADATA_CHANNEL',
  'release.yml package jobs must use the validated release channel',
);
requireSubstring(
  '.github/workflows/release.yml',
  'prerelease: ${{ needs.validate-version.outputs.is-prerelease }}',
  'RELEASE_PRERELEASE_FLAG',
  'release.yml must mark prerelease GitHub Releases from the validated tag version',
);
requireSubstring(
  '.github/workflows/release.yml',
  'Build unsigned macOS package',
  'RELEASE_MACOS_UNSIGNED',
  'release.yml must build unsigned macOS packages by default',
);
requireSubstring(
  '.github/workflows/release.yml',
  'Build unsigned Windows installer',
  'RELEASE_WINDOWS_UNSIGNED',
  'release.yml must build unsigned Windows packages by default',
);
forbidRegex(
  '.github/workflows/release.yml',
  /package:macos-x64/,
  'RELEASE_NO_MACOS_X64',
  'release.yml must keep intentionally unsupported macos-x64 packaging out of the active matrix',
);
forbidRegex(
  '.github/workflows/release.yml',
  /prerelease:\s*false/,
  'RELEASE_NO_FIXED_PRERELEASE',
  'release.yml must not force every tagged release to stable',
);
forbidRegex(
  '.github/workflows/release.yml',
  /\b(CSC_LINK|APPLE_ID|APPLE_APP_SPECIFIC_PASSWORD|APPLE_TEAM_ID|AZURE_CLIENT_ID|AZURE_TENANT_ID|AZURE_SUBSCRIPTION_ID|AZURE_TRUSTED_SIGNING_|azure\/login|id-token:\s*write|release:preflight)\b/,
  'RELEASE_NO_SIGNING_GATES',
  'release.yml must not require current signing credentials or Azure OIDC',
);
requireSubstring(
  '.github/workflows/release.yml',
  'release-artifact-manifest.mjs validate',
  'RELEASE_MANIFEST_VALIDATE',
  'release.yml promoter must validate the consolidated manifest',
);
requireSubstring(
  '.github/workflows/release.yml',
  'needs: [validate-version, package-macos, package-windows, package-linux]',
  'RELEASE_VERSION_OUTPUT_DEPENDENCY',
  'release.yml publisher must directly depend on validate-version before using its outputs',
);
requireSubstring(
  '.github/workflows/release.yml',
  'path: packages/blue-app/release/blue-macos-${{ matrix.arch }}-${{ needs.validate-version.outputs.app-version }}.dmg\n          archive: false',
  'RELEASE_MACOS_ARTIFACT',
  'release.yml must directly upload the versioned macOS DMG',
);
requireSubstring(
  '.github/workflows/release.yml',
  'path: packages/blue-app/release/blue-windows-x64-${{ needs.validate-version.outputs.app-version }}.exe\n          archive: false',
  'RELEASE_WINDOWS_ARTIFACT',
  'release.yml must directly upload the versioned Windows installer',
);
requireSubstring(
  '.github/workflows/release.yml',
  'path: packages/blue-app/release/blue-linux-x64-${{ needs.validate-version.outputs.app-version }}.AppImage\n          archive: false',
  'RELEASE_LINUX_APPIMAGE_ARTIFACT',
  'release.yml must directly upload the versioned Linux AppImage',
);
requireSubstring(
  '.github/workflows/release.yml',
  'path: packages/blue-app/release/blue-linux-x64-${{ needs.validate-version.outputs.app-version }}.deb\n          archive: false',
  'RELEASE_LINUX_DEB_ARTIFACT',
  'release.yml must directly upload the versioned Linux Debian package',
);
requireRegex(
  '.github/workflows/release.yml',
  /package:linux-x64[\s\S]*?xvfb-run --auto-servernum pnpm --filter @blue\/app verify:packaged-app -- --no-playwright/,
  'RELEASE_LINUX_SMOKE_DISPLAY',
  'release.yml must provide a virtual display for the Linux packaged-project smoke',
);
requireSubstring(
  '.github/workflows/release.yml',
  'uses: actions/upload-artifact@v7',
  'RELEASE_DIRECT_UPLOAD_VERSION',
  'release.yml must use upload-artifact v7 direct-file support',
);
requireSubstring(
  '.github/workflows/release.yml',
  'uses: actions/download-artifact@v8',
  'RELEASE_DIRECT_DOWNLOAD_VERSION',
  'release.yml must use download-artifact v8 direct-file support',
);
requireSubstring(
  '.github/workflows/release.yml',
  '--asset-mode packages',
  'RELEASE_PACKAGE_MANIFEST',
  'release.yml must generate and validate the native package manifest',
);
requireSubstring(
  '.github/workflows/release.yml',
  '--require-verified',
  'RELEASE_REQUIRE_VERIFIED',
  'release.yml must require verified manifest entries',
);
requireSubstring(
  '.github/workflows/release.yml',
  '[Installation guide](https://kunstmusik.github.io/blue/manual/${GITHUB_REF_NAME}/installation.html)',
  'RELEASE_INSTALLATION_GUIDE',
  'release.yml must link to the installation chapter for the exact release tag',
);
requireSubstring(
  '.github/workflows/release.yml',
  'consolidated/blue-*.dmg',
  'RELEASE_PUBLISH_DMG',
  'release.yml must publish the standardized macOS DMG',
);
requireSubstring(
  '.github/workflows/release.yml',
  'consolidated/blue-*.exe',
  'RELEASE_PUBLISH_EXE',
  'release.yml must publish the standardized Windows installer',
);
requireSubstring(
  '.github/workflows/release.yml',
  'consolidated/blue-*.AppImage',
  'RELEASE_PUBLISH_APPIMAGE',
  'release.yml must publish the standardized Linux AppImage',
);
requireSubstring(
  '.github/workflows/release.yml',
  'consolidated/blue-*.deb',
  'RELEASE_PUBLISH_DEB',
  'release.yml must publish the standardized Linux Debian package',
);
forbidRegex(
  '.github/workflows/release.yml',
  /Create stable release ZIP|--asset-mode bundles|consolidated\/blue-\*\.zip/,
  'RELEASE_NO_DISTRIBUTION_ZIPS',
  'release.yml must not wrap native distribution packages in ZIP files',
);
forbidRegex(
  '.github/workflows/release.yml',
  /\bname:\s*stable-release-/,
  'RELEASE_NO_LEGACY_ARTIFACT_NAMES',
  'release.yml must not use legacy stable-release-* artifact names',
);
forbidRegex(
  '.github/workflows/release.yml',
  /sha256sum[^\n]*\|\|\s*true/,
  'RELEASE_CHECKSUM_FAILURES_BLOCK',
  'release.yml must not suppress checksum failures',
);

// === electron-builder.yml ===
requireSubstring(
  'packages/blue-app/electron-builder.yml',
  'identity: null',
  'BUILDER_MAC_UNSIGNED',
  'electron-builder must disable macOS signing identity auto-discovery by default',
);
requireSubstring(
  'packages/blue-app/electron-builder.yml',
  '- dist/shared/**/*',
  'BUILDER_SHARED_RUNTIME',
  'electron-builder must package shared runtime modules imported by main and preload',
);
requireSubstring(
  'packages/blue-app/electron-builder.yml',
  '- release-metadata.json',
  'BUILDER_RELEASE_METADATA',
  'electron-builder must package generated release metadata for the About dialog',
);

// === print findings ===
if (isMain) {
  for (const finding of findings) {
    const tag = finding.ok ? '[ok]' : '[FAIL]';
    process.stderr.write(`${tag} ${finding.file} (${finding.code}): ${finding.message}\n`);
  }

  const failed = findings.filter((f) => !f.ok);
  if (failed.length > 0) {
    process.stderr.write(`\n${failed.length} release-workflow contract check(s) failed.\n`);
    process.exit(1);
  }
  process.stderr.write(`\nAll ${findings.length} release-workflow contract checks passed.\n`);
  process.exit(0);
}
