## Context

An intentional editor command needs a session-specific receipt so the application can distinguish a decline from uncertain delivery.

## Goals / Non-Goals

Send a bounded orchestra or score evaluation only over an installed capable Project Audio connection. Check language, identity, protocol limits, response disposition, refusal, cancellation and recovery using the existing native engine.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Reuse the native project-evaluate-v1 command, session request sequence and serialized worker. No changes to native Csound privileges. Keep ordinary realtime commands separate.

## Risks / Trade-offs

Current generation — When an explicit evaluation is accepted by the installed owner, a matching receipt identifies whether the code was evaluated or submitted.

Unknown outcome — When a submitted request loses its acknowledgement, the caller sees an uncertain result and no automatic retry occurs.

Unsupported engine — When the active connection lacks the required capability, the operation fails without switching runtimes.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
