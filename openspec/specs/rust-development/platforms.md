# Desktop platform inventory

Source baseline `7ccd58da3` (through Phase 113). This review covers Blue-owned Rust and GPUI code, its engine interfaces and desktop delivery. It excludes Electron maintenance, third-party internals and project scripts. Source paths show intended behavior. Only recorded tests establish runtime or hardware coverage. Update affected entries with a revision and evidence when coverage changes.

## Open platform gaps

- **Cancel input.** [Phase 424](evidence.md#phase-424-simulated-cancel-dispatch) separates test-client delivery from worker and file cleanup on three hosts. Time an installed click with physical input and a trace of the engine's last synthesized block to qualify those boundaries.

- **Installed first edit.** [Phase 425](evidence.md#installed-linux-measurements) used Xvfb and software Vulkan. Repeat the balanced cache and input conditions in an isolated account with authorized native graphics access. Calibrate the display independently and trace presentation, renderer CPU activity and shortcut delivery. Keep cache state and all raw trials.

- **Linux prompt choices.** [Phase 244b](../desktop-workbench/evidence.md#phase-244b-linux-prompt-choices) exercised the stock fallback and production prompt on a macOS test host. Repeat Cancel, Don’t Save and Save with mouse and keyboard on X11 and Wayland over dirty Score editors, including long paths, concurrent warnings and Quit. Recheck native macOS and Windows prompts separately.

### Physical MIDI input

[Application MIDI](../desktop-workbench/evidence.md#application-midi-input--lifetime-and-consent) uses [one service](../../../apps/blue/src/workbench/midi/devices/service.rs) for all projects. Apply in Settings connects explicitly enabled sources. Prior enabled startup grants carry forward. Use Rescan to retry failures. The [original panel-owned reader](../desktop-workbench/evidence.md#phase-1035-managed-midi-input) has been retired. MIDI file import and the on-screen keyboard remain separate paths.

[Phase 113.5](../../roadmap.md#phase-1135-cross-platform-physical-midi-input) introduced the [native adapter](../desktop-workbench/evidence.md#phase-1135-native-midi-adapter). The [MIDI lifecycle change](../../changes/simplify-midi-input/tasks.md) makes midir the desktop input path. The owner played an MPKmini2 with the Apple silicon trial. Intel macOS is excluded by the receiver alignment restriction. Linux ALSA and Windows WinMM poll endpoint identity. Unreported driver overruns and removal followed by rapid identical replacement may escape detection. Verify actual connections, held notes, loss, panic and reconnection with installed packages on each platform. Portable consumers still opt into the host feature separately.

### Managed Project Audio

[Engine and device settings](../desktop-workbench/evidence.md#phase-151-realtime-settings-and-device-choices) passed macOS runtime and driver inventory checks. Verify named outputs, hot-plug and channel counts on each supported driver. Hardware with identical selectors, names, reported interfaces and channel counts cannot be distinguished by the current inventory.

**Managed transport.** The [host](../../../rust/crates/blue-host/src/engine.rs) supports private Unix IPC and protected Windows loopback TCP. [Desktop lookup](../../../apps/blue/src/engine/server.rs) handles packaged libraries. The [Phase 128 diagnostic](../desktop-workbench/evidence.md#phase-128-desktop-qualification) described the older build. See the [Windows CI results](#phase-336-native-audio-verification) and [remaining release checks](../../changes/add-windows-engine-transport/tasks.md).

Windows release requires authenticated engine control and a protected event channel for both Rust and Electron. The [CURVE implementation](../host-execution/evidence.md#authenticated-engine-sockets) has real loopback evidence on macOS and Windows. Test installed DLL loading and both clients on the release candidate against the [engine protocol](../../../native/blue-engine/README.md), including physical device loss and audible note release. The older Score-only test profile in [CsoundEngine](../../../native/blue-engine/src/engine/CsoundEngine.cpp) defaults on for Apple Silicon macOS. Other targets require `BLUE_RUNTIME_SCORE_TEST_PROFILE=1` for that profile. Its null audio, sample rate, block size and channel checks still apply. Desktop shared playback has separate admission rules.

### Physical Mixer acceptance

These release checks remain **open**. Compiler fixtures, synthetic captures and successful macOS tests cannot establish physical audio timing or native Windows and Linux behavior.

- [Mute and solo tasks](../../../specs/111-mixer-mute-solo/tasks.md) T065, T082 and T090 require the [physical protocol](../../../specs/111-mixer-mute-solo/quickstart.md) with actual output and loopback. Record the device and reference configuration, 100 warmed UI-to-audio transitions for Score and Blue Live with 32 sources and 64 sends, and publication across more than 256 routes. Each transition must settle within 100 ms without intermediate audible combinations, a transport jump or retrigger.
- T084 and T092 in the same plan require native Windows path, data, history, browser, engine, float and gate checks. Record the app, engine and driver identities. Keep simulated, skipped and hardware observations separate.
- [Mixer optimization T059](../../../specs/118-mixer-optimization/tasks.md) requires separate Windows and Linux results for layout, routing, generation and managed playback. Generate pinned baseline and candidate inputs with the same exporter. Retain input, binding, CSD, runtime, build and exporter identities with raw captures. Exercise paths with spaces and native artifact handling. Run all 72 workload, rate and block combinations on each platform with at least seven paired full-window trials per case. Independently repeat apparent regressions above 5% and record scoped findings. Preserve the accepted macOS shortfall and leave unmeasured platform outcomes open.

### Desktop startup and termination

[Desktop startup](../../../apps/blue/src/main.rs) checks Linux GPUI's selected compositor before installing preferences or listeners. An invisible headless desktop is rejected. Package probes and command-line compilation bypass this check. [Signal handling](../../../apps/blue/src/lifecycle/signals.rs) covers macOS and Linux SIGINT and SIGTERM. Windows uses native GPUI shutdown. Verify no-display failure, X11 and Wayland startup, native termination during render and Windows session end separately from simulated tests.

### Distribution and automated verification

At `40dad0cc2` the [Windows desktop and cross-platform suites](../desktop-workbench/evidence.md#windows-project-opening-and-replacement) and [Windows host checks](../host-execution/evidence.md#windows-audio-picker-and-mixer-grants) passed. See [installer reuse](evidence.md#hosted-installer-reuse) for the separate packaging measurements and verification limits.

- [Native test installers](../../../apps/blue/packaging/README.md) cover Apple silicon, Windows x64 and Linux x64. Distinguish build and extraction checks from installation, real audio, display, signing and release acceptance.

- [Local packaging](../../../apps/blue/macos.sh) builds an unsigned Finder app with the local icon, engine, examples and notices. [Source isolation](../../../scripts/rust-source-check.mjs) requires macOS. [Installer CI](../../../.github/workflows/desktop-packages.yml) also targets Linux and Windows. Check clean installation, launch outside the checkout, dependency discovery, optional components, icons, notices, updates and rollback on each target.
- [Rust CI](../../../.github/workflows/desktop-checks.yml) configures full desktop suites on macOS, Linux and Windows, additional Windows smoke checks, portable parity and separate input checks. The [audio job](../../../.github/workflows/audio-clip-correctness.yml) requires both real Rust loopback cases on each of those platforms with stock Csound, the built engine and the separately built client library. This tests the host outside the installer. [Workflow checks](evidence.md#phase-231-windows-verification) do not establish a passing native run. Inspect jobs on the candidate revision and keep native device, window manager and audible qualification separate.
- [Font registration](../../../apps/blue/src/fonts.rs) embeds Roboto on all targets. The native glyph test uses Apple's text system. [Nested bank qualification](../desktop-workbench/evidence.md#phase-203a-nested-bsb-banks) checked macOS native Roboto and missing-face substitution, and simulated pointer input on macOS and Linux. Windows input and Linux and Windows native font metrics remain unverified. Physical pointer checks remain open on all three systems.

The [hosted Rust run](https://github.com/kunstmusik/blue/actions/runs/50835966254) inspected in Phase 180 tested `f45e822eaaca`. Ubuntu portable parity, the three feature-gated MIDI jobs and the Linux and Windows desktop build and headless jobs passed. The macOS `gpui` job failed in [Check the desktop app without an audio device](https://github.com/kunstmusik/blue/actions/runs/50835966254/job/156895205324). These are historical results. Current candidate CI and physical qualification remain open.

Subsequently, [hosted Rust run 50938527945](https://github.com/kunstmusik/blue/actions/runs/50938527945) at `597ff7f7f` passed all 7 jobs: Ubuntu `parity`, macOS `gpui`, Linux and Windows desktop build and headless checks, and the three feature-gated `physical-midi` jobs. Physical audio and MIDI hardware qualification, Windows managed engine transport, and packaged release installers remain open.

The [manual performance workflow](../../../.github/workflows/performance.yml) collects [headless diagnostics](evidence.md#manual-rust-desktop-diagnostics). The [Windows paired release comparison](evidence.md#windows-server-2022-x86-64) passed. The [isolated hosted repeat](evidence.md#phase-358g-windows-generated-csd-isolation) found no consistent Generated CSD or small-project slowdown. Dedicated Windows measurements remain open. For a default debug dispatch, check the revision, pinned toolchain and complete logs for all three runners. Keep these separate from controlled display and installed performance checks.

## Native conventions with alternative paths

- **Menus and quit.** [AppKit](../../../apps/blue/src/macos.rs) updates Follow and Loop checkmarks and intercepts Dock Quit. The [menu row](../../../apps/blue/src/menus.rs) serves other platforms. [Application commands](../../../apps/blue/src/main.rs) and [render shutdown](../../../apps/blue/src/workbench/offline.rs) share quit handling. Exercise dirty and cancelled closes, active renders, focus changes and detached windows.
- **Input and geometry.** [Panel shortcuts](../../../apps/blue/src/workbench/registry.rs), [zoom](../../../apps/blue/src/zoom.rs) and [Clip copy-drag](../../../apps/blue/src/workbench/clips/view.rs) select platform modifiers. [Frame bounds](../../../apps/blue/src/window_layout/bounds.rs) compensate for AppKit window sizing. [Ruler](../../../apps/blue/src/workbench/timeline/ruler.rs) and [transport text](../../../apps/blue/src/workbench/transport/display.rs) adjust rendering. The [BSB canvas](../../../apps/blue/src/workbench/bsb/designer.rs) checks the platform modifier for click-to-paste, matching [Electron's Meta gesture](../../../packages/blue-app/src/renderer/components/workbench/panels/orchestra/bsb/BSBInterfaceCanvas.tsx). Check its reachability separately from keyboard paste. Compare shortcuts, restore, scaling and monitor moves on each native desktop.
- **Crash recovery.** [Phase 230](../desktop-workbench/evidence.md#phase-230-project-recovery) uses standard native paths, file leases, atomic staging and GPUI prompts. The macOS tests simulate windows and use real temporary files. Verify Windows sharing modes, Linux locks, network storage behavior and actual native prompt focus, truncation and ordering on all desktops before qualification.
- **Storage and discovery.** [Preferences](../../../apps/blue/src/zoom/preferences.rs) and [library profiles](../../../rust/crates/blue-host/src/libraries/discovery.rs) select Application Support, APPDATA or XDG configuration roots. [Recents](../../../apps/blue/src/recents/storage.rs) encode native paths. Check the [native repository](../../../rust/crates/blue-host/src/libraries.rs) with Electron, including non-ASCII profiles, concurrent writes, recovery and shutdown.
- **Engine services.** [Csound discovery](../../../native/blue-engine/src/csound/CsoundLoader.cpp), [owner monitoring](../../../native/blue-engine/src/process/OwnerMonitor.cpp), [audio scheduling](../../../native/blue-engine/src/engine/AudioThreadScheduling.cpp) and [confined output](../../../native/blue-engine/src/csound/ConfinedRender.cpp) have OS branches. Verify native runtime discovery, parent exit, scheduling fallback and output publication on supported filesystems.

## File identity checks to qualify on Windows

[Offline exports](../../../apps/blue/src/engine/offline.rs) compare the reserved directory by device and inode on Unix and normally by a retained volume and 128-bit file ID on Windows. For verified local exFAT exports with unsupported extended IDs, use the directory pin described below. [Instrument replacement](../../../apps/blue/src/workbench/orchestra/menu/files.rs) checks a retained Windows file identity even if length and modification time match. CI must report named passes for changed parents, changed files and readers denying delete sharing. The Windows host job also names three managed recording cleanup cases. At Phase 347 the host and its tests passed `node rust/toolchain.mjs portable check --locked --offline -p blue-host --no-default-features --target x86_64-pc-windows-msvc --tests` on Apple silicon. At `069fa88c0`, the [native Windows desktop run](../desktop-workbench/evidence.md#phase-341-check-windows-export-identities) passed all three named export tests and the substituted CSD case on the runner volume. File identity checks do not remove the race after the last comparison. Staged files use the existing same-file handle comparison. ReFS, network and removable volumes remain unqualified.

On disposable Windows exFAT storage, publish a new Rust audio export to a free name and verify the audio. Repeat with a competing file created at the destination after staging. Require refusal with the competing bytes intact and check stage cleanup in both cases. Record any ID or publication limitation. [Rust publication](evidence.md#render-publication-on-removable-media) uses `persist_noclobber`. [Electron’s exclusive hard-link publication](../desktop-workbench/evidence.md#direct-render-cancellation-gap) refuses filesystems without hard links. That refusal provides no Rust filesystem evidence.

[Managed Track copies](../../../rust/crates/blue-host/src/engine/session.rs) pin each file during the run. [Windows cleanup](../../../rust/crates/blue-host/src/engine/session/staged_file.rs) compares volume and file IDs before deleting by handle. The [native Windows host run](../host-execution/evidence.md#phase-341-managed-recording-cleanup) at `069fa88c0` passed all three named recording checks and the separate PowerShell descendant test. The [external generator](../../../rust/crates/blue-host/src/external.rs) assigns suspended PowerShell to a private job before resuming it. The Windows host job selects the [descendant timeout test](../../../rust/crates/blue-host/tests/external.rs). The [Windows host job](https://github.com/kunstmusik/blue/actions/runs/52503808033/job/162432158242) at `303c03b04` reported the named pass with no ignored cases and two filtered out. The [Unix checks](evidence.md#external-generator-cleanup) cover cancellation and inherited pipes on macOS and Linux.

### Phase 348 WAV publication on disposable storage

Use an existing disposable local folder directly under a mounted Windows drive, without junctions or links. From the repository root in PowerShell, replace the example drive and folder with that location. Verify the filesystem separately before testing. The [ignored test](../../../apps/blue/src/engine/offline/tests.rs) works on other filesystems as a control and does not identify, create or format a volume.

```powershell
$folder = Get-Item -LiteralPath 'E:\BlueTest' -ErrorAction Stop
if (-not $folder.PSIsContainer -or $folder.Parent.FullName -ne $folder.Root.FullName -or
    ($folder.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    throw 'Choose an existing local directory without redirection.'
}
$drive = [System.IO.DriveInfo]::new($folder.Root.FullName)
if ([string]$drive.DriveType -notin 'Fixed', 'Removable') { throw 'Choose a local drive.' }
$drive | Select-Object Name, DriveFormat, DriveType
if (-not ($drive.DriveFormat -eq 'exFAT')) { throw 'Choose an exFAT volume.' }
$previous = $env:BLUE_TEST_EXPORT_DIR
try {
    $env:BLUE_TEST_EXPORT_DIR = $folder.FullName
    node rust/dev.mjs ui-test --bin Blue -- --ignored --exact engine::offline::tests::offline_wave_publication_on_selected_volume
    if ($LASTEXITCODE -ne 0) { throw 'WAV publication check failed.' }
} finally {
    $env:BLUE_TEST_EXPORT_DIR = $previous
}
```

Require one named pass. Record the commit, Windows version, volume type, filesystem, test output and any identity, move or cleanup error. The test uses a fresh temporary child directory, validates and publishes a synthetic 48 kHz stereo PCM16 WAV through the desktop's offline audio path, then reads back all 48,000 frames. A second staged WAV must fail with `AlreadyExists` when another writer creates the destination before publication. Both files must keep their bytes, with no staging entries after either attempt. The test closes its temporary directory explicitly. It exercises the filesystem boundary without running Csound, opening a device or testing the installed application's picker. Electron publication, concurrent changes during the final move and crash durability require separate evidence.

The Apple silicon control passed on local APFS with the new test against `f51238641`. The enclosing disposable directory was empty afterward. On [Windows Server 2022 at f2924ea27](https://github.com/kunstmusik/blue/actions/runs/52654963847/job/162949104683) the [hosted check](../../../scripts/test-windows-exfat.ps1) created a disposable 128 MiB file-backed virtual disk, verified exFAT and ran the named test. Destination::new returned error 87 before staging. The [repeat at ddb62a779](https://github.com/kunstmusik/blue/actions/runs/52655492873/job/162950792886) failed at the same point. Both jobs confirmed detachment and scratch cleanup. This failure preceded the no-clobber move and was independent of Electron’s hard-link behavior.

The [corrected Windows job](https://github.com/kunstmusik/blue/actions/runs/52659767202/job/162964868555) at `12a64f8a7` reported Microsoft Windows NT 10.0.20348.0, File Backed Virtual, exFAT. The full suite passed 2,892 with 281 ignored. The separate `engine::offline::tests::offline_wave_publication_on_selected_volume` run passed exactly once with zero ignored, and the script verified the empty scratch directory, detached image and cleanup. The expanded case also checked a different directory, successful and competing CSD export, rollback after a same-stamp replacement and an in-place edit. The exFAT fallback includes a conditional busy-reader and writer check. The log reports the filesystem and overall pass without logging the selected ID API. The [Windows host check](https://github.com/kunstmusik/blue/actions/runs/52659767202/job/162964868501) passed the unsupported-error filter. The expanded publication case also passed on APFS and Linux. Keep physical removable media, network storage and ReFS unqualified.

## Test installers after Phase 339

The [first build](https://github.com/kunstmusik/blue/actions/runs/52450563822) at `54c0b51e1` correctly rejected four JavaScript reference tools inside the desktop tree. Moving the harnesses to [reference tooling](../../../rust/parity/desktop-audit/) kept the dependency guard intact. At `c764e2990`, [test packaging](https://github.com/kunstmusik/blue/actions/runs/52452276127) produced four optimized downloads. All four were downloaded separately on macOS and checked against GitHub’s SHA-256 and byte length. Each had the expected commit suffix and file format signature. The full push workflow passed with the reference workspace skipped by branch policy. These are format checks, independent of platform signing.

| Target                                                                                        | Package checks                               | Optimized Cargo build |
| --------------------------------------------------------------------------------------------- | -------------------------------------------- | --------------------- |
| [Apple silicon](https://github.com/kunstmusik/blue/actions/runs/52452276127/job/162261040229) | Mounted DMG                                  | 11m 51s               |
| [Windows x64](https://github.com/kunstmusik/blue/actions/runs/52452276127/job/162261040097)   | Silent NSIS installation                     | 15m 34s               |
| [Linux x64](https://github.com/kunstmusik/blue/actions/runs/52452276127/job/162261039830)     | Extracted DEB, direct and extracted AppImage | 8m 25s                |

All passed launch, metadata, project round trip and rejection of an injected incompatible-engine report. The [package checks](../../../apps/blue/src/project/package_verification.rs) verify the selected Windows DLL path without loading that DLL or starting an installed engine. [Debian](https://github.com/kunstmusik/blue/actions/runs/52452276127/job/162266241925), [Fedora](https://github.com/kunstmusik/blue/actions/runs/52452276127/job/162266241832) and [Arch](https://github.com/kunstmusik/blue/actions/runs/52452276127/job/162266241850) repeated them on the uploaded AppImage and extracted launcher without FUSE. Each platform hit the installer vcpkg cache and missed then saved the Rust release dependency cache. This run does not establish reuse of that new key. These checks exclude interactive installation, physical devices, credentialed signing, notarization, later changes and tagged releases. macOS staging ad hoc signs the app and verifies the mounted bundle.

## Phase 336 Native audio verification

At `e9dc63e0e`, [desktop CI](https://github.com/kunstmusik/blue/actions/runs/52438028113) passed Linux and Windows headless workflows, portable parity and the three host MIDI jobs. The MIDI jobs deliberately open no hardware. All four optimized installers were listed for the same SHA and all three Linux compatibility jobs passed. The macOS desktop rerun passed after the first job was cancelled. The complete push workflow passed on attempt two. The reference workspace was skipped by branch policy. These results exclude subsequent local changes.

The separate [Windows audio job](https://github.com/kunstmusik/blue/actions/runs/52440585136/job/162222378572) stopped before loopback or Electron ownership tests. MSVC C3493 rejected a captureless lambda's local sample rate in `checkColdScoreGainMode`. The test now gives the constant static storage. The release test rebuilt on Apple silicon and passed `BLUE_RUNTIME_SCORE_TEST_PROFILE=1 test_live_mixer_audio --cold` with Csound 7.1. The later run below covers the Windows build and both clients.

Ubuntu x86-64 at the pushed revision passed both `blue-host --test loopback_tcp` cases with the host's existing engine, including Clips forced teardown. The strengthened Rust test passed on Apple silicon together with the Clips case. Two distinct engine launches, explicit Stops, meters and 48 kHz stereo captures now check a −6 to −12 dB Master change. After 12,000 frames of settling, each lane's next 12,000 frames must match the expected RMS ratio within 1%. The retired file stayed byte-identical. Eight local host MIDI tests passed, with two opt-in entries skipped.

The [stock Csound run](https://github.com/kunstmusik/blue/actions/runs/52450569530) passed at `54c0b51e1` on all three systems. Each passed the 25 native Project Audio cases and four reference ownership tests. These are separate from the later packaging revision.

- [Windows x64](https://github.com/kunstmusik/blue/actions/runs/52450569530/job/162255400786) built and ran the native Mixer and Clips fixtures. The reference client tested collision recovery, refusal of unrelated clients on control and events, and detached ownership. The Rust host used an explicit CURVE-capable libzmq 4.3.5 DLL and Csound 7.0.0. Both named cases passed with no skips. They exercised scheduled playback, meters, stereo level changes, explicit Stop and a fresh replay, plus Clips revision and forced teardown. The process check found no surviving engine at the tested executable path.
- [Linux x64](https://github.com/kunstmusik/blue/actions/runs/52450569530/job/162255400394) passed the selected legacy negotiation and ordinary Score fallback case using private short Unix socket paths. The result reported one pass with the other 66 cases filtered out. This exception is confined to the old sidecar fixture.
- [Apple silicon](https://github.com/kunstmusik/blue/actions/runs/52450569530/job/162255400763) passed native Clips and Mixer audio, shared playback and routing. In that Phase 336 run the Rust real-engine TCP step ran on Windows only. The [later audio matrix](evidence.md#rust-audio-in-branch-ci) runs it on all three systems.

Keep native Windows release qualification open. Repeat the [installed engine checks](#installed-windows-loopback) on the final candidate and verify the Rust client’s independent negative cases. Exercise physical output, device loss, held-note release and driver teardown separately. Silent CI cannot qualify these.

The [Linux acoustic job](https://github.com/kunstmusik/blue/actions/runs/52440585136/job/162222379037) passed current native Clips, Mixer, shared Project Audio and routing checks. Its final legacy test forced authenticated TCP on `2e83c3115`, which exited with code 64 before negotiation. The [workflow](../../../.github/workflows/audio-clip-correctness.yml) now uses short private Unix sockets for that single Linux test. Current engine ownership and Windows tests retain authenticated TCP. The macOS acoustic job was cancelled before execution.

With the published app at `e9dc63e0e` and a separate release build of that exact legacy engine on Ubuntu x86-64, the filtered case passed twice using null audio. Both lifetimes declined unsupported shared playback and started ordinary Score through the same bridge. The second run confirmed one named pass and 66 filtered tests in the JSON report. All 21 workflow tests and 112 release checks passed locally, including guards for the Linux runner and missing, skipped, failed or duplicate results. The later integrated run at `54c0b51e1` passed. Repeat on the final candidate.

## Installed Windows loopback

After the [installer workflow](../../../.github/workflows/desktop-packages.yml) verifies the fresh NSIS installation and uploads its EXE, the [shared action](../../../.github/actions/verify-rust-loopback/action.yml) takes the versioned installation’s blue-engine.exe and libzmq.dll. Stock Csound comes from the existing setup action. The [Rust tests](../../../rust/crates/blue-host/tests/loopback_tcp.rs) exercise sequential playback and replay, an abruptly dropped Clips session and [simultaneous owners](#phase-419-concurrent-engine-owners). The checkout supplies the test executable. This is independent of the installed application's own path resolution check.

The [Windows package job](https://github.com/kunstmusik/blue/actions/runs/52503808033/job/162432158090) at `303c03b04` passed after a fresh NSIS installation. The log identified both files under `Programs/Blue Test/0.1.0-303c03b0491f` with a separate stock Csound DLL. Both exact Rust cases passed and the final process scan reported no surviving engine at that path. Keep hardware, GUI device handling and negative cases in the [Windows tasks](../../changes/add-windows-engine-transport/tasks.md) open. Changing the package workflow also changes the keys for the dependency caches.

The shared command passed both named cases on Apple silicon with Csound 7.1 and libzmq 4.3.5. Independent review found that the workflow validator accepted a redirect to either build copy. The corrected checks reject both substitutions, verify the installed path joins and output assignments, and check Cargo’s expanded arguments, missing paths and failed or incomplete results. The 25 workflow tests and 118 contract checks passed locally. This run used the macOS build products.

After the desktop moved to `apps/blue`, the [Windows package job](https://github.com/kunstmusik/blue/actions/runs/52554488872/job/162605191862) installed `069fa88c0` under `Programs/Blue Test/0.1.0-069fa88c0f86`. The Rust host used that installation’s `blue-engine.exe` and `libzmq.dll`. Both playback and Clips checks passed with zero skips. The final process check passed.

## Test installers after the desktop move

The [push at `069fa88c0`](https://github.com/kunstmusik/blue/actions/runs/52554488872) built optimized Blue binaries from `apps/blue`. Direct downloads matched GitHub’s commit, size and SHA-256 metadata and the expected file signatures for all four packages. In disposable profiles, each delivered application launched headlessly, verified metadata, saved and reopened a project, and rejected an injected incompatible engine report.

- [Apple silicon](https://github.com/kunstmusik/blue/actions/runs/52554488872/job/162605191663) mounted the DMG and checked the ad hoc signed bundle.
- [Windows x64](https://github.com/kunstmusik/blue/actions/runs/52554488872/job/162605191862) ran the NSIS installer silently and passed the [installed loopback checks](#installed-windows-loopback).
- [Linux x64](https://github.com/kunstmusik/blue/actions/runs/52554488872/job/162605191849) exercised the extracted DEB, direct AppImage and extracted launcher. [Debian](https://github.com/kunstmusik/blue/actions/runs/52554488872/job/162617204975), [Fedora](https://github.com/kunstmusik/blue/actions/runs/52554488872/job/162617204805) and [Arch](https://github.com/kunstmusik/blue/actions/runs/52554488872/job/162617204920) repeated checks on the uploaded image and extracted launcher without FUSE.

All three restored setup caches for vcpkg, pnpm and Maven. The packaging workflow path changes invalidated both the release dependency and installer vcpkg keys. Each platform saved both new caches. Reuse of those keys needs another build. These checks exclude physical devices, interactive installation, production signing, notarization and tagged releases.

### Phase 348 disposable Windows automation

On pushes to `codex/rust-gpui` or `develop` in the canonical repository, the [desktop job](../../../.github/workflows/desktop-checks.yml) runs [the storage check](../../../scripts/test-windows-exfat.ps1) after the frozen launcher. The PowerShell script takes no arguments. It requires a disposable GitHub-hosted Windows runner with existing administrative rights. DiskPart receives one create command for a new 128 MiB VHDX in a private runner directory. Verify the file, attached device, blank virtual disk and associated partition before use. Verify the filesystem and unique label, require the named WAV test, check an empty test directory, detach the image and verify cleanup. Missing privileges or uncertain identity fail the check. Leave uncertain resources to VM disposal. Never run the script against existing volumes.

The [workflow tests](../../../scripts/validate-release-workflows.test.mjs) check the job placement and guards. PRs, forks and self-hosted runners are excluded. Verify the develop push after integration. Keep an actual filesystem pass separate from those checks and from physical USB testing.

## Linux decision prompts and Output

[Phase 405](../desktop-workbench/evidence.md#phase-405-linux-decision-prompts-and-output) exercises in-window decisions and the X11 clipboard under Xvfb. Repeat on an unlocked Wayland desktop and with a physical keyboard. Include engine logs, Ctrl+C and selection with the pointer. Check active macOS sheets, Command+C and Windows native questions separately.

## Windows offline progress

The [Phase 417 reader](evidence.md#phase-417-windows-progress-and-linux-cancellation) changes only the Windows offline stdout wait. The [Windows repeat](evidence.md#phase-417-hosted-windows-results) verified shutdown with a writer left open. All measured misses occurred during simulated dispatch. Keep installed keyboard and pointer timing separate. Linux and macOS keep their interruptible stream.

## Phase 419 Concurrent engine owners

The shared action requires all three named cases, including the new concurrent playback check. Two independent launches use the same project, pass and control IDs. Their gains start at −9 and −21 dB. A subsequent −15 dB write to the first must leave the second at −21 dB. After the first stops, the survivor returns to −9 dB and the first capture must remain byte-identical. Both channels must match the expected ratios within 1% in the PCM and advancing Master meter readings. A second write while both run prevents a later initialization from masking a change to the wrong owner.

All three passed on Apple silicon with Csound 7.1, libzmq and paced null output. Focused Clippy, 39 workflow tests and 102 contract checks passed.

The [Windows installer job](https://github.com/kunstmusik/blue/actions/runs/53016171761/job/164157797663) confirmed all three cases in 4.28 seconds with zero ignored. Both the engine and DLL came from the installed `Blue Test/3.0.0-beta.8-f0a48a4cfe59` directory. The final process check and the separate installed DLL credential and launch rotation test passed. Physical drivers, device loss, desktop interaction and unrelated-client checks remain separate.
