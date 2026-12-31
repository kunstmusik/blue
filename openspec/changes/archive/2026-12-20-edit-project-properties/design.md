## Context

Project Properties needs to expose the per-project settings that composers use in Electron independently of machine preferences and Score Object Properties.

## Goals / Non-Goals

Add a center Project Properties editor with Information, Realtime, Disk Render, Media and Clojure sections. Register Cmd/Ctrl+7, preserve legacy layout keys and leave F3 scoped to Score Object Properties. Keep Program Settings and new host consumers as separate work.

## Electron UI reference

Match packages/blue-app/src/renderer/components/workbench/panels/ProjectPropertiesPanel.tsx and project-properties at b71d9974a. Compare dark screenshots on macOS at 1200×768 and 100%, 900×650 and 120%, 2× backing. Check responsive navigation, field order, controls and scroll access.

## Decisions

Publish typed partial edits with explicit preflight and compact inverses. Validate changed numeric fields while retaining unchanged legacy values. Preserve canonical project timing and channel propagation, XML presence, history and draft recovery. A dependency edit cannot install packages, run scripts or change authorization.

## Risks / Trade-offs

Avoid exposing settings as functional host controls when the host does not consume them. Keep the existing title owner, prevent competing edits and preserve saved layout identities across upgrades. Verify new projects and reopening older files, duplicate field edits, stale callbacks and independent project windows.

## Constitution and license review

Use original implementations within the existing Rust and GPUI license scopes. Use Electron as the behavior and visual reference. No copied third-party assets, dependency, notices or distribution changes. Keep canonical XML, typed document history and independent portable and desktop builds.
