## Context

Principle IV previously prohibited desktop JavaScript. The owner authorized a narrow opt-in for trusted projects to enable authored music and interactive evaluation.

## Goals / Non-Goals

Require a separate explicit JavaScript grant for a trusted project and isolate the native VM from host services. Bound heap, stack, input, output and time, support cancellation and retire old sessions on project replacement. Amend Principle IV and synchronize the desktop grant, packaging and development documentation.

## Electron UI reference

At f5795cf55 compare packages/blue-app/src/main/application-menu.ts and the macOS 2× console and script-editor captures at 1200×768 and 900×650 with 100/120% zoom. Electron lacks the GPUI startup grant policy. Retain the existing read-only message layout and report the enabled services explicitly. The existing read-only status lists only the granted services. Verify all grant combinations by text and compare the companion script editor and console captures.

## Decisions

Use QuickJS-NG through the existing native host in an isolated VM on a worker. Expose no files, native services, module loader or Node. This is an in-process runtime for trusted inputs. External commands remain unavailable.

## Risks / Trade-offs

No implicit authorization — When a project is opened normally or only Java or local audio was granted, no JavaScript runs.

Exhaustion — When a script exceeds a limit or the request is cancelled, the operation fails without publishing a partial program and the next fresh session works.

## Constitution and license review

Original GPL-3.0-or-later host and desktop changes. Enable the native host’s existing pinned rquickjs 0.15.0 feature, including QuickJS-NG, in the desktop build. Ship both MIT notices from rust/licenses and verify the resolved dependency inventory. No Node dependency, helper operation or new service. Principle IV changes with explicit project-owner approval.
