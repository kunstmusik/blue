## Scope and ownership

The caller owns an unanswered request through local admission. Share it only when dispatching asynchronous work. Resolve it once, outside critical sections. Never use a poisoned payload as authority to commit, render, send or retry. It is safe to take an unanswered request solely to retire it with a terminal failure.

The launcher owns submission. Distinguish a positively unsent request from a possible submission. A caller must never assume failure proves the request did not run. Require matching run and request identity before consuming a refusal, replacing a pass or acknowledging fallback. On loss of authority, retire that request and preserve unrelated transport. Test worker faults directly, without hardware or third-party clients.

## UI scope

No visible change. Use the existing permission prompt and existing command failures. No new controls, channels, preferences or engine capabilities.

## Constitution and license review

Original code and tests under existing GPL-3.0-or-later coverage. No new dependency, asset, notice, runtime service, Node requirement, packaging change, host grant or helper responsibility. Existing project history, cancellation and permission boundaries remain in force.
