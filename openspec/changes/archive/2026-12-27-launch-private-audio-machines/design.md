## Context

At d7d3d693a, Electron `packages/blue-data/src/clips/clip-playback.ts` binds a private occurrence to the cell, separately from its Track target. `packages/blue-data/src/sound-objects/machine.ts` emits one finite note for Audio, ignoring the inactive score source. Rust's Score renderer already models this occurrence. Its Clips path admits only literal Score Machines. Follow the active check-clips-playback and refresh-clips-on-repeat changes for selection and last-good behavior.

## Decisions

Qualify only direct Audio Machines in script-free synth graphs with the mixer disabled. Require an enabled nonempty instrument without global sections, embedded UDOs, always-on helpers, parameter or string channels, or note processors along its path. Refuse Both, nested Machines, script dependencies and media combinations before launching a host. Audio denotes synthesized output here. No recording access is involved.

On the same constant-tempo snapshot, reserve numbers in occupied cell order above every authored and Track assignment, including disabled Orchestra numbers. The launcher reuses Score generation and checks the single private note against its own number and finite clip bounds. Append the BSB as a render-only private assignment during Clips startup. Keep generated numbers out of the normal Score and bin target sets, MIDI bindings and public live replacement identities. Omit them entirely from saved documents. Reserve even disabled and otherwise ineligible numeric assignments. Reject a private claim above the engine’s signed 32-bit target limit, including when an authored number exceeds the Rust assignment parser’s range. Check Playback evaluates allocation lazily for private selections and reports each failed claim against its bin. Mixer eligibility is local to the private bin during checks and refresh. A complete launch must qualify all bins.

The managed input queue checks the entire batch against the run’s installed public Orchestra and Track bindings before assigning an owner. The native scheduler needs private numbers in its startup target list, but Blue Live and keyboard input may never claim them, even through fractional p1 or numeric text. Existing moved-target, revision and lease checks still apply.

Compare the concrete note fields against the live TypeScript generator using its arrangement-aware CompileData. Separately exercise Electron’s prepareClipPlayback with privateMachines and liveOrchestra enabled. Its temporary p1 is a placeholder until the self occurrence binds. Compare that occurrence’s Track, span, timing, loop and remaining fields independently. This comparison does not exercise Electron’s dynamic voice installation.

Keep one immutable body per private bin for the current Player run. Existing revision, refresh and cancellation guards still own publication. Only a matching original fingerprint and installed targets can mark that private bin unchanged. A changed or new private Machine is refused during refresh with a restart notice. Healthy loops and sibling updates can continue. Stop and retirement release these voices with the existing managed process. Replay compiles current bodies. No new transport, history operation, persistent key, permission, or worker is introduced.

## UI scope

No visible change. Existing Clips Check Playback, launch, Stop, refresh notices and Output present qualification and retirement results without any new control, gesture, layout or type role.

## Constitution and license review

Original GPL-3.0-or-later changes in the existing Rust and test scope under LICENSING.md. The existing MIT TypeScript model is a behavioral reference and test input. No incorporated third-party material, dependency, helper, new Node requirement, native service, asset or notice change. Keep the portable and desktop builds separate. Confirm native, Node WASM and Chromium generation and record platform-specific paced-null results separately from audible and hardware checks.
