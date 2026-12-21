## Context

The loopback listener initializes a 64 KiB stack array on each receive poll, even when idle. A poll can process up to eight datagrams.

## Goals / Non-Goals

Reuse one receive buffer per OSC listener and decode only bytes received. Compare short, maximum, malformed and successive packets across stop and restart.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Packet boundary — When a short datagram follows a longer one, only the new packet contributes to dispatch and malformed input is ignored.

Restart — When the listener stops and rebinds, no old packet reaches the replacement binding.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
