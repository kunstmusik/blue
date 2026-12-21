## Context

A fallback font reservation can move centered text away from its painted position. A child measurement error also affects every ancestor group.

## Goals / Non-Goals

Compare rendered and configured bounds for nested groups including padding, title, controls, banks, zoom and hit testing. Measure styled text runs with the resolved face. Keep any fallback reservation separate from the ink advance.

## Electron UI reference

Compare packages/blue-app/src/renderer/components/workbench/panels/orchestra/bsb/BSBInterfaceCanvas.tsx, BSBInterfaceEditor.tsx and widgets/BSBGroupWidget.tsx at 25c15b2c6. The nested Oscillator control study has a small configured group around a knob, slider, label and checkbox. Compare macOS dark screenshots at 1200×768 at 100% zoom and 900×650 at 120% zoom on a 2× display. Capture any differences in text, overflow, hit boundaries and selection.

## Decisions

Share layout between designer and performance controls. Record the platforms with measured text independently from hosts using fallback metrics.

## Risks / Trade-offs

Nested groups — When a control exceeds its configured group, all ancestors reserve the child extent with padding and preserve the control hit boundary.

Mixed caption — When a native or missing family occurs beside another styled run, the next run starts at the previous run's actual advance.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
