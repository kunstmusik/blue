## Context

SQLite revisions can repeat after a store reset. An asynchronous preview or copy must validate the async request owner independently of the store revision and clipboard reservation.

## Decisions

Rotate a private store identity on reset and check it before caching XML or publishing a copy. Search and selection stay in the same session. A later copy may replace a reserved clipboard after an interrupted transfer. Test queued success across retirement and reopening using synthetic worker data at a repeated revision.

The cross-app test uses live Electron TypeScript and an optional existing `blue-host` CLI. The CLI compiles the exact XML saved by TypeScript. Verify actual event times in each fixture and use contrasting presets after reload to check independent copies. The GPUI render uses its own fixed-pitch and stepped gain fixture.

## Constitution and license review

Original work under the existing desktop and test scopes. No new dependencies, assets, Node launches in production, or project XML contract changes.

## UI scope

No visible change. The library copy still uses the existing Libraries and Orchestra controls.
