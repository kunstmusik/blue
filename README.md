# Blue 3

Blue is an object composition environment for [Csound](https://csound.com/).
Arrange musical ideas on a visual timeline, design instruments, route audio
through a mixer, and use automation and code to shape a composition. Blue
saves projects as `.blue` XML and generates Csound documents (`.csd`) for
playback and audio rendering.

Blue's main desktop app is written in **Rust with GPUI**. Start with the
[desktop guide](apps/blue/README.md) for the current controls and workflows.
The Electron desktop is retired as the primary app. Its source remains available
for earlier beta support and comparisons.

## Try Blue

- **Install Blue Beta.** See the [beta.8 downloads, backup and rollback guide](docs/beta-installation.md) before using a project or library from an earlier version.
- **Test the Rust desktop.** Follow the [test installer guide](apps/blue/packaging/README.md)
  to download a build for a specific commit from GitHub Actions. Choose the DMG
  for Apple silicon, EXE for Windows x64, or AppImage or DEB for Linux x64.
  These builds are unsigned or ad hoc signed. Keep your existing installation
  and back up projects, media and the shared user library before testing.
- **Find a published version.** Check [GitHub Releases](https://github.com/kunstmusik/blue/releases)
  and the [changelog](CHANGELOG.md) for the app and requirements in each release.
  The [Blue 3 manual](docs/manual/index.qmd) includes some instructions from the Electron betas.
  The Rust desktop has its own [platform verification record](openspec/specs/rust-development/platforms.md).

You can open, edit and save projects without Csound. For playback and rendering,
install double-precision **Csound 7** with its plugins. The test installers
include Blue Engine. Java-backed scripts such as Jython and Clojure require
Java 17 or later. The installed Rust app runs without Node.js.

## Working with Blue

1. Choose **New Project** on Welcome or **File → Open Example Project** to
   explore an editable example. To continue an existing composition, [open a
   copy](apps/blue/README.md#work-with-projects) and keep its relative media paths intact.
2. [Add an instrument](apps/blue/README.md#create-and-exchange-instruments),
   [arrange phrases](apps/blue/README.md#arrange-several-phrases), edit
   [Piano Roll notes](apps/blue/README.md#edit-piano-roll-notes) or
   [paint a pattern](apps/blue/README.md#paint-a-patternobject).
3. [Mix the project](apps/blue/README.md#work-with-mixer-inserts-and-channel-gates),
   press **Play** to listen, then use **Render to Disk** to export audio.
   Only play trusted files. Review [audio setup](apps/blue/README.md#play-audio)
   and [script permissions](apps/blue/README.md#allow-project-scripts) first.

When moving a piece between versions, save under a new name, reopen it and
check media, automation and the rendered sound before replacing your original.
[Project loading](openspec/specs/project-xml/evidence.md#bundled-project-inventory),
[editing](openspec/specs/project-editing/spec.md) and
[rendering](openspec/specs/csd-generation/evidence.md#coverage-and-boundaries)
have separate compatibility checks. See also [recovering unsaved work](apps/blue/README.md#recover-unsaved-work).

## Build from source

### Prerequisites

Install rustup and the [native desktop build tools](apps/blue/README.md#run). On macOS use Xcode with
Metal support. For Linux packages see the [desktop CI setup](.github/workflows/desktop-checks.yml).
The desktop and [portable Rust and WASM workspace](rust/README.md#standalone-builds)
use separate pinned toolchains.

For workspace scripts use Node.js 22.20+ on Node 22, 24.11+ on Node 24, or
26+, and the pnpm version pinned in [package.json](package.json). Rust CI
uses Node 24. Follow the [workspace setup](rust/README.md#run-from-the-repository-root)
for the filtered install, Chromium and WASM tools.

### Run the Rust app

From the repository root, launch Welcome with Cargo. Running from the app
directory selects its [pinned toolchain](apps/blue/rust-toolchain.toml).

```sh
cd apps/blue
cargo run --locked
```

Alternatively, run these commands from the repository root with pnpm.
The second opens a small project read-only. Use `--edit-project` with a
disposable copy for editing from the command line.

```sh
pnpm rust:ui
pnpm rust:ui rust/fixtures/sine.blue
```

For audio from a source build, [build Blue Engine](native/blue-engine/README.md#building)
with the Csound 7 SDK and configure the [ZeroMQ client and engine paths](apps/blue/README.md#play-audio).
See [how project playback works](docs/blue-engine.md#gpui-project-playback).

## Command-line tools and integrations

- Generate a disk CSD without opening a window with `Blue --compile piece.blue --output piece.csd`.
  Choose an unused output path. See [project commands](apps/blue/README.md#work-with-projects).
- For Node.js, use the [Blue CLI](packages/blue-cli/README.md) to compile
  disk, realtime and Blue Live CSDs or the [Blue Data package](packages/blue-data/README.md)
  to inspect and edit saved projects.
- For agent access, review [local control permissions](apps/blue/README.md#local-control-services)
  and the [blue-projects skill](skills/blue-projects/SKILL.md).

## Contributing

Read [AGENTS.md](AGENTS.md), the [constitution](openspec/constitution.md)
and [licensing guidance](LICENSING.md). The [maintainer index](docs/README.md)
links to ownership, testing and release guides. Follow [OpenSpec delivery](openspec/delivery.md)
for material changes. Check [current requirements](openspec/specs/),
[active changes](openspec/changes/) and the [roadmap](openspec/roadmap.md).

- **Native development.** The [offline Rust launcher](rust/README.md#offline-native-launcher) selects the pinned compiler for each project and uses cached dependencies.
- **Desktop.** Start in [apps/blue](apps/blue/README.md#checks).
  Run `pnpm rust:ui:test` for headless tests and `pnpm rust:ui:verify` for full desktop checks.
- **Data and hosts.** [Rust](rust/README.md) owns the portable project model,
  XML and CSD generation, WASM bindings and native host adapters. Run
  `pnpm rust:verify` and, for shared libraries, `pnpm rust:libraries:test`.
- **Compatibility.** Use the [Electron and TypeScript reference](packages/AGENTS.md)
  for comparisons and the [Electron build guide](docs/release-guide.md#local-prerequisites)
  for beta support. See [repository history](REPOSITORY_HISTORY.md) for
  [Java Blue](https://github.com/kunstmusik/blue/tree/legacy/blue-2.x) and the earlier transition.

## License

Blue-authored code and documentation are **GPL-3.0-or-later** by default.
Reusable packages have their own license scopes, Java helper source is
EPL-2.0, and third-party material retains its original terms. The manual is
licensed under GFDL 1.3. See [LICENSE](LICENSE), the
[scope map](LICENSING.md), and [third-party notices](THIRD_PARTY_NOTICES.md)
for the applicable terms.
