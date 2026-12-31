## Context

Electron at d88265794 tracks touched owners and pending successors in `packages/blue-app/src/main/live-mixer-reconciliation.ts` around lines 450–499. The Rust document currently stamps individual Send closures but a general Mixer change classification loses placement intent. A later qualified chain could include an unrelated refused edit.

## Decisions

The document retains a typed description of one successful explicit gesture and its preceding publication token. Each published revision clears that description. Replays and folded multi-edit publications cannot manufacture a new one. The token is independent of the revisitable history state. A replay or revision fold always gets a fresh token, even if it returns to an identical state and revision. The engine plan records its exact starting publication outside serialization. No-op or rejected commands leave the existing revision unchanged.

A caller owns a short-lived proof starting from its previous publication token and revision. Require a single pasted effect, a cross-strip effect move immediately before that key, a nonempty contiguous group of effects immediately before the mover and explicit removal of the first key. Check document, revision and history lineage at each step. Keep no history log. Reject missing, stale, ambiguous and intervening steps. This intentionally covers a narrower sequence than Electron's general delayed gestures.

Keep at most one detached move image. Use the normal validated Mixer removal on a clone without publishing a revision or allocating replacement identities. Give it independent history identity and reject edits, replay, revision folding and default application. A successful replacement load starts a separate document and new authority. Only the final removal releases this view. Abandon the proof by dropping it. The Score caller must independently qualify both images, verify local exclusion of the first paste, check confirmed owners, cancellation and available revision authority, and prevent retries of a refused action. This proof alone authorizes no publication.

## UI scope

No visible change. This change provides a model query and leaves running playback and editing controls untouched.

## Constitution and license review

Original GPL-3.0-or-later Rust in the existing portable model. Electron is a behavioral reference. No new runtime, build, packaging, Node, helper, asset, notice, inventory or platform service dependency. No host calls, new script permissions or engine protocol changes. Keep project edits, canonical XML and opaque linear history under the existing owners.
