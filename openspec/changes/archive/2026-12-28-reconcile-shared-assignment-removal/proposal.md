## Why

A composer changing an assignment’s enabled state or removing it can currently leave future Clip attacks on the old owner.

## What Changes

Use the existing typed project operations and the shared owner protocol to retire and restore one eligible assignment. Retain release voices and separate any pending body from activation.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Reconcile shared assignment removal and restoration.

## Impact

Desktop Clip performance and history reconciliation with no new user controls. Unsupported edits retain their Next Play behavior.
