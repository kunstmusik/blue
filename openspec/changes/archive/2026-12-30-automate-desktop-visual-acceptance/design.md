## Context

A matching layout test can miss a clipped paragraph or a different painted control. The two desktops need repeatable evidence for the same project state.

## UI scope

No visible change. Verification runs separately from ordinary product operation.

## Goals / Non-Goals

Compare GPUI offscreen captures and historical Electron renderer views from the same fixture. Use the existing audit drivers. Preserve native display and focus checks separately.

## Decisions

Render the shared Project Properties fixture in GPUI and the historical Electron renderer at 1200×900 and 690×780.

Check the manifests, dimensions and case coverage and exercise negative cases.

Inspect the paired report and record differences and capture limitations.

## Risks / Trade-offs

Keep untested combinations explicit. An isolated result does not establish native hardware or release acceptance.

## Constitution and license review

Reviewed Principles IV–VI before and after design. Original GPL-3.0-or-later work within the existing scope. No new runtime, build or packaging dependencies or new third-party material. Keep diagnostics opt-in and generated files outside source control.
