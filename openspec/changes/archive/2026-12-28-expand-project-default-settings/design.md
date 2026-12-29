## Context

Electron's `packages/blue-app/src/shared/program-settings.ts`, `packages/blue-app/src/main/program-settings-application.ts`, and `packages/blue-app/src/renderer/components/settings/ProjectDefaultsSettings.tsx` define eleven Project Defaults fields. GPUI's `apps/blue-gpui/src/settings/` currently provides only `Default Author` and `Mixer Enabled`.

## Decisions

### Fields, domains, and defaults

Add all remaining nine fields matching Electron:

- `layer_group`: `TRACK` (`Track Layer`, default) | `SOUND_OBJECT` (`SoundObject Layer`)
- `layer_height_default`: `0..=8` (default `0`, shown as `1..=9`)
- `udo_style`: `CLASSIC` | `MODERN` (default)
- `primary_time_base`: `BEATS` (default) | `BBT` | `BBST` | `BBF` | `TIME` | `SECONDS` | `SMPTE` | `FRAME`
- `secondary_ruler_enabled`: `bool` (default `false`)
- `secondary_time_base`: same 8 time bases (default `TIME`; disabled in UI when Secondary Ruler Enabled is off)
- `snap_enabled`: `bool` (default `false`)
- `snap_value`: all 17 `SNAP_VALUES` (`BAR`, `HALF`, `BEAT` [default], `EIGHTH`, `SIXTEENTH`, `THIRTY_SECOND`, `SIXTY_FOURTH`, `QUARTER_TRIPLET`, `EIGHTH_TRIPLET`, `SIXTEENTH_TRIPLET`, `ONE_SECOND`, `HUNDRED_MS`, `TEN_MS`, `ONE_MS`, `FRAME`, `SAMPLE`, `AUTO`; disabled in UI when Snap Enabled is off)
- `smpte_format`: closed enum of the 10 valid `(frame_rate, drop_frame)` pairs (`23.976 fps`, `24 fps` [default], `25 fps`, `29.97 fps (NDF)`, `29.97 fps (DF)`, `30 fps`, `50 fps`, `59.94 fps (NDF)`, `59.94 fps (DF)`, `60 fps`), preventing invalid combinations.

### Persistence and validation

Persist the new fields as a nested `#[serde(default, skip_serializing_if = "is_default_project")] pub project: ProjectDefaults` struct on `Defaults` in `program-settings.json` (`version: 1`). Existing settings files load with Electron defaults, and resetting Project Defaults omits the `project` object on save. Out-of-range `layer_height_default` values are rejected cleanly by validation before saving.

### New-project initialization

Add `ProjectDocument::apply_new_project_defaults(&mut self, defaults: &NewProjectDefaults) -> Result<(), EditError>` in `blue-data`. All fields are validated before mutating the project (atomic failure):

- `Track`: keeps root `trackLayerGroup` and sets `defaultHeightIndex` and initial track `heightIndex` to `layer_height_default`.
- `SoundObject`: replaces root group 0 with an authored `PolyObject` (`SoundObject Layer Group`) with `default_height_index` and initial layer `height_index` set to `layer_height_default`, removes the unused track channel list group from `mixer` so no dangling track association remains, and re-indexes identities cleanly.
- Updates `TimeState` (`time_display`, `secondary_enabled`, `secondary_display`, `snap_enabled`, `snap_value`, `frame_rate`, `drop_frame`) so `save_xml()` keeps `timeContext/smpteFrameRate` consistent.

### Default UDO style

Pass `crate::settings::default_udo_style(cx)` into `OpcodeCommand::Add` so new Project, Instrument, and Effect UDOs start in the configured `CLASSIC` or `MODERN` style.

## Electron UI reference

- Source: `packages/blue-app/src/renderer/components/settings/ProjectDefaultsSettings.tsx`
- Revision: `fff17d9bf`
- Capture baseline: Settings → Project Defaults panel showing all eleven controls (including indented Secondary Ruler and Snap Value selects), in the dark theme at 100% zoom.

## Testing

- `blue-data`: `Track` and `SoundObject` new-project initialization round-trips through `save_xml()` and `load_xml()` with zero diagnostics and no orphaned mixer channel list groups; invalid height/time-base/snap/SMPTE combinations fail atomically.
- `apps/blue-gpui`: persistence round-trip, backward compatibility without `project`, Reset/Cancel, disabled states for Secondary Ruler and Snap Value selects, new-project generation through `Defaults::project_xml`, out-of-range `layer_height_default` validation, and `Default UDO Style` applied on UDO creation.

## Constitution and license review

- Principle IV: pure settings and model initialization; no scripts or audio run.
- Principle VI: original Rust code within existing GPL/MIT repository scopes; no new dependencies, assets, or C++ sources.
