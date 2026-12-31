## Release sequence

- [x] 1.1 Integrate #825, verify develop, retire transitional rules and preserve trusted push checks.
- [x] 1.2 Version and stage distinct native beta installs, review bundled materials and test identities.
- [x] 1.3 Switch tagged beta delivery to Cargo and support a read-only rehearsal.
- [x] 1.4 Exercise disposable migration and rollback, recording limits of installed testing.
- [x] 1.5 Automate candidate package verification and integrate the acceptance checks.
- [x] 1.5a Verify the hosted candidate, audio and desktop results, separating physical checks.
- [x] 1.6 Supply beta notes, installation, known limits, backup and rollback guidance.
- [x] 1.7 Rehearse on develop, tag the approved revision, verify publication and public downloads.

## Delivery

- [x] 2.1 Checks — Run `pnpm verify:release-workflows`, `pnpm spec:check`, CI and package verification.
- [x] 2.2 Licensing — Review final notices, sources and distribution.
- [x] 2.3 Review — Resolve independent review findings and rerun affected checks.
- [x] 2.4 Evidence — Record results and remaining limits in `openspec/specs/rust-development/evidence.md`.
