## 1. Host loopback TCP and Windows transport

- [x] 1.1 Add `EngineTransport`, Windows `LoadLibraryExW` `libzmq 4.3.5` loading (with verbatim-prefix and `/` → `\` normalization), loopback TCP port-pair allocation, probing and launch-name matching, Windows `OwnedChild` (`CREATE_NO_WINDOW`, `PeekNamedPipe` readers with bounded post-stop drain, immediate `kill()`/`wait()` after `Stop`/`Destroy`), and Windows-safe `track_media` staging in `blue-host`.

## 2. Desktop Windows discovery

- [x] 2.1 Enable Windows managed transport discovery and `libzmq` DLL search in `apps/blue/src/engine/server.rs`, update `UnsupportedPlatform` wording, and add unit tests.

## Authenticated TCP

- [x] 2.2 Enable native CURVE with a per-launch allowlist on control and events. Reject plaintext and malformed bootstraps.
- [x] 2.3 Wire the Rust and Electron clients, including replacement requests, subscribers, startup failure and cleanup.
- [x] 2.4 Exercise authenticated ownership, rejection and frame limits on a macOS loopback host. Preserve native Windows qualification below.

## Delivery

- [x] 3.1 Checks — Authentication passed workspace tests and lint, Rust verification, desktop verification (1,795 passed, 110 ignored), release engine verification, seven focused native checks, five Rust loopback unit cases, two Rust real-engine cases and four Electron ownership cases on macOS. Initial transport passed `portable fmt`, `gpui fmt`, `gpui clippy` (`default` + `zoom-probe`), `gpui build --locked`, `node scripts/rust-licenses.mjs` (portable 148, gpui 904), `pnpm test:governance` (26/26), `pnpm rust:verify`, `pnpm rust:ui:verify` (1,742 passed, 0 failed, 110 ignored), `blue-host --lib engine::` (66 passed, 0 failed, 29 ignored), peer-rejection tests `loopback_tcp_` (2/2), and live real-engine `blue-host --test loopback_tcp -- --ignored --test-threads=1` (2/2 in 1.27 s on `blue-engine` + `libzmq.5.dylib` + Csound 7).
- [x] 3.2 Licensing — Authentication adds static libsodium with the ISC notice in both distributions. The initial transport confirmed no new dependency, `Cargo.toml`/`Cargo.lock` change, asset, or C++ source change (`rust-licenses.mjs`: portable 148, gpui 904 match).
- [x] 3.3 Review — Authentication review covered both sockets, bounded bootstrap, wire frame limits, transport lifecycle and failure reporting. Initial transport completed 3-round independent adversarial review (`Gemini Neon (High)`, `c29ec3b7-92e3-4963-a8c3-28b515e20cb3`): resolved 5 Round 1 findings (1 Blocker, 4 Majors) and 3 Round 2 findings (2 Majors, 1 Minor doc sync); Round 3 returned `NO ACTIONABLE FINDINGS`.
- [x] 3.4 Evidence — Updated `openspec/specs/host-execution/evidence.md`, `openspec/specs/desktop-workbench/evidence.md`, and the `Windows transport` row in `openspec/electron-parity.md`.
- [x] 3.5a Execute [native Windows CI](../../specs/rust-development/platforms.md#phase-336-native-audio-verification) with the MSVC correction. Both Rust engine tests passed, covering scheduling, meters, controls, Stop, replay and forced teardown. All four Electron ownership cases passed.
- [x] 3.5b Add repeatable Windows packaging checks for the installed DLL and engine with the Rust host after the NSIS smoke test and upload. Verify command selection, exact case counts and failure handling locally.
- [x] 3.5c Confirm a [hosted Windows run with the installed DLL and engine](../../specs/rust-development/platforms.md#installed-windows-loopback). Both Rust host cases and the final process scan passed at `303c03b04`.
- [ ] 3.5d Qualify desktop playback, device loss, held-note release and driver teardown on hardware. Package checks already verify DLL path selection.
- [x] 3.5e Verify the [candidate installer, host, launcher, DLL and virtual storage results](../../specs/rust-development/evidence.md#phase-394-candidate-platform-and-runner-checks). Require the desktop endpoint checks and opt-in Rust library credential test explicitly in Windows CI.
- [x] 3.5f Confirm the expanded named checks and the credential test with the installed Windows DLL on a [hosted run](../../specs/rust-development/evidence.md#hosted-verification-of-794ec0057).
- [x] 3.5g Add and locally verify the [simultaneous owner case](../../specs/rust-development/platforms.md#phase-419-concurrent-engine-owners). Require all three named results in the shared installed and acoustic checks.
- [x] 3.5h Verify all three cases and process cleanup with the installed Windows engine and DLL on a [hosted run](../../specs/rust-development/platforms.md#phase-419-concurrent-engine-owners).
- [ ] 3.6 Keep Windows release blocked until native Windows tests verify authenticated commands and protected events for both clients, including rejection of unrelated clients, launch isolation and stop/replay with a real engine. The common engine rejection test ran through Electron. Retain separate Rust client rejection checks and repeat on the candidate.
