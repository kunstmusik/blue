## Context

Phase 234. Matching a translated engine sentence can hide a failed pass or misclassify an unrelated fault. Preference failures can leave users unaware that a change was temporary.

## Decisions

Add optional structured completion reason and count to the existing terminal error envelope. Carry them across the native engine, Rust host and GPUI consumer and test interoperability for peers without those fields. Preserve original human messages and earlier text fallback only where warranted. Retain exact run and replacement attribution and distinguish inconsistent counts. Keep current lock, staging, merge, coalescing and shutdown rules for preferences. Add bounded feedback on write failures that can be retried. No authored text, secrets, user path or unbounded raw error in persistent diagnostics.

## Electron UI reference

Compare the closest matched desktop captures in openspec/changes/exercise-competing-save-recovery/design.md from 4d01b6841 and packages/blue-app/src/main/main.ts. Dark macOS, 2×, 1200×768 100% and 900×650 120%, sine.blue. The transport is above Global Score, and a save may present a native dialog. Keep the platform warning style, title, OS icon and default acknowledgement. No new custom controls or styles.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions. Use Electron for visual comparison and keep authored content independent of application styles.
