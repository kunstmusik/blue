# Design

## Context

The previous driver uses a private project, home, legacy folder, X server and session bus. It checks executable identity, recovery XML, media, SQLite integrity, WAL retention and zoom.

## Goals / Non-Goals

Qualify installed Linux binaries and a first library open followed by downgrade and re-upgrade. Leave native picker interaction, hardware, administrator installation and other platforms separate.

## Decisions

Use two distinct published packages with independently checked hashes. Verify replacement in one private dpkg root, then use side-by-side copies of the exact same bytes for reproducible application switching. Never change the host package database. The operator verifies trusted package provenance and absence of maintainer scripts before private installation.

Reuse the workload launcher resolver and per-process executable checks. Seed only the synthetic layout in a fresh profile. Supply one legacy instrument category with an unsupported item. On current, previous and current launches check one automatic batch, stable identities, exact unsupported payload, unchanged source, completed migration and integrity. An independent restored profile checks WAL and backups. Private supervisor cleanup covers failures.

## Risks / Trade-offs

The private database has no dependency records. Check host library resolution separately. A preserved unknown item tests lossless retention, without executing it. Original repository verification code and synthetic XML stay in scope under GPL-3.0-or-later. No new dependency or notice.

## UI scope

No visible change. Verification uses existing installed binaries and an isolated test profile.

## Constitution and license review

The Python driver extends the existing Linux verification boundary. No new Node requirement, helper process responsibility, dependency, copied implementation, shipped artifact or license change. The test uses synthetic unsupported XML in the same repository scope as the host migration test. SQLite remains the library owner and the driver reads the migrated database only after exit.
