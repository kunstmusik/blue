## Context

Electron packages/blue-app/src/main/live-mixer-reconciliation.test.ts exercises binding recovery. Name and position are insufficient to identify an effect. Rust already has stable document entry keys and run-local processor tokens.

## Goals and limits

Extend ordinary eligible Score playback with a gain-only Master Post chain. Each installed gain has one manual scalar. Keep startup writers separate and preserve Master-last processing. Defer multiple controls on one effect and movement across Sends.

## Decisions

Project the full ordered set of installed owners. Match each preview to the exact current binding and run. A stale revision, revoked handle or unsupported layout cannot authorize a write. Keep a disabled owner independent of its enabled siblings. Reconcile a sibling edit and obsolete previews at one boundary. Publish confirmed state only on success, preserving the preceding graph on a clean refusal and stopping on uncertainty. Retain hardware-independent controls and the existing rack and compiler budgets. Roll back to the singleton admission rule if the native protocol cannot keep copies independent.

## Verification and risks

Compare independent ownership and rekeying in the model, staged writes and refusal in scripted tests, and the product of distinguishable gain values in real silent stereo playback. An unchanged product alone cannot distinguish swapped controls. Exercise one owner at a time, bypass and history. Cover stale handles, host replies and guarded desktop gestures separately.

## UI scope

No visible change. Reuse existing Mixer and effect interface actions and compare their scope with Electron. Distinguish typed setup, simulated gestures and real engine results.

## Constitution and license review

Original Rust in existing GPL-3.0-or-later components. No imported code, dependencies, notice changes, packaging, Node, platform interface or new execution authority.
