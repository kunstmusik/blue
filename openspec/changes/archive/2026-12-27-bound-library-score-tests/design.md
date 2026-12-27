## Context

In `apps/blue-gpui/src/workbench/library_item/score_test.rs`, editing retires the current ticket and its subscriptions. The detached generator may still be busy. Repeating Test after each edit currently starts as many generators as there are requests. The existing typed generator is synchronous and isolated.

## Goals / Non-Goals

Keep one generator per Library Item Editor and preserve the latest requested draft. Do not interrupt generation mid-call, serialize different projects, automate testing on edit or add a worker service.

## Decisions

The editor owns the running slot independently of the ticket that authorizes a result. A waiting request stays with that ticket and its input subscriptions. Both generation and publication use the requesting frame and snapshot. Re-enter the waiting request's frame independently because the old frame can have closed.

| State and event                                     | Action                                                                                                                                |
| --------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| Idle, valid Test                                    | Capture the detached input and launch generation.                                                                                     |
| Current ticket, duplicate start                     | Keep the current request. The Cancel button addresses its exact ticket.                                                               |
| Edit, cancel or clear                               | Drop ticket, subscriptions and any waiting snapshot. A running generation drains privately.                                           |
| Retiring generator, valid Test                      | Keep one cancellable request. Subsequent edits retire it like any other ticket.                                                       |
| Worker completes, even if its frame has disappeared | Release the running slot. Only a current result in the original context may display. Recheck any waiting request before launching it. |
| Invalid focus, prompt, root, draft or owner         | Discard obsolete work. A new explicit Test may retry. Dropping the editor releases waiting state and callbacks use weak ownership.    |

## Risks / Trade-offs

Catch unwinding only inside the pure generator. Await the GPUI task fallibly. A dropped worker or unwinding generator follows the same slot release and ticket checks as ordinary failures. Show a generic retry diagnostic only to the current request.

A slow earlier generation can delay the next Test. Keeping one queued snapshot avoids a lost retry or an unbounded backlog. Count actual launches in headless tests without adding timing thresholds.

## UI scope

No visible change. Existing Test, Cancel, focus handling and Generated Score presentation are unchanged. This change controls when background work starts.

## Constitution and license review

Original GPL-3.0-or-later Rust code within the existing GPUI scope. No new runtime, build or packaging dependencies, Node requirements, assets, native services or notices. Detached generation receives no project, execution grant, database or audio handle. No document mutation, migration or history change.
