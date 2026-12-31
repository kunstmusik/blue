# Design

## Context

At 69c440549, `packages/blue-app/src/main/missing-audio-assets.ts` checks local file URLs directly and tries project-relative names before the file itself and a separator-free fallback. `packages/blue-app/src/main/main.ts` uses project mediaFolder (default media) and SFDIR in differing contexts. Rust joins references only to the grant, including in prepared reader verification.

## Goals / Non-Goals

Unify discovery, Track observation, waveform reads, generated audio paths, playback preparation and relink rechecks. Do not grant access on open, rewrite existing references, search recursively, launch code, change engine ownership or change the independent Audio File Player.

## Decisions

Use one native resolver and snapshot search inputs. Try the project directory if authorized, then the existing grant-relative location in place of Electron's working directory. For bare filenames only, try the configured media folder or default media beneath the project, followed by an absolute SFDIR. This combines Electron's fallback contexts without allowing environment or XML to confer authority. Resolve absolute paths and decoded local file URIs directly. Reject nonlocal authorities, encoded separators, malformed escapes and incompatible drive forms. Keep native paths through file I/O.

Restrict candidates to the canonical grant before opening them and verify containment after canonicalization. Preserve cancellation, revocation, document/revision and prepared source checks. Discovery and projection reads stay on existing workers. Relink continues to use the typed history operation. Validate duplicate names, fallback eligibility, replacement, stale results, save/reload and undo using disposable files.

## Risks / Trade-offs

The grant remains path-based. File changes during lookup are possible. Recheck captured sources before playback. Competing copies follow deterministic precedence. Unsupported or inaccessible locations remain unresolved. Windows uses native drive paths, Linux and macOS use POSIX paths. Test synthetic URI forms locally and retain native Windows and Linux checks for CI.

## UI scope

No visible change. Existing prompts, missing file rows and waveform views consume the corrected results.

## Constitution and license review

Checked Principles IV–VI and the host path rules. Original Rust within existing GPL-3.0-or-later scopes. Electron is a behavioral reference only. Standard library path handling needs no new platform binding, Node service, runtime, build or packaging dependency, copied assets or notice changes. The portable model stays host-neutral. No new playback permissions.

## Verification notes

On macOS arm64 with the pinned portable Rust 1.91.0 toolchain, `cargo test --locked -p blue-host --lib --no-default-features -- media::` passed 28 tests and `cargo clippy --locked -p blue-host --no-default-features --lib --tests -- -D warnings` passed. The new cases under `rust/crates/blue-host/src/media/search/tests.rs` use a disposable copy of the scheduled Track fixture and a synthetic WAV. They compare canonical XML reload, metadata, waveform, playback CSD, disk CSD and prepared-source revalidation after a higher-priority recording appears. Synthetic Windows file URIs and injected SFDIR candidates run without changing the process environment.

The initial desktop integration run exposed a macOS alias mismatch in seven picker and relink tests. A path beginning with /var can represent the same folder as the canonical grant under /private/var. Accept that spelling and the equivalent /tmp alias for prefiltering only. The canonical containment check still applies. The desktop regression in `apps/blue-gpui/src/workbench/missing_audio/tests.rs` changes mediaFolder while keeping the authored reference, then checks waveform replacement, undo, redo and reopening.

Native Linux and Windows filesystem behavior remains for platform CI. No physical audio, external scripts or user files were used for the host checks. Existing path-based grants still cannot rule out a concurrent filesystem replacement between the final path check and open.

## Independent review follow-up

The first review identified five gaps. Reject canonical Unix paths with literal backslashes because Csound path conversion would change the target. Keep a picked file's absolute spelling if its relative name would be interpreted as a URI or drive prefix. Check that the root remains a directory and recheck cancellation and revocation between lookup and open, including quota fallback and prepared reader verification. Normalize project mediaFolder components lexically before grant filtering so an authorized sibling folder can be found without probing an unrelated project directory. Track grant identity in the AudioFile editor and discard prior results on Save As, including reauthorization of the same path.

The updated pinned host checks passed 32 media tests and Clippy on macOS. The new desktop test `audio_file_metadata_follows_grant_and_save_as_without_reselection` covers the grant lifecycle and old callback token.
