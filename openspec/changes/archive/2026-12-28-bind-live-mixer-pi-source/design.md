## Context

Electron packages/blue-app/src/main/live-mixer-macros.integration.test.ts distinguishes a source override, an option and the stock value. Blue Engine captures the options it actually received and uses startup source definitions first. A Rust document cannot set arbitrary engine options.

## Decisions

Use a separate ordinary ordered Score admission case only for one standalone numeric M_PI definition in Global Orchestra. Authenticate the source at startup and compare it with the document on each projection. Require otherwise independent sources, an empty initial rack and the original stereo clock. Allow the empty rack or the isolated Master Pre stock gain. Preserve authority for closing a gate without using an unconfirmed processor for an opening. Do not reuse this exception for shared playback, arbitrary inserts, dynamic code evaluation, automation or global expressions. Keep a fixed generated token and let the native resolver choose the numeric value.

The numeric source constrains processor definitions. An otherwise qualified manual Send can still change destination, and a Subchannel can still be added. The Master gain processes the resulting sum last. All existing route and ownership checks apply.

A committed insert ahead of a Global Orchestra edit owns its ordered snapshot until acknowledged or refused. The edit does not rewrite the earlier processor, the running orchestra or the captured constant. The changed definition stays pending for the next Play. New proposals cannot use the mismatch to publish or reopen a gate. Undo restoring the exact text can reconcile the current rack without another audible change. A stale pass cannot grant a receipt to another session.

## Risks and verification

Test valid integer and decimal sources, conflicting names, repeated or removed definitions, injected text, unrelated code, startup versus current sources and Undo. Compare both stereo channels at actual adoption. Distinguish native option verification from supported project options. Roll back just the exception for that one definition.

## UI scope

No visible change. Exercise the existing Mixer and project code APIs and desktop reconciliation.

## Constitution and license review

Original Rust and existing native dependencies only. No new external source, platform service, runtime helper, permission, packaging or Node requirement.
