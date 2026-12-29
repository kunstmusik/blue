## Scope and decisions

Use the Windows desktop job after its full suite. From apps/blue compile the launcher to rust/target so it resolves the repository relative to itself. Run its unit tests separately. Use the desktop pin and existing test graph to repeat the launch argument test. Require the exact successful test line and one pass. Cargo accepts filters that match zero cases.

Preserve Clippy, the matrix, linked build, named tests and installers. Guard the order and evidence in the workflow validator. An unexpected Cargo configuration or missing dependency should fail visibly. The portable host job provisions different features and cannot establish that the offline portable dependencies are present. Exercise both graphs on Linux. Keep hosted Windows evidence separate.

## UI scope

No visible change. This affects developer verification only.

## Constitution and license review

Original GPL-3.0-or-later verification uses the existing launcher and workflow validator. No new dependencies, Node requirements, services, assets, packaging inputs or licensing obligations. Preserve the separate targets, pins and lockfiles.
