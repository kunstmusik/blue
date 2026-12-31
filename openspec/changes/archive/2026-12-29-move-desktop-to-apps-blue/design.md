## Context

At `303c03b04` the independent desktop contains 838 tracked files. The repository and CI use both literal paths and escaped workflow patterns. The similarly named Cargo package, cache exclusions and legacy user profiles are separate identifiers.

## Decisions

Move the directory in place only after evaluating the branch CI baseline. Change the ignore rule with the move, check that the target remains ignored and compare tracked file modes and hashes. Keep the existing `blue-gpui` package and lockfile and the `Blue` binary. Do not change the desktop's settings, example migration or zoom lookup paths.

The build tooling owner updates executable path references, script fixtures and checks, packaging and workflow paths including cache inputs. The documentation owner updates current guidance and active links, preserving dated records of prior runs. The integration owner moves the tree, verifies all affected references and keeps the Cargo package key in the notice inventory. One writer owns each output directory. Revert the source and tooling changes together if needed.

## Standalone build prerequisite

Before changing paths, restore the isolated source check in a separate commit. Keep strict build directory exclusions with one exact exception for the tracked BlueX7 test module. Supply the existing MIT engine performance fixture alongside the shared wire fixture and license. Exercise the consolidated Cargo test target when withholding the sine fixture. Verify the same failure diagnostics after the move.

## Risks and verification

A stale path can exclude the app from a scan, point CI at another manifest, omit files from an export or change which notices ship. Exercise the guards against a fixture, run the installed toolchain through the repository launcher, build from an isolated export and stage a macOS payload. Preserve all installer jobs and check the workflow contracts. Track hosted runs by SHA and distinguish earlier results from post-move verification.

## UI scope

No visible change. File location changes do not change the user interface, audio processing or app identity.

## Constitution and license review

Original path and tooling edits keep the desktop in the existing GPL-3.0-or-later scope. Retain all component notices, dependency pins and asset licenses. Only the manifest path in the license inventory changes. No new dependencies, Node helpers, OS services, runtime grants or release authority.
