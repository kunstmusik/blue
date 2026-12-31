## Context

Electron checks individual parameter identities in packages/blue-app/src/main/live-mixer-reconciliation.ts. The native engine already prepares multiple numeric ports and requires a decimal suffix after each opcode prefix. The Rust host can stage a batch but so far initializes one scalar per installed gain.

## Goals and limits

Qualify one manual knob per channel in an ordinary Score pass starting with an empty rack. Keep the existing scalar spelling on port zero, shared Master-last order and a single rack position per effect. Defer automated controls, arbitrary code and other sites.

## Decisions

Use the authored left and right formulas to determine binding order. Reject aliased or missing knobs, invalid domains, automation, noncanonical code and ownership changes. Resolve each handle from the confirmed entry, lane binding and pass. Stage initial values before construction and subsequent changed or restored ports under one fence. Re-arm both on re-enable. Ignore superseded results, retain the old graph after confirmed refusal and retire on uncertainty. If necessary, restrict qualification to the existing single scalar shape again.

## Verification and risks

Use asymmetric values and source signals, swapped parameter order, disabled and stale targets, project Undo, independent preview and cancellation. Check both captured channels with a real silent engine. Keep mock receipts distinct from audible output.

## UI scope

No visible change. Reuse the existing effect interface and validate desktop dispatch separately from host audio.

## Constitution and license review

Original Rust and generated Csound in the existing component scopes. No external incorporation, dependency, notice, platform API, Node requirement or distribution change.
