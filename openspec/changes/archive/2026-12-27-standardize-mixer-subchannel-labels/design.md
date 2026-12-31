## Context

The Mixer model and authored names agree across Java, Electron and Rust. A Subchannel is a general routing destination. A Send is one possible input.

## Decisions

Change stock text and normalize known desktop errors at presentation. Do not search and replace arbitrary messages or names. Preserve literal wire fields, public error contracts, authored text and historical code references.

## Electron UI reference

Electron packages/blue-app/src/renderer/components/workbench/panels/MixerPanel.tsx and packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx at 3c44ab978 use Add Subchannel but Remove SubChannel. Match the former on both actions by request. The macOS 2× dark Send study screenshot baseline at 1200 × 768 at 100% and 900 × 650 at 120% shows strip headers above the insert and level controls, then Master and its scale. Keep the toolbar order, dark theme, existing icons, Body 13/16 menu labels, focus and disabled styles. Recheck against matched captures. Accessible names follow visible text. The capitalization change is intentional. No authored control or font changes.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.
