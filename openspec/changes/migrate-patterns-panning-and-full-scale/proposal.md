## Why

The migration audit found missing beta Pattern Layers and Score panning, plus an unsafe transfer of commented orchestra settings.

## What Changes

Exercise historical and release boundaries for direct Pattern rows, both with and without an empty destination. Reject duplicate containers and conflicting sequences. Migrate Score panning and verify equivalent values, omissions, current precedence and invalid inputs. Check comments, extended strings, ambiguous assignments and active full-scale transfer with native and both WASM loaders.

## Capabilities

### Modified Capabilities

- `project-xml` — Historical Score containers and project settings.

## Impact

Phase 210c covers native and WASM XML loading. Preserve source files, host permissions and release defaults. No execution of project code.
