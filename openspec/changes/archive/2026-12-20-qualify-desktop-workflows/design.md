## Context

A reproducible check should distinguish build and deterministic desktop coverage from physical and platform acceptance. Unsupported systems should explain the limitation before engine discovery.

## Goals / Non-Goals

Report unsupported managed playback platforms before engine or ZeroMQ discovery. Keep standalone CSD and offline render paths independent. Exercise locked GPUI builds and focused headless workflows on Linux and Windows CI in addition to the existing macOS suite. Run the cumulative authoring and null playback scenario against the local engine, verify the packaged notices and document the remaining physical and release checks. Preserve unrelated workflows and execution boundaries.

## UI scope

No visible change. This work tests desktop workflows and orders existing host diagnostics without adding UI or changing layout. Use the existing Electron parity inventory and cumulative scenario. Distinguish headless checks and null audio from signed release packaging, real devices and physical display checks.

## Decisions

Keep platform decisions in native hosts. Use the existing desktop test support and disposable projects. Preserve separate workspaces, production dependencies and all macOS checks. No package release or device access. Cross-platform workflow configuration is distinct from a run on that platform.

## Risks / Trade-offs

Guard commands by document and frame. Check dismissal, stale selections and saved state when changing layouts.

## Constitution and license review

Original code in existing license scopes. No new runtime, build or packaging dependencies, Node launches, helper services or assets. Existing notices apply.
