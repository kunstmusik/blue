## Context

Python and Clojure account for 41 first diagnostics. Later blockers are unknown.

## Goals / Non-Goals

Require named, digest-pinned cases and explicit Java authorization before producing Java observations. Use the existing Java adapter on controlled fixtures and specifically reviewed examples. Record generation failures independently.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

The owner authorized Java generation only on individually reviewed, digest-pinned, side-effect-free examples. Never enable arbitrary external commands. Stage exact bytes, preserve originals and check first diagnostics.

## Risks / Trade-offs

Unapproved input — When a case is unknown or its bytes changed, the host is not run for that case.

Scope — When an approved case is generated, results stay separate from the portable baseline, project playback and audio grants.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
