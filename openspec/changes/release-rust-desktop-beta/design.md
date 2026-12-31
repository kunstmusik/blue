## Context

The tested PR has the same tree as merge 6d34291a0. The tagged pipeline uses the Electron beta.7 package version. Current Rust installers include a commit suffix and use test identities.

## Goals / Non-Goals

Ship a recoverable Rust beta alongside earlier installs. Preserve ordinary CI artifacts, the npm channel, stored projects, and historical releases. Stable promotion and Electron archival require separate decisions.

## Decisions

Use the Cargo desktop version as the single source. Reuse native staging and installation probes with a separate beta track. Keep tag validation, packaging and rehearsal read-only. Only the release job may publish, after validating the exact target set, revision and hashes. A manual run on develop must stop before publication. Compare the draft with remote assets before exposing it.

## Risks / Trade-offs

An installed app can access a shared SQLite library. Test on copies in disposable profiles and document restoration, platform limits and the unsigned policy. Stop on meaningful data loss, unintended execution, unresolved distribution rights, unusable packages or unexplained material audio differences. Report uncovered hardware checks separately.

## UI scope

No visible change. Existing About reads Cargo metadata. This work targets distribution, installer identities and verification without changing desktop controls.

## Constitution and license review

Original GPL-3.0-or-later release tooling in the existing scope. Retain native staging, repository Node tooling and zero desktop Node dependencies. Review final shipped libraries, embedded assets, examples, Java, fonts and AppImage runtime against LICENSING.md and keep notices and source available. No project ownership, grant or serialization change.
