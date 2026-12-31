## Scope and ownership

Exercise apps/blue-gpui/src/engine/server.rs and workbench/libraries.rs with scoped test counters and controlled helpers.

Count starts, cancellations, completions and remaining owned handles by run and panel. Use barriers and explicit release instead of timing assertions. Preserve unconfirmed-write reconciliation and avoid any real publication. Separate simulated cancellation from child exit and reaping.

Treat the Libraries panel and the profile-wide Blue Share session as different owners. Count SQLite leases and network work. Verify close veto during a write, forced window loss, same-account recovery, cross-account isolation and eventual teardown of the shared native worker against a loopback origin only. Set BLUE_VERIFY_USER_DATA_PATH and BLUE_LIBRARY_LEGACY to separate fresh temporary directories. Use synthetic accounts and no production services.

The explicitly validated HTTP loopback test origin must bypass the environment proxy to keep simulated account requests local. The production HTTPS origin retains the existing proxy policy. Use a subprocess environment to test isolation without changing environment variables in concurrent tests.

## UI scope

No visible change. The loopback test route and verification probes have no desktop controls.

## Constitution and license review

Original GPL-3.0-or-later verification within Blue. Preserve fixture provenance and existing notices under LICENSING.md. No new runtime, build or packaging dependencies, native integration, Node requirement, bundled assets or helper operations. Preserve Principle IV. Hosts own grants and execution, GPUI Project Play uses a committed snapshot and its private qualified server. Keep standalone execution separate.
