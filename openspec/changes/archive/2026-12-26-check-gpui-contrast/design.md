## Context

The desktop color policy in docs/color-accessibility.md governs normal text at 4.5 and essential non-text at 3. The CSS audit cannot observe a Kit theme override.

## Goals / Non-Goals

Guard representative desktop combinations, including actual hover, active, selected and focus styles. The test covers color contrast. Keyboard traversal, indicator geometry, clipping, physical displays and screen reader behavior need separate verification.

## Decisions

Read the applied Kit theme and the named colors consumed by custom views. Composite translucent layers in display order over an opaque base before linearizing sRGB channels. Compare unrounded WCAG ratios, and report the failed role. Use the same control edge for Kit, Project Properties and Settings fields. Leave quiet structural separators alone. The resting default button edge rises from 1.14 to 4.72. The design's strong edge would lower the pressed outline label to 3.21 because Kit uses the edge at 70% opacity for selected and pressed button fills. Use a more muted edge, a white label and a darker solid press color to keep the pressed outline label at 4.79 on the panel and the solid button edge above 3 across states.

Kit 1.0 derives its dark field background from that same edge at 30% opacity. The former muted label would then measure only 4.03 on a panel field. Use a separate Kit muted foreground for 5.23 on that field. This also brightens Kit captions on Welcome and the transport. Preserve the custom palette muted role. Kit 1.0 draws a three-pixel outer keyboard band at half opacity in gpui-component/src/styled.rs. Give this theme role a lighter blue so the composited band against the panel rises from 2.61 to 3.59. Preserve the opaque custom focus color. Preserve the Piano Roll label hue and raise the degree label opacity from 45% to 55% because the former measures 3.66 on the pitch header. Add inset two-unit outlines to the Settings keyboard focus and highlighted Piano Roll menu command. Keep pressed layer toggles legible with a light overlay on the active gate and dark fill under the inactive label. No change to layout, typography, event handling, persistence or publication.

## Risks / Trade-offs

The explicit set requires review when Kit or view bindings change. Disabled menu commands do not offer an action. Decorative separators do not identify controls. Neither is evidence for enabled text or essential edges. Canonical Score and BSB colors vary by project and must remain untouched. App-owned labels still require contrast. No new literal exceptions. The checks sample controls and do not certify every screen. They cover the Kit outer focus band on dark surfaces and the inner focus edge on dark controls. Individually styled controls, the inner edge against bright primary fills and control-specific clipping still need interaction review.

## Electron UI reference

At 0dcdb20ad, packages/blue-app/src/renderer/styles/index.css defines the strong control edge and packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/pianoroll/PitchHeader.tsx renders degree labels at 45% opacity. Preserve the vertical pitch order, Subheadline labels, selection stripe and existing controls. Phase 183 captured Project Properties in the dark sine project on macOS at 2×, 1200 × 768 and 100% zoom and 900 × 650 and 120%. The inset field and light active tab edge are separate from panel dividers. The small sine capture at blue-refresh178.GlMiG3Vk/small-offline-hxXG97/ProjectPropertiesTopComponent.png shows the Playhead and Selection cards above the transport, selected Follow and Project Properties, then Project Information and a dark Title field. Current matched captures are pending.

## Constitution and license review

Rechecked Principles I–VI. Original GPL-3.0-or-later desktop work using the existing policy and mathematical rules. No new runtime, build or packaging dependencies, Node services, assets, notice changes or native integrations.
