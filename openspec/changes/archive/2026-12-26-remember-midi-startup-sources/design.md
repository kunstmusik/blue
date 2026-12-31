## Context

At 105ffaa68 the GPUI MIDI panel owns a single physical connection. Program Settings remembers eligibility by CoreMIDI UniqueID. Electron's packages/blue-app/src/renderer/services/midi-input-service.ts reconciles enabled ports including newly discovered devices.

## Goals / Non-Goals

Offer one optional restoration per application launch. Never power audio, request OS permissions independently, open an input on a probe or silently retry. Keep MIDI mapping and project changes outside preferences.

## Decisions

- Store an optional startup flag alongside each enabled identity only after explicit selection from a fresh scan and successful Apply. Existing choices stay manual. Removing consent is possible offline. A changed selection takes effect at the next launch.
- Arm one application-wide attempt from validated settings at load. The first eligible active MIDI Input pane with a current editable document and a ready Project Audio lease consumes it before scanning. Manual discovery in Program Settings or MIDI Input consumes an armed attempt even if discovery fails. Other windows, reopen, focus changes, rescans and reconnect events cannot rearm it. This delay preserves the existing visible input and explicit audio boundaries.
- Revalidate the scan, preferences, visible host, document stamp and exact ready run before opening. Require a unique durable ID with unchanged name, never a name or ordinal match alone. Limit startup to eight workers, matching the existing CoreMIDI callback slot count. Qualified sources share panel lifecycle guards but keep separate workers, note queues and status. Report missing and rejected sources. A lost source drops its own held voices. Disconnect retires the group. Reconnect manually after loss.
- Keep the existing native adapters. Reuse CoreMIDI and the existing optional midir path on supported macOS. Reject duplicate preference keys during JSON decoding and reserve generic fallback labels for manual use. The direct adapter checks live ID uniqueness, endpoint and label immediately before and after opening. The optional adapter retains its native endpoint and topology guards and passes the expected UTF-8 label through the existing private datagram so the child checks the unique live port just before connecting. No device label appears on the command line. The direct adapter retires a lost input independently. The optional adapter invalidates all handles on a CoreMIDI topology change, which can retire other sources as well. Keep Linux and Windows unavailable until loss-aware inputs are qualified. Physical hardware and OS prompt behavior require separate verification.

## Risks / Trade-offs

A renamed source requires fresh consent. Identity relies on the OS supplying a stable ID and matching label. A replacement spoofing both cannot be distinguished. Retiring a stale scan discards its result. No profile or service migration is needed to disable startup.

## Electron UI reference

At 105ffaa68, packages/blue-app/src/renderer/components/settings/MidiSettings.tsx presents phase status, Rescan, saved and discovered rows with enablement, device labels, availability, colored connection badges and status glyphs. Use the recorded dark macOS Program Settings MIDI baseline at dd1944e88 (900×690 and 760×560, 2×, 100% and 120% zoom, no project required) in desktop-workbench evidence. Electron has no separate per-source startup consent. GPUI retains the current two-pane layout, wrapping status, explicit Rescan and Apply/Cancel. Add a second keyboard-focusable checkbox with a device-specific accessible name and 8 units between controls, Body 13/16 Regular and existing selection focus color. Disable opt-in for unavailable or disabled inputs. Use text status in the owning MIDI pane. Matched fresh captures remain a separate visual check.

## Constitution and license review

Rechecked Principles III–VI and the desktop design rules. Original GPL-3.0-or-later GPUI and blue-host implementation. No copied source, new assets, packages, services, native APIs, Node requirements, packaging or notice changes.
