# Blue 3

Blue is an object composition environment for [Csound](https://csound.com/).
Arrange musical ideas on a visual timeline, design instruments, route audio
through a mixer, and use automation and code to shape a composition. Blue
saves projects as `.blue` XML and generates Csound documents (`.csd`) for
playback and audio rendering.

New development on this branch targets the [Rust project model](rust/README.md)
and [GPUI desktop app](apps/blue-gpui/README.md). The Electron application
is in maintenance mode and remains the shipped application. Check [project import and save](openspec/specs/project-xml/evidence.md#bundled-project-inventory),
[editing support](openspec/specs/project-editing/spec.md) and
[rendering and runtime limits](openspec/specs/csd-generation/evidence.md#coverage-and-boundaries)
separately. Keep using Electron for unsupported workflows.
The Rust port follows Electron for behavior and appearance. Java Blue remains
the reference for historical projects and resources. Its source is preserved on the
[`legacy/blue-2.x`](https://github.com/kunstmusik/blue/tree/legacy/blue-2.x) branch.

**Starting a development session?** Read [AGENTS.md](AGENTS.md) in this checkout, then follow [the delivery workflow](openspec/delivery.md). The [roadmap](openspec/roadmap.md) separates proposed work from active changes and current behavior.

## Run the Rust app

Install the [pinned Rust toolchains](rust/README.md#standalone-builds) with rustup. For the [desktop build](apps/blue-gpui/README.md#run) on macOS use Xcode with the Metal toolchain. For [portable verification](rust/README.md#run-from-the-repository-root) use the pinned pnpm, Node, Playwright Chromium, a C compiler for QuickJS and `pnpm rust:setup`. The portable build does not require GPUI. Launch the welcome screen or open a small project from the repository root.

```sh
cargo run --locked --manifest-path apps/blue-gpui/Cargo.toml
pnpm rust:ui rust/fixtures/sine.blue
```

Use the welcome screen to create a project, open a `.blue` file, or return
to a recent project. A command-line project path opens read-only unless you pass
`--edit-project`. Use a disposable copy when [testing edits](apps/blue-gpui/README.md#preview-and-edit-blue-projects).
Playback uses the existing Blue Engine and Csound 7. For the portable
library, follow the [Rust and WASM setup](rust/README.md#run-from-the-repository-root).
The desktop and portable workspaces build independently.

## Working with Blue

The following features, downloads and packaging steps describe the maintained Electron release.

- **Compose with SoundObjects:** combine written Csound scores, piano-roll
  notes, patterns, audio files, and generated events. Nest phrases in
  PolyObjects and reuse material through the SoundObject Library.
- **Build instruments and effects:** edit orchestra code, use BlueSynthBuilder
  interfaces, and organize instruments, UDOs, and project-wide Csound text.
- **Mix and automate:** route instruments through mixer channels and effects,
  and automate instrument and mixer parameters.
- **Generate and render:** create CSD files, play projects through Blue Engine,
  render audio to disk, or use Blue Live for performance.

The [Blue 3 manual](docs/manual/index.qmd) covers installation, a first
project, editors, settings, and keyboard shortcuts. After launching Blue,
choose **File → Open Example Project…** to explore a bundled composition.

### Downloads and runtime requirements

Find published packages on the
[Releases page](https://github.com/kunstmusik/blue/releases) and see the
[changelog](CHANGELOG.md) for what's changed.
Development builds are available as artifacts from the
[Develop workflow](https://github.com/kunstmusik/blue/actions/workflows/develop.yml).
The release targets are macOS arm64, Windows x64, and Linux x64, with DMG,
Windows installer, AppImage, and Deb packages. macOS and Windows packages are
currently unsigned; macOS users should follow the first-launch quarantine
instructions in the [installation guide](docs/manual/installation.qmd) and
release notes before opening Blue.

Blue includes its own Blue Engine executable. Install **Csound 7** separately
for playback and rendering. Opening, editing, and saving projects does not
require Csound. Java-backed features, including Clojure and Jython execution,
require a Java runtime. See the [installation guide](docs/manual/installation.qmd)
for platform details.

### Node packages and agent skill

Blue's project library and headless compiler are published on npm for Node.js 22+:

- **Data library (`@kunstmusik/blue-data`)**: inspect, edit, migrate, and
  serialize `.blue` projects in Node (ESM and CommonJS with TypeScript
  declarations) or browser bundlers. See the
  [data package guide](packages/blue-data/README.md).
- **Command-line compiler (`@kunstmusik/blue-cli`)**: compile `.blue` projects
  to disk, realtime, or Blue Live `.csd` files (`npx @kunstmusik/blue-cli@next compile -p project.blue -o project.csd`). See the [CLI guide](packages/blue-cli/README.md).
- **Agent skill (`blue-projects`)**: work with the active desktop project through
  Blue MCP or use the Node tools on saved files. Install the skill into an
  agent workspace with:

  ```bash
  npx skills add kunstmusik/blue --skill blue-projects
  ```

  See [the skill definition](skills/blue-projects/SKILL.md) and the
  [npm tooling release guide](docs/npm-release-guide.md) for maintainer release
  procedures.

## Build from source

This section covers the Electron application. See [Run the Rust app](#run-the-rust-app) for GPUI.

Run workspace commands from the repository root with pnpm. `pnpm install` supplies
the locked [Vite+](https://viteplus.dev/) version locally. The workspace scripts use it to run Vite builds,
Vitest tests, Oxlint, and Oxfmt, so a global `vp` install is optional.

### Prerequisites

| Tool               | Requirement                                                          |
| ------------------ | -------------------------------------------------------------------- |
| Node.js            | 22.20+ on Node 22, 24.11+ on Node 24, or 26+. Rust CI uses Node 24.  |
| pnpm               | Use the version pinned in the root `package.json` (`packageManager`) |
| Java and Maven     | JDK 17+ and Maven 3+ for the Java helper                             |
| Native build tools | CMake 3.21+ and a C/C++ toolchain                                    |
| Quarto             | Required to build the manual and application packages                |
| Csound 7           | Required for desktop staging, playback, rendering, and audio tests   |

To build desktop Score and Clips playback, install the Csound 7 plugin headers
before configuring Blue Engine. See the [native build and probe checks](native/blue-engine/README.md#building)
and [playback architecture](docs/blue-engine.md).

The native build bootstraps the repository's pinned vcpkg revision. The first
build needs network access to download native and Java dependencies. On
macOS, install Xcode or the Xcode Command Line Tools for the native toolchain.

### Start the desktop app

```bash
git clone https://github.com/kunstmusik/blue.git
cd blue
pnpm install --frozen-lockfile
pnpm build
pnpm --filter @blue/app dev
```

`pnpm build` builds the workspace packages, including Blue Engine and the Java
helper. The `dev` command launches the Electron app with development reloads
and uses the engine built from this checkout.

To build the bundled manual and launch the compiled app:

```bash
pnpm build:manual
pnpm --filter @blue/app start
```

### Package the app

After building, create and verify an unsigned unpacked application:

```bash
pnpm --filter @blue/app rebuild:native
pnpm --filter @blue/app package:dir
pnpm --filter @blue/app verify:packaged-app
```

Use `pnpm app:package` to produce the current platform's installer. Packaging
builds the manual, stages Blue Engine, generates release metadata, and validates
package inputs. See the [release guide](docs/release-guide.md) for release
channels, platform packaging, verification, and publication procedures.

## Repository layout

| Location                                                  | Purpose                                                                             |
| --------------------------------------------------------- | ----------------------------------------------------------------------------------- |
| `apps/blue-gpui`                                          | Rust desktop, project sessions, Csound editor and engine process                    |
| `rust`                                                    | Native and WASM model, host adapters, parity tests and example inventory            |
| `openspec`                                                | Current contracts, governance, active and archived changes                          |
| `packages/blue-app` (`@blue/app`)                         | Electron main process, preload contracts, and React desktop UI                      |
| `packages/blue-score-host`                                | Node command execution for maintained Electron and CLI workflows                    |
| `packages/blue-data` (`@blue/data`)                       | Platform-neutral project models, XML loading/saving, migrations, and CSD generation |
| `packages/blue-engine-client` (`@blue/engine-client`)     | Node.js client and versioned protocol for Blue Engine                               |
| `packages/blue-java` (`@blue/java-runtime`)               | Java helper for project-scoped Clojure and Jython execution                         |
| `packages/blue-cli` (`blue-cli` / `@kunstmusik/blue-cli`) | Command-line compilation of `.blue` projects into `.csd` files                      |
| `skills/blue-projects`                                    | Installable agent skill and walkthroughs for Blue `.blue` projects                  |
| `native/blue-engine` (`@blue/engine-native`)              | C++ Csound sidecar, native builds, and engine tests                                 |
| `docs/manual`                                             | Quarto source for the bundled user manual                                           |
| `docs`                                                    | Architecture conventions, release procedures, and contributor references            |
| `examples`                                                | Example compositions and supporting resources                                       |
| `specs`                                                   | Historical Java and Electron evidence and maintained audit inputs                   |

See the [data package guide](packages/blue-data/README.md),
[CLI guide](packages/blue-cli/README.md),
[Java runtime guide](packages/blue-java/README.md), and
[engine guide](native/blue-engine/README.md) for component details.

## Architecture and compatibility

`BlueData` owns the canonical in-memory project, and `.blue` XML is the
canonical project format. Native Rust and WASM use one portable reader and
compiler. GPUI owns desktop files, history and playback through the engine's
`--run-csound` command. The [host contract](openspec/specs/host-execution/spec.md)
describes optional script execution and resource access.

In the maintained implementation, the portable `@blue/data` package handles models,
serialization, migrations, and CSD generation without Node.js, DOM, or
Electron APIs. Electron main owns filesystem access, processes, Java, and
engine integration; the renderer communicates through typed preload and
IPC contracts. User-visible project edits go through the document bridge
and project history for undo/redo.

Blue Engine runs as a separate process, loads Csound at runtime, and
communicates with Electron through ZeroMQ. The application bundles
the engine built from the same source revision.

Java Blue is the behavioral reference for supported legacy projects and
resources. Compatibility work uses explicit serialization contracts and
documented migrations, with diagnostics for unexpected input. Java Blue is
not required to read Blue 3 extensions. See the
[project constitution](openspec/constitution.md) for the governing
compatibility and ownership rules, and
[repository history](REPOSITORY_HISTORY.md) for the Java/TypeScript
repository transition.

## Contributing

### Rust and GPUI development

Read [AGENTS.md](AGENTS.md), the
[project constitution](openspec/constitution.md), and
[licensing guidance](LICENSING.md) before making changes. Material changes use OpenSpec. Read the [current contracts](openspec/specs/),
then use `pnpm exec openspec list` to find [active work](openspec/changes/).
Keep proposals, deltas, designs and tasks together. Run `pnpm spec:check`
before and after archival. Carry evidence forward with the relevant capability.

For Rust run `pnpm rust:verify` and for GPUI run `pnpm rust:ui:test` and
[desktop checks](apps/blue-gpui/README.md#checks). The [inventory](openspec/specs/project-xml/evidence.md#bundled-project-inventory)
tracks actual project compatibility separately from the focused parity suite.

Use the [maintainer documentation index](docs/README.md) to find current
architecture, renderer, testing, and release guidance.
For Rust features, compare with Electron and add focused regression coverage.
Use Java Blue to verify legacy serialization and migration rules. Larger module changes follow the
[modularization guide](docs/modularization.md).

### Electron maintenance and workspace checks

Use these package checks for Electron and TypeScript changes. Run the workspace checks for changes spanning packages or shared behavior.

```bash
# Focused package tests
pnpm --filter @blue/data test
pnpm --filter @blue/app test

# Application build checks
pnpm --filter @blue/app build:main
pnpm --filter @blue/app typecheck:renderer

# Workspace checks
pnpm test
pnpm lint
git diff --check
```

`pnpm test` runs the package suites in dependency order and then runs the
repository script tests. Use `pnpm --filter @blue/app test:browser` for browser
correctness. The full `pnpm build` also type-checks the app's main and preload
tests without emitting them and produces the Electron bundles.

`pnpm lint` runs Oxlint, the renderer typography audit, the native and Java lint
checks, and Oxfmt's format check. Use `pnpm format:check` for a format-only check
or `pnpm format` to apply formatting. For direct tool access, run `pnpm exec vp`
from the root or `pnpm --filter <package> exec vp` in the relevant package
context.

The [developer guide](docs/manual/developer.qmd) has additional build and
extension guidance.

Application correctness tests run automatically in CI, including browser coverage.
Speed measurements use separate opt-in `test:performance`,
`test:performance:browser`, and `test:performance:engine` commands in `@blue/app`.
Use controlled desktop hardware for performance acceptance; manual hosted CI is
available for diagnosis. `@blue/data` also provides `test:performance` for its model
workloads. See [performance testing](docs/performance-testing.md)
for setup, evidence interpretation, and the data package's opt-in measurements.
Run `pnpm test:performance` at the root to execute each package's same-named
script serially (currently data and app Node measurements). Browser and engine
measurements use their dedicated package commands.

## License

Blue-authored code and documentation are **GPL-3.0-or-later** by default.
Reusable packages have their own license scopes, Java helper source is
EPL-2.0, and third-party material retains its original terms. The manual is
licensed under GFDL 1.3. See [LICENSE](LICENSE), the
[scope map](LICENSING.md), and [third-party notices](THIRD_PARTY_NOTICES.md)
for the applicable terms.
