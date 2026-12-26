## Context

Phase 194. Without a visible close action it is difficult to dismiss a panel. The owner prefers balanced tab padding with a close mark on rollover.

## Decisions

Use the existing pane close policy, including pending drafts and detached ownership. Reserve equal horizontal space. Preserve drag, label, existing tab menu and keyboard access. Keep non-closable tabs intact.

## Electron UI reference

At ecbd0b403 the Electron baseline used packages/blue-app/src/renderer/styles/index.css and a fresh dark capture of Welcome and the 26 panel routes on macOS at 1200 × 768 logical pixels (100%) and 900 × 650 (120%), Retina scale 2. The project was a disposable copy of rust/fixtures/sine.blue with muted audio. Compare matched GPUI offscreen views and distinguish platform rendering from geometry. Electron uses a visible close affordance. Use the owner’s Zed reference for balanced resting padding and a hover-only close icon.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions. Use Electron for visual comparison and keep authored content independent of application styles.
