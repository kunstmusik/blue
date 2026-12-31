## Why

Program Settings → Project Defaults exposes only Default Author and Mixer Enabled. Electron also configures the default layer group type, default layer height, default UDO style, primary and secondary ruler time bases, snap state and value, and SMPTE format for new projects and newly created UDOs.

## What Changes

- Add the remaining nine Project Defaults controls to Settings → Project Defaults, matching Electron's domains, labels, order, and defaults.
- Persist them under `project` in `program-settings.json` (`version: 1`) with backward compatibility and omission when left at defaults.
- Apply score, layer group, layer height, ruler, snap, and SMPTE defaults to newly created projects via a typed `blue-data` helper.
- Apply Default UDO Style when adding a new Project, Instrument, or Effect UDO.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `desktop-workbench`: Project Defaults controls, persistence, Reset/Cancel behavior, new-project initialization, and default UDO style.

## Impact

- `rust/crates/blue-data/src/project/{timing.rs,score/,mixer.rs,mod.rs}`
- `apps/blue-gpui/src/settings/{project.rs,store.rs,view.rs,tests.rs}`, `apps/blue-gpui/src/settings.rs`
- `apps/blue-gpui/src/workbench/opcode_drafts.rs` and tests
- No new package, XML schema change, or C++ change.
