## Context

Authors need persistent defaults independent of project content, and a way to identify the app and open its manual.

## Goals / Non-Goals

Open a single Settings window with Cmd/Ctrl+Comma, section navigation, Reset Panel, Cancel and Apply. Persist validated new-project author, mixer, realtime and disk audio defaults and playback follow outside project files. Preserve existing sessions and the Electron profile. Show About Blue with runtime and licensing details and provide Blue Manual with an explicit missing-manual diagnostic. Exercise invalid input, cancel, reset, restart, subsequent new projects and menu routing. Preserve unrelated workflows and execution boundaries.

## Electron UI reference

Compared `packages/blue-app/src/main/application-menu.ts`, `packages/blue-app/src/renderer/components/settings/SettingsApp.tsx` and `packages/blue-app/src/main/about-window.ts`. The Settings child places a black left navigation rail next to the form and a persistent Reset Panel, Cancel and Apply footer. About has a Blue heading, build, licenses, runtime and Close. Child windows retain their own size in both parent configurations. Compared captures of the dark macOS renderer at 2× using advanced.blue with two adjacent phrases at 1200 × 768 (100%) and 900 × 650 (120%). The Electron reference is the maintained source at 1f4bd3d7a.

## Decisions

Use native GPUI auxiliary windows and atomic app-specific preferences. Apply publication follows validation and successful persistence. Initialize clean new projects from typed validated values only. Keep existing playback and device configuration where a setting has no working consumer. Use local staged Blue documentation with its own license and report missing files. No external requests or automatic script execution.

Keep the program profile separate from Electron. Only startup and explicit Apply access its bounded 64 KiB file synchronously. Stage and sync before checking the previous bytes and replacing. Publish in memory only after successful persistence, so immediate New Project and Apply on close see one result. A slow profile folder can delay startup or Apply. Reset Panel stages only the current section. Follow initializes future timelines.

## Risks / Trade-offs

Guard commands by document and frame. Check dismissal, stale selections and saved state when changing layouts.

## Constitution and license review

Blue-owned GPL-3.0-or-later artwork copied verbatim from `packages/blue-app/assets/blueIcon.png` at `ddae24e43ac9837b89b7556858d2fc8b3c8d362e` into `apps/blue-gpui/src/about/blue.png`. SHA-256 `790695ec8a0f5016cb42677d63785dbf3888a77b7ebfbf84e7ed6f58ce1436a8`. Keep the separate Blue manual attribution from `docs/manual/README.md` and GFDL 1.3 text with the optional prebuilt book in Resources/manual. Its upstream is [blue-manual](https://github.com/kunstmusik/blue-manual/tree/7a92066a2aa8f0370026ba9527c158643c2935a1). No new application dependencies or Node services.
