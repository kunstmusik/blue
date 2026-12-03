# Blue app production dependency license inventory

Generated from the installed production dependency graph with `pnpm licenses list --json -P --filter @blue/app` on 2026-11-26, then augmented with production dependencies of the workspace packages `@blue/data` and `@blue/engine-client`. The app filter does not report the full dependency graph of those workspace packages. Versions reflect the lockfile installation at generation time. This inventory records package metadata; consult each package license file for full terms. Electron is listed separately because the Electron runtime is packaged from a development dependency.

## 0BSD

- `tslib` 2.8.1

## Apache-2.0

- `@modelcontextprotocol/core` 2.4.0 (composite Apache-2.0 + retained MIT notice in `MCP-TypeScript-SDK-Apache-2.0-MIT.txt`)
- `@modelcontextprotocol/node` 2.1.2 (same notice)
- `@modelcontextprotocol/server` 2.4.0 (same notice)
- `node-osc` 11.7.1

## BSD-3-Clause

- `hoist-non-react-statics` 3.3.2

## ISC

- `@nextjournal/lang-clojure` 1.0.0
- `@nextjournal/lezer-clojure` 1.0.0
- `lucide-react` 0.563.0
- `saxes` 6.0.0

## MIT

- `@blue/score-host` 0.0.1 (Blue workspace package)

- `xmlchars` 2.2.0 (through `saxes`)

- `@tanstack/react-query` 5.104.4 (added 2026-10-18; Tanner Linsley notice in `TanStack-Query-MIT.txt`)
- `@tanstack/query-core` 5.104.4 (same notice)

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
- `@hono/node-server` 2.1.11 (through `@modelcontextprotocol/node`; notice in `Hono-Node-Server-MIT.txt`)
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
- `hono` 4.13.22 (through `@modelcontextprotocol/node`; notice in `Hono-MIT.txt`)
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
- `zod` 4.6.7 (Colin McDonnell notice in `Zod-MIT.txt`)
- `zustand` 5.0.15

## MIT AND MPL-2.0

- `zeromq` 6.8.0

## OFL-1.1

- `@fontsource/roboto` 5.3.0

## Additional production dependencies through `@blue/data`

| Package                                   | Version | License |
| ----------------------------------------- | ------- | ------- |
| `@rgrove/parse-xml`                       | 4.2.3   | ISC     |
| `@jitl/quickjs-ffi-types`                 | 0.32.0  | MIT     |
| `@jitl/quickjs-wasmfile-debug-asyncify`   | 0.32.0  | MIT     |
| `@jitl/quickjs-wasmfile-debug-sync`       | 0.32.0  | MIT     |
| `@jitl/quickjs-wasmfile-release-asyncify` | 0.32.0  | MIT     |
| `@jitl/quickjs-wasmfile-release-sync`     | 0.32.0  | MIT     |
| `quickjs-emscripten`                      | 0.32.0  | MIT     |
| `quickjs-emscripten-core`                 | 0.32.0  | MIT     |

## Electron runtime

- [Electron 44.9.1](https://github.com/electron/electron/tree/v44.9.1) (MIT; Chromium and Node.js runtime); the app package copies its upstream license files to `Resources/licenses/Electron-LICENSE` and `Resources/licenses/Electron-LICENSES.chromium.html`.
