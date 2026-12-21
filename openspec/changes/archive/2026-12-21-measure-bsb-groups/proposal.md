## Why

A fallback font reservation can move centered text away from its painted position. A child measurement error also affects every ancestor group.

## What Changes

- Compare rendered and configured bounds for nested groups including padding, title, controls, banks, zoom and hit testing.
- Measure styled text runs with the resolved face. Keep any fallback reservation separate from the ink advance.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — BSB group and text bounds.

## Impact

Share layout between designer and performance controls. Record the platforms with measured text independently from hosts using fallback metrics.
