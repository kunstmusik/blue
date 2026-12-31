# Blue app production dependency license inventory

This page covers Electron and npm tooling. For Rust use the [portable and host inventory](../rust/licenses/portable.json), [GPUI inventory](../rust/licenses/gpui.json) and [bundle review](../LICENSING.md#rust-dependency-and-bundle-review).

Generated on 2026-11-16 from the installed production dependencies. Regenerate
this inventory when the package graph changes. Use the lockfile and run:

```sh
pnpm licenses list --json -P --filter @blue/app
pnpm licenses list --json -P --filter @blue/data
pnpm licenses list --json -P --filter @blue/engine-client
pnpm licenses list --json -P --filter blue-cli
```

The app filter needs the workspace-package reports for the full graph. This
inventory records package metadata. Consult each package's license file for
its terms. The release operator also checks the notices that ship in each
installer under the [licensing rules](../LICENSING.md).

## 0BSD

- `tslib` 2.8.1

## Apache-2.0

- `node-osc` 11.7.1

## BSD-3-Clause

- `hoist-non-react-statics` 3.3.2

## ISC

- `@nextjournal/lang-clojure` 1.0.0
- `@nextjournal/lezer-clojure` 1.0.0
- `lucide-react` 0.563.0
- `saxes` 6.0.0

## MIT

- `@babel/runtime` 7.29.7
- `@codemirror/autocomplete` 6.20.3
- `@codemirror/commands` 6.11.1
- `@codemirror/lang-javascript` 6.2.5
- `@codemirror/lang-python` 6.2.1
- `@codemirror/language` 6.12.4
- `@codemirror/lint` 6.9.7
- `@codemirror/search` 6.7.2
- `@codemirror/state` 6.7.5
- `@codemirror/view` 6.43.12
- `@floating-ui/core` 1.8.0
- `@floating-ui/dom` 1.8.0
- `@floating-ui/react-dom` 2.1.9
- `@floating-ui/utils` 0.2.12
- `@kunstmusik/codemirror-lang-csound` 1.0.4
- `@lezer/common` 1.5.2
- `@lezer/highlight` 1.2.3
- `@lezer/javascript` 1.5.5
- `@lezer/lr` 1.4.10
- `@lezer/python` 1.1.19
- `@marijn/find-cluster-break` 1.0.4
- `@radix-ui/number` 1.1.3
- `@radix-ui/primitive` 1.1.3, 1.1.7
- `@radix-ui/react-arrow` 1.1.7, 1.1.15
- `@radix-ui/react-collection` 1.1.7, 1.1.15
- `@radix-ui/react-compose-refs` 1.1.2, 1.1.5
- `@radix-ui/react-context` 1.1.2, 1.2.2
- `@radix-ui/react-context-menu` 2.2.16
- `@radix-ui/react-direction` 1.1.1, 1.1.4
- `@radix-ui/react-dismissable-layer` 1.1.11, 1.1.19
- `@radix-ui/react-dropdown-menu` 2.1.16
- `@radix-ui/react-focus-guards` 1.1.3, 1.1.6
- `@radix-ui/react-focus-scope` 1.1.7, 1.1.16
- `@radix-ui/react-id` 1.1.1, 1.1.4
- `@radix-ui/react-menu` 2.1.16
- `@radix-ui/react-popper` 1.2.8, 1.3.7
- `@radix-ui/react-portal` 1.1.9, 1.1.17
- `@radix-ui/react-presence` 1.1.5, 1.1.10
- `@radix-ui/react-primitive` 2.1.3, 2.1.10
- `@radix-ui/react-roving-focus` 1.1.11
- `@radix-ui/react-select` 2.3.7
- `@radix-ui/react-slot` 1.2.3, 1.3.3
- `@radix-ui/react-tooltip` 1.2.8
- `@radix-ui/react-use-callback-ref` 1.1.1, 1.1.4
- `@radix-ui/react-use-controllable-state` 1.2.2, 1.2.6
- `@radix-ui/react-use-effect-event` 0.0.2, 0.0.5
- `@radix-ui/react-use-escape-keydown` 1.1.1
- `@radix-ui/react-use-layout-effect` 1.1.1, 1.1.4
- `@radix-ui/react-use-previous` 1.1.4
- `@radix-ui/react-use-rect` 1.1.1, 1.1.4
- `@radix-ui/react-use-size` 1.1.1, 1.1.4
- `@radix-ui/react-visually-hidden` 1.2.3, 1.2.11
- `@radix-ui/rect` 1.1.1, 1.1.3
- `@react-dnd/asap` 4.0.1
- `@react-dnd/invariant` 2.0.0
- `@react-dnd/shallowequal` 2.0.0
- `@tanstack/query-core` 5.104.4
- `@tanstack/react-query` 5.104.4
- `@tanstack/react-table` 8.21.3
- `@tanstack/table-core` 8.21.3
- `aria-hidden` 1.2.6
- `clsx` 2.1.1
- `cmake-ts` 1.0.2
- `codemirror` 6.0.2
- `crelt` 1.0.7
- `detect-node-es` 1.1.0
- `dnd-core` 14.0.1
- `dockview` 5.2.0
- `dockview-core` 5.2.0
- `fast-deep-equal` 3.1.3
- `get-nonce` 1.0.1
- `memoize-one` 5.2.1
- `midi-file` 1.2.4
- `node-addon-api` 8.9.2
- `react` 19.2.5
- `react-arborist` 3.16.0
- `react-dnd` 14.0.5
- `react-dnd-html5-backend` 14.1.0
- `react-dom` 19.2.5
- `react-is` 16.13.1
- `react-remove-scroll` 2.7.2
- `react-remove-scroll-bar` 2.3.8
- `react-style-singleton` 2.2.3
- `react-window` 1.8.11
- `redux` 4.2.1, 5.0.1
- `scheduler` 0.27.0
- `sonner` 2.0.8
- `style-mod` 4.1.4
- `tailwind-merge` 3.7.0
- `use-callback-ref` 1.3.3
- `use-sidecar` 1.1.3
- `use-sync-external-store` 1.7.0
- `w3c-keyname` 2.2.8
- `xmlchars` 2.2.0
- `zustand` 5.0.15

## MIT AND MPL-2.0

- `zeromq` 6.8.0

## OFL-1.1

- `@fontsource/roboto` 5.3.0

## Production dependencies through `@blue/data`

| Package                                   | Version | License |
| ----------------------------------------- | ------- | ------- |
| `@jitl/quickjs-ffi-types`                 | 0.32.0  | MIT     |
| `@jitl/quickjs-wasmfile-debug-asyncify`   | 0.32.0  | MIT     |
| `@jitl/quickjs-wasmfile-debug-sync`       | 0.32.0  | MIT     |
| `@jitl/quickjs-wasmfile-release-asyncify` | 0.32.0  | MIT     |
| `@jitl/quickjs-wasmfile-release-sync`     | 0.32.0  | MIT     |
| `@rgrove/parse-xml`                       | 4.2.3   | ISC     |
| `quickjs-emscripten`                      | 0.32.0  | MIT     |
| `quickjs-emscripten-core`                 | 0.32.0  | MIT     |

## Production dependencies through `@blue/engine-client`

| Package          | Version | License         |
| ---------------- | ------- | --------------- |
| `cmake-ts`       | 1.0.2   | MIT             |
| `node-addon-api` | 8.9.2   | MIT             |
| `zeromq`         | 6.8.0   | MIT AND MPL-2.0 |

## Electron runtime

- [Electron 44.9.1](https://github.com/electron/electron/tree/v44.9.1) (MIT, Chromium and Node.js runtime) is packaged from the app's development dependencies. Packaging copies the upstream license files to `Resources/licenses/Electron-LICENSE` and `Resources/licenses/Electron-LICENSES.chromium.html`.

## Standalone npm packages and skill distribution boundaries

Standalone npm archives and the GitHub-installed `blue-projects` skill have narrower license scopes than the GPL-3.0-or-later Blue desktop application (see [LICENSING.md](../LICENSING.md)).

### `@kunstmusik/blue-data` (`packages/blue-data`)

- **Package license expression**: `MIT AND Apache-2.0`.
- **Shipped license, notice, and provenance files**: `LICENSE` (`MIT` for Blue-authored code and post-baseline modifications to `bluex7.orc`), `LICENSES/Apache-2.0.txt` (for the six incorporated Google `msfa` lookup tables), `THIRD_PARTY_NOTICES.md`, `resources/blue-x7-modern/ATTRIBUTION.md`, and `resources/blue-x7-modern/provenance.json`.
- **npm runtime dependencies** (installed separately by npm; `devDependencies` excluded):
  - `@rgrove/parse-xml` `4.2.3` (`ISC`)
  - `quickjs-emscripten` `0.32.0` (`MIT`, plus `@jitl/quickjs-ffi-types`, `@jitl/quickjs-wasmfile-debug-asyncify`, `@jitl/quickjs-wasmfile-debug-sync`, `@jitl/quickjs-wasmfile-release-asyncify`, `@jitl/quickjs-wasmfile-release-sync`, and `quickjs-emscripten-core` at `0.32.0`, all `MIT` — listed in [Production dependencies through `@blue/data`](#production-dependencies-through-bluedata)).

- **Documentation build tool**: [TypeDoc 0.28.20](https://github.com/TypeStrong/typedoc/tree/v0.28.20) (Apache-2.0) is a development dependency. Its generated HTML and theme assets are outside the npm archive.

### `@kunstmusik/blue-cli` (`packages/blue-cli`)

- **Package license field**: `SEE LICENSE IN THIRD_PARTY_NOTICES.md`, separating the JavaScript CLI bundle, externalized npm runtime dependencies, and separate-process Java helper scopes.
- **JavaScript CLI bundle (`dist/blue-cli.cjs`)**: `MIT AND Apache-2.0 AND ISC` (bundles MIT Blue CLI/`@blue/data`/`commander` code, `Apache-2.0` Google `msfa` lookup tables from `@blue/data`, and `ISC` `@rgrove/parse-xml`). Ships `LICENSE` (`MIT`), `LICENSES/Apache-2.0.txt`, `LICENSES/ISC.txt`, `THIRD_PARTY_NOTICES.md`, and `dist/attribution/` (`blue-data.md`, `blue-x7-msfa.md`, `provenance.json`).
- **Externalized npm runtime dependencies** (installed separately by npm for the consumer platform; `@blue/data`, `@blue/java-runtime`, `commander`, and `esbuild` stay in `devDependencies`):

| Package                                   | Version | License         |
| ----------------------------------------- | ------- | --------------- |
| `@jitl/quickjs-ffi-types`                 | 0.32.0  | MIT             |
| `@jitl/quickjs-wasmfile-debug-asyncify`   | 0.32.0  | MIT             |
| `@jitl/quickjs-wasmfile-debug-sync`       | 0.32.0  | MIT             |
| `@jitl/quickjs-wasmfile-release-asyncify` | 0.32.0  | MIT             |
| `@jitl/quickjs-wasmfile-release-sync`     | 0.32.0  | MIT             |
| `cmake-ts`                                | 1.0.2   | MIT             |
| `node-addon-api`                          | 8.9.2   | MIT             |
| `quickjs-emscripten`                      | 0.32.0  | MIT             |
| `quickjs-emscripten-core`                 | 0.32.0  | MIT             |
| `zeromq`                                  | 6.8.0   | MIT AND MPL-2.0 |

- **Separate-process Java helper (`dist/java/`)**:
  - `dist/java/source/`: Blue-authored Java sources (`dist/java/source/java/**`) and `dist/java/source/pom.xml` (`EPL-2.0`).
  - `dist/java/blue-java.jar`: mixed-license shaded JAR (`EPL-1.0`, `MPL-2.0`, `BSD-2-Clause`, `Apache-2.0`, `MIT`, and `PSF/Jython`, plus `META-INF/NOTICE-BLUE-JAVA.txt`).
  - `dist/java/pythonLib/`: Jython standard Python libraries retaining `GPL-2.0-or-later` (`blue/pmask/COPYING`, `blue/orchestra/COPYING`) and `wxWindows-Library-License-3.1` (`blue/jythonconsole/COPYING`) notices.
  - `dist/java/THIRD_PARTY_NOTICES.md` and `dist/java/licenses/`: archive-local component notice table and all 19 shared license texts copied from root `LICENSES/`.

### `skills/blue-projects`

- **License**: repository-default `GPL-3.0-or-later` (declared in [skills/blue-projects/SKILL.md](../skills/blue-projects/SKILL.md)).
- **Shipped license file**: [skills/blue-projects/LICENSE](../skills/blue-projects/LICENSE) (verbatim copy of root [LICENSE](../LICENSE)) packaged alongside `SKILL.md`, `references/node.md`, and the original asset-free fixture `assets/example.blue`.

## Workspace build/test-only dependencies

These lockfile entries belong to the repository's build and test toolchain.
They are not production runtime dependencies and their code is not emitted in
the documentation site. The Quarto manual's generated runtime assets have a
separate version-pinned inventory in
[`docs/site/quarto-1.10.18-NOTICES.md`](site/quarto-1.10.18-NOTICES.md).

| Package                                                               | Version | License | Scope                                  |
| --------------------------------------------------------------------- | ------- | ------- | -------------------------------------- |
| [parse5](https://github.com/inikulin/parse5/tree/v8.0.1)              | 8.0.1   | MIT     | Direct root devDependency (build/test) |
| [yaml](https://github.com/eemeli/yaml/tree/v2.9.1)                    | 2.9.1   | ISC     | Build-tool dependency                  |
| [http-server](https://github.com/http-party/http-server/tree/v14.1.1) | 14.1.1  | MIT     | Local documentation preview only       |
