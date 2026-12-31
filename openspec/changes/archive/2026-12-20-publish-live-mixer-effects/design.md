## Context

The ordinary Player stops on structural mixer edits. Follow `packages/blue-app/src/main/live-mixer-reconciliation.ts`, specification 130 and `native/blue-engine/README.md`. The reference baseline is `2719d54d9`.

## Goals / Non-Goals

Reserve the initially empty Master post-effect site for a qualified stereo mix. Insert a compatible gain effect, bypass or remove it, and hear the committed chain without a restart. Arbitrary effect code, moving between processing sites, private instruments and automated effects remain separate work.

## UI scope

No visible change. Existing editors, history commands and playback controls own the interaction. This change concerns audio delivery and diagnostics through the existing Output panel.

## Decisions

The native qualified-start guard previously rejected every live mixer. Extend that guard only for a fresh compiled mixer and advertise `qualified-live-mixer-start-v1` separately. The ordinary START path cannot preserve the existing pass, initial controls and meter contract. A peer without the new capability must fall back before playback begins.

Use a bounded qualification step on the playback worker. Keep the ordinary startup for unsupported projects and engines. Negotiate `live-mixer-v2` and verify the instance before accepting edits. ProjectHistory owns the desired revision. The native session owns confirmed sound. An acknowledgement of preparation is insufficient to advance sound. Fence requests by document and performance, reconcile from the last confirmed base and stop on uncertain delivery. Stop, close and replacement retire work with the existing Player. Never restart an already audible performance automatically.

## Risks / Trade-offs

Restrict live coverage to a demonstrable profile. Use the same sustained test tone to measure dry, attenuated and restored output. Exercise a rejected insert and subsequent recovery. Use a private null output and captured PCM. No physical device claim. Preserve the normal playback, editing and serialization tests.

## Constitution and license review

Original Rust within existing GPL-3.0-or-later components and a native extension in the existing MIT engine. Use the existing engine and Electron as behavioral references. Keep native calls outside the data and WASM layers. No new dependencies, distribution assets or notices.
