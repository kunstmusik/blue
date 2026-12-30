## Context

Startup reads bounded files before the first workbench. The profile is validated only when its panes exist. The existing save reporter uses a prompt for write failures and cannot report restore fallback without blocking commands.

## Electron UI reference

At `9e26a0e7e`, `packages/blue-app/src/renderer/stores/workbench-store.ts` logs failed panel and popout restores and returns to defaults or docked panels. Electron has no equivalent notice to capture. Use the desktop warning notification with Body 13/16, a standard warning icon and dismissal control. Preserve focus. Fresh screenshots and platform notification checks remain unverified.

## Goals / Non-Goals

Explain fallback, identify affected settings and tell the user how to resume persistence. Keep valid sibling entries, missing files, display clamping and successful migrations quiet. Preserve existing project, write-error and quit behavior.

## Decisions

Track each rejected file in its storage owner. Retain session snapshots and revision checks while suppressing automatic disk publication until Window → Reset Windows. Only the current panel profile and shared window layout are reset. Defer reports until a workbench owns its root and consume each warning once. Report recovered floating panels together per workbench, only when tabs actually need to return. Stale replies cannot report through a replacement root. Never display file content, absolute paths or raw errors.

## Risks / Trade-offs

While protected, changes to an affected layout last only for this session. Reset deliberately replaces that layout. The shared window notice waits until a workbench opens because that is where Reset Windows is available.

## Constitution and license review

Original GPL-3.0-or-later desktop work within the current scope. No new runtime, build or packaging dependencies, Node helpers, platform services or third-party material. Storage keeps its bounded readers, writer ownership and shutdown drains.
