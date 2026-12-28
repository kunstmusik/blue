## Context

Electron checks ownership and the audible revision in `packages/blue-app/src/main/live-mixer-reconciliation.ts` around lines 743–860. Rust already qualifies a manual control on a single Master Post processor. Queued scoped writes are consumed one per block. The active revision's list of prepared values alone may no longer identify old writes after the next adoption.

## Goals and limits

Prove the host primitive, including a cancelled preview, in a controlled silent pass. Preserve the existing committed value, history and Master-last ordering. Real interface drags, multi-control processing and automation remain separate phases. No visible change.

## Decisions

Issue a handle for a confirmed owner only. Validate current identity, full binding and value range before dispatch. A new request uses the current base and a fresh request ID. Pending acknowledges enqueue only. Do not retry uncertain delivery. Reject stale handles without redirecting them. A cancellation writes the prior value to the still-current owner. Callers must restore before unrelated changes and handle unsuccessful delivery. A block test reproduced older previews overwriting a commit after a move. Use bounded port-local ordering and negotiate the additive `ordered-mixer-preview-v1` feature. On re-enable, stage the authored value even if a cancelled preview never reached its old incarnation. Older engines retain committed updates. Preserve rollback, retirement and reuse. Revert by disabling the host preview entry point if delivery cannot be qualified.

## Verification and risks

Prove the queued-write order over repeated adoptions using a controlled block test. Check stale handles, unrelated changes, bypass and retirement, and compare captured stereo against authored, previewed, restored and committed values. Keep simulated and observed output separate. No hardware claim.

## Constitution and license review

Original Rust and C++ under existing component licenses. No third-party source, dependencies, OS interfaces, permissions, notices, distribution, JavaScript runtime, Node responsibilities or wire format changes.

## UI scope

No visible change. Exercise the existing engine protocol directly with controlled host and native fixtures. Actual desktop interface gestures and visual verification follow separately.
