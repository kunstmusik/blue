## Context

Electron's engine-bridge.ts handles automation separately from gain and switch ownership. Rust already acknowledges the curve and native pass separately from graph publication. An initial paste needs the original startup graph. Editing one existing writer does not require republishing that graph.

## Decisions

Keep initial publication strict. Use a separate qualified replacement for the exact admitted owner. Require the same document, clock, private binding, processing position, strip identities, routing and non-level controls. The comparison can exclude only independently controlled levels and switches. Check current switch ownership and reject changes to other dependencies. Neither a replacement nor its refusal can open a gate or publish a new topology. Preserve confirmed levels and current switches on success, including Solo-masked state. Keep a pending or rejected write out of manual control. Never silently write through an unconfirmed replacement.

## Risks and verification

Test mute, edit, reopen and Undo as well as a changed fader and a queued switch. Include wrong site, rejected updates and non-equivalent topology. Measure stereo output, silence and unchanged attenuation through the authorized null backend. Separate simulated and captured evidence. Defer competing structural gestures, shared clocks and manual release. Roll back by requiring the unchanged startup graph again for curve edits.

## UI scope

No visible change. Reuse the current automation editor and Mixer controls.

## Constitution and license review

Original Rust code in existing GPL scopes and existing test fixtures. No new assets, dependencies, Node service, packaging, platform interface or execution permission.
