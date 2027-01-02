import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { parse } from 'yaml';
import {
  checkBetaWorkflow,
  checkDesktopWorkflow,
  hasWindowsExfatPreflight,
} from './validate-release-workflows.mjs';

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

test('the committed branch workflows and all desktop lanes satisfy the tester contract', () => {
  for (const name of lanes) {
    assert.deepEqual(
      checkDesktopWorkflow(name, workflow(name)).filter((check) => !check.ok),
      [],
    );
  }
});

test('each entry point covers the same three branches and invokes all three lanes', () => {
  for (const name of ['pr', 'develop']) {
    assert.equal(workflow(name).name, name === 'pr' ? 'PR' : 'Develop');
    rejected(name, 'DESKTOP_TRIGGER', (draft) => {
      draft.on[name === 'pr' ? 'pull_request' : 'push'].branches.pop();
    });
    rejected(name, 'DESKTOP_CONCURRENCY', (draft) => {
      draft.concurrency['cancel-in-progress'] = true;
    });
    for (const id of ['checks', 'installers', 'audio']) {
      rejected(name, 'DESKTOP_CALL', (draft) => {
        delete draft.jobs[id];
      });
      for (const change of [
        { if: 'false' },
        { needs: id === 'checks' ? 'installers' : 'checks' },
        { strategy: { matrix: { repeat: [1, 2] } } },
        { concurrency: { group: 'audio', 'cancel-in-progress': true } },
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

test('audio follows the caller once and remains independently dispatchable', () => {
  for (const mutate of [
    (draft) => {
      delete draft.on.workflow_dispatch;
    },
    (draft) => {
      delete draft.on.workflow_call;
    },
    (draft) => {
      draft.on.push = {};
    },
    (draft) => {
      draft.on.pull_request = {};
    },
  ])
    rejected(audio, 'DESKTOP_TRIGGER', mutate);
  rejected(audio, 'AUDIO_SCHEDULING', (draft) => {
    draft.concurrency = { group: 'audio', 'cancel-in-progress': true };
  });
  rejected(audio, 'AUDIO_SCHEDULING', (draft) => {
    delete draft.jobs.acoustic.strategy['fail-fast'];
  });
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

test('desktop checks reject duplicate jobs, extra matrix axes and Intel macOS runners', () => {
  for (const change of [
    (jobs) => (jobs.extra = structuredClone(jobs.gpui)),
    (jobs) => (jobs.reference.strategy.matrix.os[0] = 'macos-26-intel'),
    (jobs) => jobs['gpui-cross-platform'].strategy.matrix.os.push('macos-26-intel'),
    (jobs) => (jobs.reference.strategy.matrix.include = [{ os: 'macos-26' }]),
    (jobs) => (jobs.gpui.strategy = { matrix: { copy: [1, 2] } }),
    (jobs) => (jobs['physical-midi'].strategy.matrix.copy = [1, 2]),
  ]) {
    rejected(checks, 'DESKTOP_CHECKS', (draft) => change(draft.jobs));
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
    ['parity', 'test_linux_packaged_*.py'],
    ['parity', 'python3 -B scripts/performance/test_render_cancellation.py'],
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

test('host MIDI uses the portable toolchain and survives desktop failures on Apple silicon', () => {
  for (const id of ['physical-midi', 'gpui']) {
    for (const command of [
      'cargo check --locked -p blue-host',
      'cargo tree --locked',
      'midir|alsa|alsa-sys',
      'physical-midi midi::',
    ]) {
      requireCommand(checks, 'DESKTOP_CHECKS', (draft) => draft.jobs[id], command);
      rejected(checks, 'DESKTOP_CHECKS', (draft) => {
        const step = draft.jobs[id].steps.find((entry) => entry.run?.includes(command));
        step['working-directory'] = 'apps/blue';
      });
    }
  }
  for (const change of [
    (jobs) => jobs['physical-midi'].strategy.matrix.os.push('macos-26'),
    (jobs) => (jobs['physical-midi'].strategy['fail-fast'] = true),
    (jobs) => (jobs.gpui['runs-on'] = 'macos-26-intel'),
    (jobs) => (jobs.gpui.needs = 'physical-midi'),
    (jobs) => {
      const { steps } = jobs.gpui;
      const index = steps.findIndex((step) => step.run?.includes('cargo tree'));
      steps.splice(1, 0, ...steps.splice(index, 1));
    },
    (jobs) => delete jobs.gpui.steps.find((step) => step.id === 'checkout').id,
    (jobs) => delete jobs.gpui.steps.find((step) => step.run?.includes('cargo tree')).if,
    (jobs) => delete jobs.gpui.steps.find((step) => step.run?.includes('physical-midi midi::')).if,
  ]) {
    rejected(checks, 'DESKTOP_CHECKS', (draft) => change(draft.jobs));
  }
});

test('Windows host coverage includes the native picker and waveform suite', () => {
  rejected(checks, 'DESKTOP_CHECKS', (draft) => {
    const step = draft.jobs['physical-midi'].steps.find((step) =>
      step.run?.includes('engine:: paths::'),
    );
    step.run = step.run.replace('media::waveform::tests::', 'media::waveform::tests::reads_signed');
  });
});

test('Windows export and managed file checks require named passes', () => {
  const jobs = workflow(checks).jobs;
  const host = jobs['physical-midi'].steps.find((step) => step.run?.includes('engine-tests.log'));
  const desktop = jobs['gpui-cross-platform'].steps.find((step) =>
    step.run?.includes('desktop-tests.log'),
  );
  const paths = [
    'picker_temp_spelling_and_conventional_project_share_one_canonical_grant',
    'reads_signed_stereo_peaks_and_binds_the_selected_reference_to_its_grant',
    'loopback_tcp_allocates_distinct_non_zero_ports_and_formats_endpoints',
    'loopback_tcp_bound_probes_both_ports_before_reporting_ready',
  ];
  for (const [step, names] of [
    [
      host,
      [
        'engine::session::tests::unchanged_staged_recording_is_cleaned_up',
        'engine::session::tests::replaced_staged_recording_survives_private_cleanup',
        'engine::session::tests::staged_recording_sharing_violation_preserves_file_until_reader_closes',
      ],
    ],
    [
      desktop,
      [
        'engine::server::tests::managed_transport_is_checked_before_endpoint_discovery',
        'engine::server::tests::windows_zmq_library_discovery_checks_exe_and_engine_dirs_in_order',
        'engine::offline::tests::offline_refuses_same_path_parent_replacement_at_publication',
        'workbench::orchestra::menu::files::tests::instrument_rejects_same_size_and_time_replacement_after_verification',
        'workbench::orchestra::menu::files::tests::instrument_respects_reader_denying_delete_and_allows_new_export',
      ],
    ],
  ]) {
    assert.equal(step.if, "runner.os == 'Windows'");
    const passed = [...(step === host ? paths : []), ...names]
      .map((name) => 'test ' + name + ' ... ok')
      .join('\r\n');
    const output =
      step === host ? passed : passed + '\ntest result: ok. 14 passed; 0 failed; 0 ignored;';
    assert.equal(cargoResult(step, output), 0);
    assert.notEqual(cargoResult(step, output, 1), 0);
    for (const name of names) {
      assert.notEqual(cargoResult(step, output.replace(name, 'another')), 0);
      if (step === desktop) assert.ok(step.run.includes(name + ' \\'));
    }
  }
});

test('Windows host requires the exact PowerShell descendant cleanup case to pass', () => {
  const host = (draft) => draft.jobs['physical-midi'];
  rejected(checks, 'DESKTOP_CHECKS', (draft) => {
    host(draft).needs = 'reference';
  });
  const name = 'powershell_job_owns_descendants_after_shell_exit';
  for (const fragment of [
    name,
    '--test external',
    '--exact "$case_name"',
    'grep -Fx "test $case_name ... ok"',
  ]) {
    requireCommand(checks, 'DESKTOP_CHECKS', host, fragment);
  }
  const step = host(workflow(checks)).steps.find((entry) => entry.run?.includes(name));
  const passed = 'test ' + name + ' ... ok\r\ntest result: ok. 1 passed; 0 failed; 0 ignored;';
  assert.equal(cargoResult(step, passed), 0);
  assert.notEqual(cargoResult(step, passed, 1), 0);
  assert.notEqual(cargoResult(step, 'test result: ok. 0 passed; 0 failed; 0 ignored;'), 0);
  assert.notEqual(cargoResult(step, passed.replace(name, 'other')), 0);
  assert.notEqual(cargoResult(step, passed.replace('... ok', '... ignored')), 0);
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

test('the disposable exFAT image is exclusive to warmed, hosted Windows branch pushes', () => {
  const desktop = (draft) => draft.jobs['gpui-cross-platform'].steps;
  const image = (draft) => desktop(draft).find((step) => step.run?.includes('test-windows-exfat'));
  const condition = image(workflow(checks)).if;
  for (const change of [
    { if: "runner.os == 'Windows'" },
    { if: condition.replace("'push'", "'pull_request'") },
    { if: condition.replace("'github-hosted'", "'self-hosted'") },
    { if: condition.replace("'kunstmusik/blue'", "'fork/blue'") },
    { if: condition.replace(" && github.ref == 'refs/heads/develop'", '') },
    { if: condition.replace('refs/heads/develop', 'refs/heads/main') },
    { if: condition + " || github.ref == 'refs/heads/codex/rust-gpui'" },
    { 'continue-on-error': true },
    { 'timeout-minutes': undefined },
    { run: '../../scripts/test-windows-exfat.ps1 E:' },
    { shell: 'bash' },
    { env: { RUNNER_TEMP: 'C:\\' } },
  ]) {
    rejected(checks, 'WINDOWS_EXFAT', (draft) => Object.assign(image(draft), change));
  }
  rejected(checks, 'WINDOWS_EXFAT', (draft) => {
    const steps = desktop(draft);
    steps.unshift(...steps.splice(steps.indexOf(image(draft)), 1));
  });
  rejected(checks, 'WINDOWS_EXFAT', (draft) => {
    draft.jobs.parity.steps.push({ run: image(draft).run });
  });
});

test('the PowerShell preflight independently restricts the disposable image to trusted develop pushes', () => {
  const source = readFileSync(new URL('./test-windows-exfat.ps1', import.meta.url), 'utf8');
  assert.ok(hasWindowsExfatPreflight(source));
  for (const [from, to] of [
    ['refs/heads/develop', 'refs/heads/codex/rust-gpui'],
    ['refs/heads/develop', 'refs/heads/main'],
    ['-cne', '-ne'],
    ["'push'", "'pull_request'"],
    ["'github-hosted'", "'self-hosted'"],
    ["'kunstmusik/blue'", "'fork/blue'"],
    ['!$IsWindows -or ', ''],
    ['$args.Count -or ', ''],
    [' -or $env:BLUE_TEST_EXPORT_DIR', ''],
    ['throw ', 'Write-Host '],
  ]) {
    assert.equal(hasWindowsExfatPreflight(source.replace(from, to)), false, from);
  }
});

test('only the newly created image can supply a partition to the exFAT fixture', () => {
  const source = readFileSync(new URL('./test-windows-exfat.ps1', import.meta.url), 'utf8');
  assert.doesNotMatch(
    source,
    /select (disk|volume)|-DiskNumber|-DriveLetter\b|\bnoerr\b|Remove-Item|-Recurse/i,
  );
  assert.match(source, /^\$command = "create vdisk file=.+" maximum=128 type=expandable.+"$/m);
  const steps = [
    'if (!$principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator))',
    "$case = 'engine::offline::tests::offline_wave_publication_on_selected_volume'",
    '--ignored --exact $case --list',
    '[guid]::NewGuid()',
    'Test-Path -LiteralPath $file',
    'diskpart.exe" /s $plan',
    '$identity = Get-ImageIdentity',
    'Mount-DiskImage -ImagePath $file -NoDriveLetter',
    '$devicePath = (Get-OwnedImage).DevicePath',
    '$disk = Get-OwnedDisk',
    "$disk.PartitionStyle -ne 'RAW'",
    'Initialize-Disk -InputObject $disk -PartitionStyle MBR',
    'New-Partition -InputObject (Get-OwnedDisk)',
    'Format-Volume -Partition (Get-OwnedPartition) -FileSystem exFAT',
    "$drive.DriveFormat -ne 'exFAT'",
    'cargo test --frozen --bin Blue -- --ignored --exact $case |',
    '$result -cnotcontains "test $case ... ok"',
    '1 passed; 0 failed; 0 ignored;',
    'Get-ChildItem -LiteralPath $folder.FullName -Force',
    '} finally {',
    'Dismount-DiskImage -InputObject (Get-OwnedImage)',
    'Wait-Job -Job $detach -Timeout 30',
    '$detached = @(Get-DiskImage -ImagePath $file)',
    '$detached.Count -ne 1 -or $detached[0].ImagePath -ne $file',
    '$detached[0].Attached -isnot [bool] -or $detached[0].Attached -or',
    '(Get-ImageIdentity) -ne $identity',
    '[IO.File]::Delete($file)',
    '[IO.Directory]::Delete($root.FullName)',
  ];
  let offset = 0;
  for (const guard of steps) {
    const found = source.indexOf(guard, offset);
    assert.notEqual(found, -1, guard);
    offset = found + guard.length;
  }
  assert.ok(source.includes('$fileId -isnot [string] -or $fileId -notmatch'));
  assert.ok(source.includes('$image[0].DevicePath -ne $devicePath'));
  assert.ok(source.includes("foreach ($flag in 'IsBoot', 'IsSystem', 'IsOffline', 'IsReadOnly')"));
  assert.ok(source.includes('$device.$flag -isnot [bool] -or $device.$flag'));
  assert.ok(source.includes('Assert-NotInUse $disk'));
  assert.ok(source.includes('Assert-NotInUse $partitions[0]'));
  assert.ok(source.includes("$disk.BusType -ne 'File Backed Virtual'"));
  assert.ok(source.includes('$disk.Size -ne 128MB'));
  assert.ok(source.includes('$disk.UniqueId -ne $diskId'));
  assert.ok(source.includes('$partitions[0].ObjectId -ne $created.ObjectId'));
});

test('Windows provisions the portable graph and proves the pinned frozen check finished', () => {
  const host = (draft) => draft.jobs['physical-midi'];
  for (const fragment of [
    'cargo fetch --locked --target x86_64-pc-windows-msvc',
    'rustc --edition=2024 blue-dev.rs',
    './target/blue-dev.exe portable check',
    'cargo check --frozen -p blue-data -p blue-host',
    'Finished `dev` profile',
  ]) {
    requireCommand(checks, 'DESKTOP_CHECKS', host, fragment);
  }
  const step = host(workflow(checks)).steps.find((s) => s.run?.includes('blue-dev.exe'));
  // Use the scratch directory and simulate a different future pin with Windows line endings.
  step.run =
    `printf 'channel = "1.99.0"\\r\\n' > rust-toolchain.toml\n` +
    step.run.slice(step.run.indexOf('pin=')).replace('./target/blue-dev.exe', 'cargo');
  const plan = '[D:\\blue\\rust Rust 1.99.0] cargo check --frozen -p blue-data -p blue-host';
  const done = '    Finished `dev` profile [unoptimized + debuginfo] target(s) in 6.59s';
  const passed = plan + '\r\n' + done;
  assert.equal(cargoResult(step, passed, 0, {}, ['portable', 'check']), 0);
  assert.notEqual(cargoResult(step, passed, 1), 0);
  for (const invalid of [
    plan,
    done,
    passed.replace('1.99.0', '1.98.0'),
    passed.replace('--frozen', '--locked'),
    passed.replace('blue-host', 'blue-data-wasm'),
    passed.replace('blue-host', 'blue-host --no-default-features'),
  ]) {
    assert.notEqual(cargoResult(step, invalid), 0);
  }
});

test('Windows warms the desktop with the native pinned launcher compiler', () => {
  const desktop = (draft) => draft.jobs['gpui-cross-platform'];
  const select = (draft) => desktop(draft).steps.find((step) => step.id === 'desktop_compiler');
  for (const fragment of ['rustup run "$pin"', '"$compiler" --version', '>> "$GITHUB_ENV"']) {
    requireCommand(checks, 'DESKTOP_CHECKS', desktop, fragment);
  }
  rejected(checks, 'DESKTOP_CHECKS', (draft) => {
    const { steps } = desktop(draft);
    steps.push(...steps.splice(steps.indexOf(select(draft)), 1));
  });
  const step = select(workflow(checks));
  // Exercise the real Bash path assembly and CRLF handling with a simulated Windows compiler.
  step.run = [
    'printf \'channel = "%s"\\r\\n\' "$PIN" > rust-toolchain.toml',
    'rustup() { [[ "$*" == "run 1.99.0 rustc --print sysroot" ]] || return 1; printf "%s\\r\\n" "$ROOT"; }',
    'compilerVersion() { printf "rustc %s (test)\\r\\n" "$VERSION"; }',
    step.run.replace('"$compiler" --version', 'compilerVersion'),
  ].join('\n');
  const root = 'D:\\Rust Tools\\1.99.0';
  const env = { PIN: '1.99.0', ROOT: root, VERSION: '1.99.0', GITHUB_ENV: 'summary' };
  const run = (extra) =>
    cargoResult(step, 'RUSTC=' + root + '\\bin\\rustc.exe', 0, { ...env, ...extra });
  assert.equal(run({}), 0);
  for (const extra of [
    { PIN: 'stable' },
    { VERSION: '1.99.01' },
    { RUSTC: 'caller' },
    { ROOT: 'relative' },
    { ROOT: root + '\nOTHER=1' },
  ]) {
    assert.notEqual(run(extra), 0);
  }
});

test('Windows launcher diagnostics report cpufeatures reasons without fingerprint values', () => {
  const job = workflow(checks).jobs['gpui-cross-platform'];
  const step = job.steps.find((s) => s.run?.includes('blue-dev.exe'));
  const filter = step.run.slice(step.run.indexOf("awk '"), step.run.lastIndexOf('grep -Fx'));
  const prefix =
    'INFO prepare_target{force=false package_id=cpufeatures v0.3.2 target="build-script-build"}: cargo::compiler::fingerprint:     dirty: ';
  const run = spawnSync('bash', ['-c', filter], {
    encoding: 'utf8',
    input: [
      prefix + 'EnvVarChanged { name: "RUSTC", old_value: None, new_value: Some("private") }',
      prefix + 'UnitDependencyInfoChanged { unit: UnitIndex(3) }',
      prefix.replace('0.3.2', '0.2.17') + 'EnvVarChanged { name: "OTHER" }',
      'error: build failed',
    ].join('\r\n'),
  });
  assert.equal(run.status, 0, run.stderr);
  assert.deepEqual(run.stdout.trim().split(/\r?\n/), [
    'cpufeatures v0.3.2 dirty: EnvVarChanged (RUSTC)',
    'cpufeatures v0.3.2 dirty: UnitDependencyInfoChanged',
    'error: build failed',
  ]);
});

test('the offline Windows launcher requires a warm desktop and one named test pass', () => {
  const desktop = (draft) => draft.jobs['gpui-cross-platform'];
  const name = 'launch::tests::reject_ambiguous_grants_and_compile_options_before_loading';
  const launcher = (draft) => desktop(draft).steps.find((step) => step.run?.includes(name));
  for (const fragment of [
    'rustc --edition=2024 --test',
    '../../rust/target/blue-dev-tests.exe\n',
    'gpui check > "$RUNNER_TEMP/override.log"',
    'Unset RUSTC before running blue-dev',
    'unset RUSTC',
    name,
    'CARGO_LOG=cargo::compiler::fingerprint=info',
    'blue-dev.exe gpui test',
    'grep -Fx "test $case_name ... ok"',
    'test result: ok. 1 passed',
  ])
    requireCommand(checks, 'DESKTOP_CHECKS', desktop, fragment);
  rejected(checks, 'DESKTOP_CHECKS', (draft) => {
    const { steps } = desktop(draft);
    const full = steps.findIndex((step) => step.run?.includes('desktop-full.log'));
    steps.splice(full, 0, ...steps.splice(steps.indexOf(launcher(draft)), 1));
  });
  // Exercise only the result pipeline with the stub, never write outside its scratch directory.
  const step = launcher(workflow(checks));
  step.run = step.run
    .slice(step.run.indexOf('case_name='))
    .replace('../../rust/target/blue-dev.exe', 'cargo');
  const passed = 'test ' + name + ' ... ok\r\ntest result: ok. 1 passed; 0 failed; 0 ignored;';
  assert.equal(cargoResult(step, passed, 0, {}, ['gpui', 'test', name]), 0);
  // A diagnostic stream must never supply the missing named pass on stdout.
  const [named, summary] = passed.split('\r\n');
  const fingerprint =
    'INFO prepare_target{package_id=cpufeatures v0.3.2 target="cpufeatures"}: cargo::compiler::fingerprint: dirty: UnitDependencyInfoChanged';
  assert.equal(
    cargoResult(step, summary, 0, { MOCK_STDERR: fingerprint + '\r\n' + named }, [
      'gpui',
      'test',
      name,
    ]),
    1,
  );
  assert.notEqual(cargoResult(step, passed, 1), 0);
  assert.notEqual(cargoResult(step, passed.replace(name, 'other')), 0);
  assert.notEqual(cargoResult(step, passed.replace('1 passed', '0 passed')), 0);
});

test('the Linux legacy Score negotiation case requires a runner and private Unix IPC', () => {
  const job = (draft) => draft.jobs.acoustic;
  rejected(audio, 'LEGACY_SCORE_IPC', (draft) => {
    const matrix = job(draft).strategy.matrix;
    matrix.include = matrix.include.filter((row) => row['target-id'] !== 'linux-x64');
  });
  rejected(audio, 'LEGACY_SCORE_IPC', (draft) => {
    const rows = job(draft).strategy.matrix.include;
    rows.find((row) => row['target-id'] === 'linux-x64').runner = 'windows-2022';
  });
  for (const fragment of [
    'ipc_dir=$(mktemp -d',
    'trap \'rm -rf -- "$ipc_dir"',
    'TMPDIR="$ipc_dir"',
    'BLUE_REQUIRE_LEGACY_ENGINE_TESTS=1',
    'BLUE_ENGINE_TRANSPORT=ipc',
    "-t 'declines an old sidecar'",
    '--reporter=json --outputFile="$ipc_dir/legacy.json"',
    "cases[0].status !== 'passed'",
  ]) {
    requireCommand(audio, 'LEGACY_SCORE_IPC', job, fragment);
  }
  const steps = job(workflow(audio)).steps;
  assert.ok(
    steps.some((step) =>
      step.run?.includes('src/main/engine-session-ownership.integration.test.ts'),
    ),
  );
  rejected(audio, 'LEGACY_SCORE_IPC', (draft) => {
    const step = job(draft).steps.find((step) => step.run?.includes('BLUE_ENGINE_TRANSPORT=ipc'));
    step.run = step.run.replace('BLUE_ENGINE_TRANSPORT=ipc', 'BLUE_ENGINE_TRANSPORT=tcp');
  });
});

test('legacy Score requires exactly one passing result for the named negotiation case', () => {
  const step = workflow(audio).jobs.acoustic.steps.find((entry) =>
    entry.run?.includes('BLUE_REQUIRE_LEGACY_ENGINE_TESTS'),
  );
  const code = step.run.split("<<'NODE'\n")[1].split('\nNODE')[0];
  const title =
    'declines an old sidecar through negotiation and still uses the same bridge for ordinary Score';
  const passed = { title, status: 'passed' };
  const dir = mkdtempSync(join(tmpdir(), 'blue-legacy-report-'));
  try {
    const path = join(dir, 'legacy.json');
    const run = (...assertionResults) => {
      writeFileSync(path, JSON.stringify({ testResults: [{ assertionResults }] }));
      return spawnSync(process.execPath, ['--input-type=module', '-', path], { input: code })
        .status;
    };
    assert.equal(run(passed), 0);
    assert.notEqual(run(), 0);
    assert.notEqual(run({ ...passed, title: 'another test' }), 0);
    assert.notEqual(run({ ...passed, status: 'skipped' }), 0);
    assert.notEqual(run({ ...passed, status: 'failed' }), 0);
    assert.notEqual(run(passed, passed), 0);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

const loopbackAction = './.github/actions/verify-rust-loopback';
const loopback = parse(
  readFileSync(
    new URL('../.github/actions/verify-rust-loopback/action.yml', import.meta.url),
    'utf8',
  ),
);

test('both loopback callers require explicit engine and library inputs and Windows teardown', () => {
  assert.equal(loopback.runs.using, 'composite');
  assert.equal(loopback.inputs.engine.required, true);
  assert.equal(loopback.inputs.library.required, true);
  const [run, cleanup] = loopback.runs.steps;
  assert.equal(run.shell, 'bash');
  assert.equal(run['working-directory'], 'rust');
  assert.equal(run.if, '${{ !cancelled() }}');
  assert.equal(run.env.BLUE_ENGINE_PATH, '${{ inputs.engine }}');
  assert.equal(run.env.BLUE_ZMQ_LIBRARY, '${{ inputs.library }}');
  assert.ok(!run['continue-on-error'] && !cleanup['continue-on-error']);
  assert.equal(cleanup.shell, 'pwsh');
  assert.equal(cleanup.if, "${{ !cancelled() && runner.os == 'Windows' }}");
  assert.equal(cleanup.env.BLUE_ENGINE_PATH, '${{ inputs.engine }}');
  assert.ok(cleanup.run.includes('Get-Process') && cleanup.run.includes('if ($left) { throw'));
});

test('Windows packaging tests the installed pair after EXE upload', () => {
  const steps = (draft) => packageJob(draft).steps;
  for (const fragment of ['blue-engine.exe', 'libzmq.dll', 'Programs/Blue Test']) {
    requireCommand(packages, 'INSTALLED_LOOPBACK', packageJob, fragment);
  }
  for (const [from, to] of [
    ['"library=$library"', '"library=$env:BLUE_ZMQ_LIBRARY"'],
    [
      '"engine=$engine"',
      String.raw`"engine=$env:GITHUB_WORKSPACE\native\blue-engine\dist\win32-x64\blue-engine.exe"`,
    ],
    ['Join-Path $base', 'Join-Path $env:GITHUB_WORKSPACE'],
    ["Join-Path $destination 'libzmq.dll'", "Join-Path $base 'libzmq.dll'"],
    ["Join-Path $destination 'blue-engine.exe'", "Join-Path $base 'blue-engine.exe'"],
  ]) {
    rejected(packages, 'INSTALLED_LOOPBACK', (draft) => {
      const paths = steps(draft).find((step) => step.id === 'installed_loopback_paths');
      paths.run = paths.run.replace(from, to);
    });
  }
  for (const key of ['engine', 'library']) {
    rejected(packages, 'INSTALLED_LOOPBACK', (draft) => {
      steps(draft).find((step) => step.uses === loopbackAction).with[key] = 'build-output';
    });
  }
  rejected(packages, 'INSTALLED_LOOPBACK', (draft) => {
    const jobs = steps(draft);
    jobs.unshift(
      ...jobs.splice(
        jobs.findIndex((step) => step.uses === loopbackAction),
        1,
      ),
    );
  });
});

test('Windows smoke checks require the exact desktop command and named discovery passes', () => {
  const smoke = (draft) =>
    draft.jobs['gpui-cross-platform'].steps.find((step) => step.run?.includes('desktop-tests.log'));
  for (const override of [{ shell: 'pwsh' }, { 'working-directory': 'rust' }]) {
    rejected(checks, 'DESKTOP_CHECKS', (draft) => Object.assign(smoke(draft), override));
  }
  for (const fragment of [
    '--exact ',
    '--locked ',
    'managed_transport_is_checked',
    'windows_zmq_library_discovery',
    '14 passed;',
  ]) {
    rejected(checks, 'DESKTOP_CHECKS', (draft) => {
      // A matching command in a different step cannot qualify the smoke run.
      const step = smoke(draft);
      draft.jobs['gpui-cross-platform'].steps.push({ if: step.if, run: step.run.split('\n')[1] });
      step.run = step.run.replace(fragment, '');
    });
  }
});

test('Windows packaging tests credential requirements and rotation with the installed DLL', () => {
  const probe = (draft) => packageJob(draft).steps.find((step) => step.id === 'installed_curve');
  const name =
    'engine::zmq::tests::loopback_tcp_requires_credentials_and_rotates_both_keys_per_launch';
  const step = probe(workflow(packages));
  const passed = `test ${name} ... ok\r\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured;`;
  const args = ['test', '--locked', '-p', 'blue-host', '--lib', '--', '--ignored', '--exact', name];
  assert.equal(cargoResult(step, passed, 0, {}, args), 0);
  assert.notEqual(cargoResult(step, passed, 1), 0);
  for (const fragment of [name, '... ok', '1 passed;', '0 ignored;']) {
    assert.notEqual(cargoResult(step, passed.replace(fragment, 'changed')), 0);
  }
  for (const change of [
    (step) => {
      step.env.BLUE_ZMQ_LIBRARY = 'build-output';
    },
    (step) => {
      step['continue-on-error'] = true;
    },
    (step) => {
      step.if = 'always()';
    },
    (step) => {
      step.run = step.run.replace('--ignored', '');
    },
    (step) => {
      step.run = step.run.replace(name, 'renamed');
    },
  ]) {
    rejected(packages, 'INSTALLED_LOOPBACK', (draft) => change(probe(draft)));
  }
});

test('Rust loopback keeps the reviewed client, probe, test and cleanup linked', () => {
  const job = (draft) => draft.jobs.acoustic;
  for (const fragment of [
    'bash apps/blue/packaging/zmq.sh "$CLIENT_ID"',
    '--probe-csound --json',
    'native/blue-engine/dist/$TARGET_ID/blue-engine',
  ]) {
    requireCommand(audio, 'RUST_LOOPBACK', job, fragment);
  }
  for (const id of ['build_audio', 'loopback_client', 'loopback_probe', 'loopback_unix']) {
    rejected(audio, 'RUST_LOOPBACK', (draft) => {
      job(draft).steps.find((step) => step.id === id).id = 'renamed';
    });
  }
  rejected(audio, 'RUST_LOOPBACK', (draft) => {
    job(draft).strategy.matrix.mode = ['one'];
  });
  for (const row of job(workflow(audio)).strategy.matrix.include) {
    rejected(audio, 'RUST_LOOPBACK', (draft) => {
      const matrix = job(draft).strategy.matrix;
      matrix.include = matrix.include.filter((item) => item.runner !== row.runner);
    });
    rejected(audio, 'RUST_LOOPBACK', (draft) => {
      job(draft).strategy.matrix.include.find((item) => item.runner === row.runner)['client-id'] =
        'wrong';
    });
  }
  for (const change of [{ if: false }, { with: {} }, { 'continue-on-error': true }]) {
    rejected(audio, 'RUST_LOOPBACK', (draft) => {
      Object.assign(
        job(draft).steps.find((step) => step.uses === loopbackAction),
        change,
      );
    });
  }
});

test(
  'Unix loopback publishes only a ready Csound 7 engine',
  { skip: process.platform === 'win32' },
  () => {
    const step = workflow(audio).jobs.acoustic.steps.find((item) => item.id === 'loopback_unix');
    const root = mkdtempSync(join(tmpdir(), 'blue probe-'));
    try {
      const dist = join(root, 'native/blue-engine/dist/linux-x64');
      mkdirSync(dist, { recursive: true });
      const engine = join(dist, 'blue-engine');
      const output = join(root, 'output');
      writeFileSync(
        engine,
        '#!/bin/sh\n[ "$1 $2" = "--probe-csound --json" ] && [ "$CSOUND_LIBRARY_PATH" = "fixture" ] || exit 2\necho "$PROBE"\nexit "$STATUS"\n',
        { mode: 0o700 },
      );
      function run(ready, major, status = 0) {
        writeFileSync(output, '');
        const child = spawnSync('bash', ['-eo', 'pipefail', '-c', step.run], {
          env: {
            PATH: process.env.PATH,
            GITHUB_OUTPUT: output,
            GITHUB_WORKSPACE: root,
            TARGET_ID: 'linux-x64',
            LIBCSOUND_PATH: 'fixture',
            BLUE_ZMQ_LIBRARY: engine,
            PROBE: JSON.stringify({ ready, csound: { major } }),
            STATUS: String(status),
          },
        });
        assert.ifError(child.error);
        assert.equal(
          readFileSync(output, 'utf8'),
          child.status === 0 ? 'engine=' + engine + '\n' : '',
        );
        return child.status;
      }
      assert.equal(run(true, 7), 0);
      assert.notEqual(run(false, 7), 0);
      assert.notEqual(run(true, 6), 0);
      assert.notEqual(run(true, 7, 1), 0);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  },
);

// Exercise the actual GitHub Bash steps with synthetic libtest output and no build.
function cargoResult(step, output, status = 0, paths = {}, expectedArgs) {
  const cwd = mkdtempSync(join(tmpdir(), 'blue-workflow-'));
  try {
    const stub =
      'cargo() { printf "%s\\n" "$@" > cargo-args; printf "%s\\n" "$RESULT"; if [[ -n "$MOCK_STDERR" ]]; then printf "%s\\n" "$MOCK_STDERR" >&2; fi; return "$STATUS"; }\n';
    const tools =
      'node() { if [[ "$1" = toolchain.mjs ]]; then echo 1.91.0; else command node "$@"; fi; }\nrustc() { echo "release: 1.91.0"; }\n';
    const run = spawnSync('bash', ['-eo', 'pipefail', '-c', stub + tools + step.run], {
      cwd,
      encoding: 'utf8',
      env: {
        PATH: process.env.PATH,
        HOME: cwd,
        BLUE_ENGINE_PATH: process.execPath,
        BLUE_ZMQ_LIBRARY: process.execPath,
        LIBCSOUND_PATH: process.execPath,
        ...paths,
        RUNNER_TEMP: '.',
        GITHUB_STEP_SUMMARY: 'summary',
        RESULT: output,
        STATUS: String(status),
      },
    });
    assert.ifError(run.error);
    if (expectedArgs) {
      assert.deepEqual(
        readFileSync(join(cwd, 'cargo-args'), 'utf8').trimEnd().split(/\r?\n/),
        expectedArgs,
      );
    }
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

test('Rust loopback requires all three named ignored cases to run serially and pass', () => {
  const { steps } = loopback.runs;
  const loop = steps.find((step) => step.id === 'loopback_tests');
  assert.match(
    loop.run,
    /^cargo test --locked -p blue-host --test loopback_tcp -- --ignored --exact --test-threads=1 "\$\{cases\[@\]\}" \|/m,
  );
  const source = readFileSync(
    new URL('../rust/crates/blue-host/tests/loopback_tcp.rs', import.meta.url),
    'utf8',
  );
  const names = Array.from(source.matchAll(/^fn (loopback_tcp_\w+)\(\)/gm), ([, name]) => name);
  assert.equal(names.length, 3);
  const output = names.map((name) => 'test ' + name + ' ... ok');
  output.push('test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;');
  const passed = output.join('\r\n');
  const expectedArgs = [
    'test',
    '--locked',
    '-p',
    'blue-host',
    '--test',
    'loopback_tcp',
    '--',
    '--ignored',
    '--exact',
    '--test-threads=1',
    ...names,
  ];
  assert.equal(cargoResult(loop, passed, 0, {}, expectedArgs), 0);
  for (const name of ['BLUE_ENGINE_PATH', 'BLUE_ZMQ_LIBRARY', 'LIBCSOUND_PATH']) {
    for (const path of [
      '',
      'relative',
      join(tmpdir(), 'no-such-blue-file-' + process.pid),
      tmpdir(),
    ]) {
      assert.notEqual(cargoResult(loop, passed, 0, { [name]: path }), 0);
    }
  }
  assert.notEqual(cargoResult(loop, passed, 1), 0);
  assert.notEqual(cargoResult(loop, passed.replace('3 passed', '0 passed')), 0);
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

test('installer caches exclude project products and invalidate both native triplets and Cargo inputs', () => {
  requireCommand(packages, 'DESKTOP_DEPENDENCY_CACHE', packageJob, 'VCPKG_BINARY_SOURCES');
  for (const input of [
    'apps/blue/packaging/zmq.sh',
    'native/blue-engine/triplets/*',
    'native/blue-engine/vcpkg.json',
    'native/blue-engine/vcpkg-configuration.json',
    'apps/blue/rust-toolchain.toml',
    'apps/blue/Cargo.lock',
    'rust/crates/blue-host/Cargo.toml',
    'rust/crates/blue-data/Cargo.toml',
  ]) {
    rejected(packages, 'DESKTOP_DEPENDENCY_CACHE', (draft) => {
      const options = packageJob(draft).steps.find((step) => step.with?.key?.includes(input)).with;
      options.key = options.key.replace(input, 'unused');
    });
  }
  for (const key of ['blue-test-release', 'blue-installer-vcpkg']) {
    for (const change of [
      (options) => {
        options.path += '\ndist/payload';
      },
      (options) => {
        options['restore-keys'] = 'Linux-';
      },
      (options) => {
        options.key = options.key.replace('env.BUILD_IMAGE', 'runner.os');
      },
    ]) {
      rejected(packages, 'DESKTOP_DEPENDENCY_CACHE', (draft) => {
        change(packageJob(draft).steps.find((step) => step.with?.key?.includes(key)).with);
      });
    }
  }
  rejected(packages, 'DESKTOP_DEPENDENCY_CACHE', (draft) => {
    const cache = packageJob(draft).steps.find((step) =>
      step.with?.key?.includes('blue-test-release'),
    );
    cache.with.path = cache.with.path.replace('build/blue-', 'unused');
  });
});

// Simulate the Type 2 wrapper without FUSE. Run the real AppRun script, the
// package verifier and the downloaded-image workflow against the same fixture.
test(
  'AppImage scratch survives only outside the checked Blue profile',
  { skip: process.platform === 'win32' },
  (t) => {
    const root = mkdtempSync(join(tmpdir(), 'blue-image-'));
    t.after(() => rmSync(root, { recursive: true, force: true }));
    const packaging = new URL('../apps/blue/packaging/', import.meta.url);
    const installer = readFileSync(new URL('installers.sh', packaging), 'utf8');
    const launcher = installer.match(/"\$app\/AppRun" <<'RUN'\n([\s\S]+?)\nRUN\n/)[1];
    const image = join(root, 'blue-linux-x64-1.2.3-0123456789ab.AppImage');
    const app = join(root, 'payload', 'blue-test');
    mkdirSync(app, { recursive: true });
    writeFileSync(join(app, 'blue-version.txt'), '1.2.3\n');
    const executable = (file, body) => writeFileSync(file, body, { mode: 0o755 });
    executable(join(root, 'payload', 'AppRun'), launcher);
    executable(
      image,
      `#!/bin/sh
set -eu
payload="$(dirname "$0")/payload"
if [ "$1" = --appimage-extract ]; then cp -R "$payload" squashfs-root; exit 0; fi
test "$APPIMAGE_EXTRACT_AND_RUN" = 1
extracted="$TMPDIR/appimage_extracted_0123456789abcdef0123456789abcdef"
cp -R "$payload" "$extracted"
exec "$extracted/AppRun" "$@"
`,
    );
    const env = {
      PATH: process.env.PATH,
      GITHUB_SHA: '0123456789abcdef',
      GITHUB_EVENT_NAME: 'push',
    };
    if (process.platform === 'darwin') {
      executable(join(root, 'timeout'), '#!/bin/sh\nshift 3\nexec "$@"\n');
      env.PATH = root + ':' + env.PATH;
    }
    const verify = fileURLToPath(new URL('verify-installed.py', packaging));
    const check = workflow('appimage-compat').jobs.test.steps.at(-1).run;
    const run = (command, args) =>
      spawnSync(command, args, { cwd: root, env, encoding: 'utf8', timeout: 15000 });
    for (const leftover of ['', 'TMPDIR', 'XDG_RUNTIME_DIR', 'HOME', 'XDG_STATE_HOME']) {
      executable(
        join(app, 'Blue'),
        `#!/bin/sh
set -eu
${leftover ? 'touch "$' + leftover + '/blue-write"' : ''}
case "$1" in
  --blue-package-probe) echo blue-package-probe-v1 ;;
  --blue-package-verify-*) echo "blue-package-\${1#--blue-package-verify-}-v1 1.2.3" ;;
  *) exit 1 ;;
esac
`,
      );
      const python = run('python3', [
        '-c',
        'import runpy,sys; sys.platform="linux"; sys.argv.pop(0); runpy.run_path(sys.argv[0],run_name="__main__")',
        verify,
        image,
        '1.2.3',
      ]);
      const compatibility = run('bash', ['-c', check]);
      for (const result of [python, compatibility]) assert.ifError(result.error);
      if (leftover) {
        assert.equal(python.status, 1, python.stderr);
        assert.match(python.stderr, /probe left files in the disposable profile/);
        assert.notEqual(compatibility.status, 0);
        assert.match(compatibility.stderr, /rmdir/);
      } else {
        assert.equal(python.status, 0, python.stderr);
        assert.equal(compatibility.status, 0, compatibility.stderr);
        assert.equal(compatibility.stdout.trim().split('\n').length, 8);
      }
    }
  },
);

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
    [['bash apps/blue/packaging/appimage-tools.sh', '${{ github.token }}']],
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

test('tagged beta publication cannot leak into rehearsals or skip verification', () => {
  const failures = (draft) => checkBetaWorkflow(draft).filter((check) => !check.ok);
  assert.deepEqual(failures(workflow('release')), []);
  for (const mutate of [
    (w) => {
      Object.assign(w.jobs['verify-assets'].steps[2].with, {
        'run-id': 42,
        'github-token': 'token',
      });
    },
    (w) => {
      w.jobs['publish-release'].steps[2].with['digest-mismatch'] = 'ignore';
    },
    (w) => {
      w.jobs['publish-release'].steps.push({ run: 'echo extra' });
    },
    (w) => {
      w.jobs['validate-version'].steps.splice(2, 1);
    },
    (w) => {
      delete w.on.workflow_dispatch;
    },
    (w) => {
      w.permissions.contents = 'write';
    },
    (w) => {
      delete w.jobs['publish-release'].if;
    },
    (w) => {
      w.jobs['verify-assets'].environment = 'release';
    },
    (w) => {
      w.jobs.package.with['release-version'] = '';
    },
    (w) => {
      w.jobs['verify-assets'].steps.find((s) => s.id === 'candidate').if = 'always()';
    },
    (w) => {
      w.jobs['publish-release'].steps.at(-1).env.TAG_OBJECT = '';
    },
    (w) => {
      w.jobs['publish-release'].steps.find((s) => s.with?.['artifact-ids']).with['artifact-ids'] =
        '123';
    },
    (w) => {
      w.jobs['validate-version'].steps[0].with.ref = 'develop';
    },
    (w) => {
      w.jobs['verify-assets'].steps.find((s) => s.run?.endsWith(' prepare')).run = 'echo skipped';
    },
  ]) {
    const draft = workflow('release');
    mutate(draft);
    assert.ok(failures(draft).length > 0, String(mutate));
  }
  for (const lane of ['pr', 'develop']) {
    rejected(lane, 'DESKTOP_CALL', (w) => {
      w.jobs.installers.with = { 'release-version': '3.0.0-beta.8' };
    });
  }
});
