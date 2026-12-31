# Blue Release Guide

## Release Channels

The [tagged desktop workflow](../.github/workflows/release.yml) publishes Rust desktop betas starting with Blue 3.0.0-beta.8. Version authority is [apps/blue/Cargo.toml](../apps/blue/Cargo.toml). See [installer identities](../apps/blue/packaging/README.md) and [installation and rollback](beta-installation.md). Keep the Electron package version at its own historical release. The workflow accepts only matching `v3.0.0-beta.N` tags with an Apple beta build number of 1–255. Stable releases, other series and the [npm and skill release](npm-release-guide.md) are separate.

[Develop](../.github/workflows/develop.yml) and [PR](../.github/workflows/pr.yml) still run desktop checks, commit-specific tester packages and silent native audio checks on develop and main. An artifact can survive a later failure. Check all jobs on the same revision. Only the tagged release publisher has permission to create releases.

## Signing Policy

macOS uses an ad hoc signature without notarization. Windows and Linux packages are unsigned. No signing secrets are required. The `release` environment scopes the final publisher. Keep test and rehearsal runs read-only.

## Tagged Release Procedure

1. Update the Cargo version, lockfile, reviewed inventory, installation guide and [dated changelog](changelog.md). Keep the package identities for previous releases intact. Run `pnpm rust:licenses`, check [distribution materials](../LICENSING.md#rust-dependency-and-bundle-review), and verify all platforms against the [qualification record](../openspec/specs/rust-development/platforms.md).
2. Run `pnpm verify:release-workflows`, `node --test scripts/desktop-release.test.mjs scripts/validate-release-workflows.test.mjs scripts/verify-desktop-beta.test.mjs`, `bash apps/blue/packaging/test-identities.sh`, `pnpm test`, `pnpm lint` and `pnpm spec:check`. Exercise `node scripts/performance/beta-rollback.mjs` with the beta.7 source revision available. Keep rollback, hardware and installed results separate.
3. Push the reviewed candidate to develop. Confirm all checks and four tester packages. Run `gh workflow run release.yml --ref develop`. Confirm the rehearsal has the same source SHA. It must build all four beta packages, verify the installed payloads, Windows engine and Linux compatibility, and skip publication. Download and unpack the release-candidate artifact into an empty folder. Run `node scripts/verify-desktop-beta.mjs local DIRECTORY FULL_COMMIT_SHA`. Inspect installer identities and test on disposable profiles.
4. With explicit publication approval, fetch tags, check that the tag and release are unused and create an annotated tag on the exact rehearsed commit. For example, `git tag -a v3.0.0-beta.8 FULL_COMMIT_SHA -m "Blue 3.0.0-beta.8"`. Push just that tag with `git push origin refs/tags/v3.0.0-beta.8`. A push triggers publication. Never force or reuse a tag.
5. Check the tagged build independently. It builds from the same commit, verifies the full package set and creates a draft. The publisher checks the annotated tag, draft and every remote size and digest before making the prerelease public. Download the six public files into a fresh folder and run `node scripts/verify-desktop-beta.mjs public DIRECTORY FULL_COMMIT_SHA`. Compare the tag, release, checksums and installation links. A rebuilt package may have a new digest.
6. [Register the desktop edition](site/README.md#add-a-desktop-edition) with its exact SHA after publication. Verify the deployed installation page. Keep earlier editions and the separate npm release intact.

## Local Prerequisites

The following commands cover historical Electron maintenance through beta.7. Use the [native packaging guide](../apps/blue/packaging/README.md) for current builds.

Install the following before any local package build:

- A Node.js version supported by the [workspace toolchain](../README.md#prerequisites)
  and the pnpm version pinned in the root `package.json` `packageManager` field.
- Java 17+ and Maven 3+ for the independent helper. Run `mvn -f packages/blue-java/pom.xml clean verify` to build and verify `packages/blue-java/target/distribution`. Electron package commands run `pnpm --filter @blue/app java:stage` before preflight. For a manual `verify:package-inputs` run, stage the same distribution first.
- Quarto to render the bundled user manual.
- The platform tools required by `electron-builder` for the current host operating system.
- For playback testing, a Java runtime and Csound 7. Blue Engine is built from this checkout and bundled.
- CMake 3.21+ and a supported C/C++ toolchain. The native build bootstraps its
  pinned vcpkg checkout automatically unless `VCPKG_ROOT` selects an existing
  bootstrapped checkout.

Use a clean checkout and the lockfile. The install supplies the project-local
Vite+ CLI used by the build, test, and lint scripts.

```bash
pnpm install --frozen-lockfile
pnpm build
pnpm test
pnpm lint
```

For an interactive comparison run `pnpm --filter @blue/app dev` after the build.
Use the following commands to check the unpacked Electron application.

```bash
pnpm --filter @blue/app rebuild:native
pnpm --filter @blue/app package:dir
pnpm --filter @blue/app verify:packaged-app
```

Every `package:*` script is the authoritative packaging boundary. It stages the selected Blue Engine, generates `release-metadata.json`, verifies the complete package inputs, and only then invokes `electron-builder`. Do not place a standalone input check before the package command: the generated metadata it validates does not exist yet in a clean checkout.

The distribution jobs install the pinned stock Csound 7 runtime and plugin SDK before building the workspace. App staging probes the copied executable and requires the Csound voice host, shared playback and live mixer capabilities. To run the same check locally, build the engine with the stock plugin SDK, set `LIBCSOUND_PATH` to the stock library and run `pnpm --filter @blue/app engine:stage`. Csound remains a separate runtime installation.

For focused input diagnostics after the build prerequisites are present, generate metadata before running the root verifier:

```bash
pnpm --filter @blue/app release:metadata
pnpm verify:package-inputs
```

Local Electron packaging defaults to the `development` channel. Historical tagged Electron jobs derived `BLUE_RELEASE_CHANNEL` from the version. A hyphenated version uses `prerelease`, and a plain `X.Y.Z` version uses `stable`. Rust test installers use their Cargo version and commit ID independently. The generated, ignored `packages/blue-app/release-metadata.json` records the application version, build time, full source revision, channel, release version, name, and notes. `electron-builder` embeds it in the ASAR for the About Blue window.

`verify:package-inputs` runs from the repository root and validates that metadata, including its version, timestamp, full revision, required release fields, and expected channel. It also checks that the Java helper JAR, Python library, built Electron entries (including shared runtime modules), externalized workspace packages, pinned Electron version, ZeroMQ native binary, Vite externals contract, and exactly one revision/protocol/target/hash-matched Blue Engine are present before packaging. Every `package:*` script invokes it automatically after generating metadata.

`rebuild:native` rebuilds the native `zeromq` addon against the installed Electron runtime. Run it after a fresh `pnpm install` if you change Node or Electron versions.

`package:dir` builds an unsigned unpacked application into `packages/blue-app/release/`. `package:current` and the release-target scripts `package:macos-arm64`, `package:windows-x64`, and `package:linux-x64` produce the installer formats declared in `packages/blue-app/electron-builder.yml`. `package:macos-x64` remains available for local developer experiments but is not part of the hosted build or published release matrix. The builder configuration disables macOS signing identity auto-discovery so local macOS packages stay unsigned.

`verify:packaged-app` launches the installed application in four deterministic verification modes. `BLUE_VERIFY_MODE=packaged-metadata` proves that the embedded About Blue metadata matches the packaged application version and requested release channel. `BLUE_VERIFY_MODE=packaged-resources` proves that the bundled Java helper at `resources/assets/java`, bundled Blue Engine at `resources/assets/engine`, externalized workspace modules, `zeromq`, and Electron-pinned `node:sqlite` runtime resolve. It also runs the engine's side-effect-free probe against an intentionally missing Csound path and requires a structured recoverable result. `BLUE_VERIFY_MODE=packaged-project` loads `fixtures/smoke-test.blue` through the normal main-process project path and proves that it became the current project. Finally, `BLUE_VERIFY_MODE=packaged-engine-mismatch` proves that an incompatible engine is rejected before playback while the project remains open. Any failure exits non-zero. All modes use an isolated temporary user-data directory; none starts audio or touches the maintainer's normal Blue profile.

### Diagnosing missing prerequisites

| Symptom                                                                                                     | Likely cause                                                                                                        | Corrective action                                                                                                                                          |
| ----------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `verify:package-inputs` reports `JAVA_STAGE_MISMATCH`                                                       | The staged Java helper is missing or differs from the Maven distribution                                            | Run `mvn -f packages/blue-java/pom.xml clean verify` and `pnpm --filter @blue/app java:stage` before retrying.                                             |
| `verify:package-inputs` reports `[FAIL] Externalized workspace package @blue/data` or `@blue/engine-client` | Workspace packages have not been built                                                                              | `pnpm --filter @blue/data build` and `pnpm --filter @blue/engine-client build` if present, then re-run.                                                    |
| `verify:package-inputs` reports a missing Electron main, preload, renderer, or shared runtime output        | `packages/blue-app` build has not completed                                                                         | `pnpm --filter @blue/app build`, then re-run.                                                                                                              |
| `verify:package-inputs` reports an Electron pin mismatch                                                    | The app manifest and the [package-input verifier](../scripts/verify-package-inputs.mjs) disagree on the runtime pin | Align the manifest, verifier, installed Electron, and native addon rebuild before packaging.                                                               |
| `verify:package-inputs` reports `[FAIL] Native ZeroMQ .node binary`                                         | `zeromq` has not been rebuilt for Electron                                                                          | `pnpm --filter @blue/app rebuild:native`, then re-run.                                                                                                     |
| `verify:packaged-app` reports `[FAIL] Java helper JAR not found` from inside the packaged app               | electron-builder did not copy `dist/java/*` to installed `resources/assets/java`                                    | Inspect the unpacked application's `Resources/assets/java` directory; rebuild after checking `packages/blue-app/dist/java` against the Maven distribution. |
| The packaged application launches but an engine operation reports Csound unavailable                        | Csound 7 is not installed or cannot be loaded                                                                       | Install Csound 7, then use Realtime Render settings to retry the compatibility probe. Blue Engine itself is bundled and must not be installed separately.  |
| A local package unexpectedly attempts signing                                                               | The unsigned builder configuration was changed or signing variables were exported in the shell                      | Restore `mac.identity: null` in `packages/blue-app/electron-builder.yml` and clear signing variables for the unsigned default path.                        |

## Publication credentials

Use the job-scoped GitHub token for releases. Never add user tokens to repository files or package jobs. The public download verifier reads public metadata without authentication.

## GitHub Configuration

Create a GitHub Environment named `release` before enabling tagged publication. For the current unsigned workflow it does not need Apple or Azure signing values. It scopes the final publisher job, permits tag-only deployment policy, and provides the future home for release-only signing configuration.

At beta.8 publication the environment had no deployment branch or tag restriction. The workflow enforced the tag checks. For an additional GitHub restriction, configure **Repository Settings → Environments → release** as follows.

1. Leave **Required reviewers** empty while Blue is a one-person project. Requiring another reviewer would make releases impossible, and self-approval would add ceremony without independent review.
2. Under **Deployment branches and tags**, select **Selected branches and tags**, add a **Tag** rule for `v*.*.*`, and do not add a branch rule. This admits both `vX.Y.Z` and hyphenated prerelease tags such as `v3.0.0-beta.1`.
3. Do not add current signing secrets. Scope any future signing values to the protected release Environment.

The environment can narrow deployment to tags. The workflow independently restricts publication to new annotated Rust beta tags that match Cargo. Only the publisher receives write access, after the three platforms, AppImage compatibility and asset verification succeed. Its draft must match all six expected files before publication as a prerelease.

GitHub Actions supplies the job token. Keep credentials out of application builds and fork validation.

The PR and develop workflows must not reference the `release` Environment. Pull requests from forks and Dependabot must remain able to run secret-free validation.

## Develop Actions Artifact Procedure

1. Choose a run for the intended commit on `develop` or `main`.
   Check the desktop verification and installer jobs separately.
2. Follow the [Rust test installer instructions](../apps/blue/packaging/README.md)
   for the matching platform. The filenames include the desktop crate version
   and abbreviated revision. PR builds also include the PR number.
3. Check the packaged probes, resources and notices. Record interactive
   testing and physical audio results separately. The Electron smoke commands
   above apply only to a separate Electron build.

Test installers expire after 14 days. Every tagged release builds fresh packages.

## Blue 3.0.0 desktop acceptance

Review [installed recovery](../scripts/performance/README-installed-profile-rollback.md) and [candidate evidence](../openspec/specs/rust-development/migration-readiness.md). Stop for data loss, failed recovery, unintended execution, unresolved distribution issues or significant unexplained audio differences. Identify untested hardware in the notes.

## Failure Recovery

| Failure                                                   | Required Action                                                                                                            |
| --------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| Build, test, package, resource smoke, or checksum failure | Do not publish. Fix the defect and run validation again.                                                                   |
| Incomplete artifact set                                   | Leave the draft unpublished or remove an empty draft. Never publish a partial tagged release.                              |
| Future signing credential or signature failure            | Keep the current unsigned path separate; fix the signed-release configuration in a dedicated future signed-release branch. |
| Defect in an already published release                    | Withdraw or mark the release as affected, document the issue, and publish a newer version. Never replace assets.           |

## Security Rules

- Never commit certificates, passwords, Apple credentials, Azure credentials, `.env` files, or release tokens.
- Never use secrets as command-line arguments. Use environment variables or the release environment only.
- Never expose future production signing credentials to a pull request, a develop build, a fork, Dependabot, or a renderer process.
- Never overwrite a published release tag or replace an existing release artifact.
- Treat package checksums, source revision, release notes, and, when future signing is enabled, signature/notarization results as required release evidence.

## Intentional Scope Boundaries

This release system does not add automatic in-app updates, bundle Csound,
bundle a Java runtime, ship Windows arm64, or add extra Linux package formats.
Blue Engine is bundled. The Rust workflow has no production signing or notarization configuration.

Desktop `v*.*.*` releases and standalone npm/skill `npm-v*` releases (`@kunstmusik/blue-data`, `@kunstmusik/blue-cli`, and `skills/blue-projects`) are also independent; npm publication uses separate versions, `npm-v*` tags, the `npm-release` Environment, and the [npm tooling release guide](npm-release-guide.md).
