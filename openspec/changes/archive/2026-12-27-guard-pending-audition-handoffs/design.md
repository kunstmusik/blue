## UI scope

No visible change. Playback admission uses existing busy and Blue Live notice surfaces without changing their layout, controls, focus, or styling. A trigger attempted during a handoff reports that Project Audio must return first.

## Reference and decision

At `82b88939f`, `packages/blue-app/src/main/shared-audition.ts` settles pending transitions and validates current ownership before staging an audition. Electron also retains input and rechecks cancellation and session identity in `packages/blue-app/src/main/blue-live-trigger-controller.ts`. GPUI retains its existing refusal and retry interaction instead of queueing another playback intent. The desktop worker already checks held voices and queued notes before releasing a session. Neither that check nor a parked observation covers work still owned by the UI.

## Ownership and cancellation

- Blue Live owns the outstanding trigger and repeat preparations. Workbench checks wanted jobs, including waiting jobs and excluding cancelled or superseded ones, alongside active Repeat. Check on initial admission and again after an asynchronous confirmation.
- Player owns the launcher's outstanding transport request. A parked state cannot authorize a yield while a Score or Scene launch awaits a receipt. A rejected launch may return to idle. Keep the worker's run and held-input checks as the final authority for a separate render.
- While a separate handoff is reserved, Blue Live refuses preparation before submitting worker work. Check Repeat before testing port readiness so loss of the port during handoff cannot change a saved preference. If the worker refuses to release input, fresh triggers can use the same lease. Never replay blocked triggers. Preserve existing replacement of an active shared audition and the distinction between a saved Repeat preference and an armed repeat.
- Workbench Stop checks the separate handoff before treating parked transport as idle. Retire that player because the worker may already have released its session. A late approval cannot restore or start sound. Without a reservation, keep idle input powered. Shared auditions already use a transport request and deferred Park while starting, followed by StopAudition when active.
- Clear only the temporary wait notice when the handoff ends. A refusal can leave the lease unchanged, so notify the view for the notice transition itself.

## Constitution and license review

Original GPL-3.0-or-later changes within the existing GPUI scope. No new runtime, build, packaging or Node dependencies, helper responsibilities, native services, assets or notices. The existing private engine and script grants remain unchanged. Transient admission has no document, XML or history mutation. The shared code path applies to macOS, Linux and Windows. Simulated receipts verify ordering only, independently of physical playback.
