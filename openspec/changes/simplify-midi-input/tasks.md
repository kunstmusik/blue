## 1. Native inputs

- [x] 1.1 Use midir on macOS, Windows and Linux and retire the alternate reader. Check packaging and native failure handling.

## 2. Application lifetime

- [x] 2.1 Keep inputs alive independently of panels, windows and audio. Test active project, routing, panic and stale events.

## 3. Device choices and mapping

- [x] 3.1 Migrate explicit choices and replace startup and manual connect controls with live status, Rescan and a shared mapping route.

## 4. Input feedback

- [x] 4.1 Keep status in Settings and routing in MIDI Mapping. Verify the transport has no MIDI button at any width.

## Delivery

- [x] 5.1 Checks — Run focused host and desktop tests, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 5.2 Licensing — Check `pnpm rust:licenses` and bundled physical MIDI notices.
- [x] 5.3 Review — Independently challenge integrated behavior per phase, fix findings and rerun affected checks.
- [x] 5.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and platform inventory, separating hardware, simulated and build evidence.
- [x] 5.5 Visual — Compare matched Electron and GPUI screenshots and record differences.
- [ ] 5.6 Hardware — Qualify installed controllers, held notes, removal and reconnect on macOS, Windows and Linux.
