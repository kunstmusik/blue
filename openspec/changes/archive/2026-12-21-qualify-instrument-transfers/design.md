## Context

Individual instrument classes can lose private data across otherwise successful transfers.

## Goals / Non-Goals

Verify Generic, BlueSynthBuilder, BlueX7, Python and JavaScript instruments through their respective editing and resource transfer paths. Record class-specific limitations, embedded UDO and preset linkage, same-name collisions, rollback, generation boundaries and retained source.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Reuse existing native, WASM, desktop and controlled runtime cases. Preserve script content without expanding execution grants. Separate physical hardware and live replacement from editing evidence.

## Risks / Trade-offs

Independent paste — When a rich resource transfers to another owner, the source stays unchanged and copied identities and references remain valid.

Rejected transfer — When a destination constraint fails, the arrangement and prior history remain recoverable.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
