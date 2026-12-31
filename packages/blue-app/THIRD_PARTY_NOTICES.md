# Blue application license notices

Blue application source is GPL-3.0-or-later; the text is `GPL-3.0-or-later.txt` in this folder. Component licenses remain scoped to their respective source or bundled assets.

- The Java helper is a separate process. Blue-owned Java source is EPL-2.0; its shaded JAR and Python resources include the separate licenses described in the installed `Resources/assets/java/THIRD_PARTY_NOTICES.md`.
- PMask is distributed as a separate GPL-2.0-or-later Python library. Its license and source are included in `Resources/assets/java/pythonLib/blue/pmask/`.
- Creative Commons licenses for bundled sample projects are described in `Resources/assets/examples/THIRD_PARTY_NOTICES.md`. CC BY-NC examples remain restricted to noncommercial use.
- `NPM-PRODUCTION-DEPENDENCIES.md` lists the app's locked production npm dependencies by their declared license identifiers, including dependencies pulled through workspace packages. Electron's `LICENSE` and `LICENSES.chromium.html` are copied into the installed licenses directory from the pinned runtime during packaging.
- Blue Engine loads Csound 7 at runtime. Its Score voice host, live mixer and Windows confined renderer build against the public Csound plugin SDK, licensed under LGPL-2.1-or-later. The library and SDK are supplied separately. See `LGPL-2.1-or-later.txt` and [the Csound source and SDK](https://github.com/csound/csound/tree/7.0.0).
- The static native engine includes libzmq 4.3.5 under MPL-2.0, libsodium 1.0.22 under ISC (libsodium-ISC.txt) and Boost.Multiprecision 1.91.0 headers under BSL-1.0; see the matching license files in this folder. [libzmq 4.3.5 source](https://github.com/zeromq/libzmq/tree/v4.3.5).

License texts in the installed licenses directory come from the repository's root `LICENSES/`. Package metadata and the component notices identify which terms apply to each work.

`MIT.txt` in the installed licenses directory carries the Blue-authored MIT notice used by reusable Blue packages. Third-party MIT components retain their own copyright notices and license files alongside their packaged dependencies or in the installed licenses directory.

- The renderer bundles `@tanstack/react-query` 5.104.4 and `@tanstack/query-core` 5.104.4, MIT, Copyright (c) 2021-present Tanner Linsley. Their copyright and permission text is preserved in installed `Resources/licenses/TanStack-Query-MIT.txt`. Published sources: https://registry.npmjs.org/@tanstack/react-query/-/react-query-5.104.4.tgz and https://registry.npmjs.org/@tanstack/query-core/-/query-core-5.104.4.tgz.

- Legacy library import uses the ISC-licensed [saxes 6.0.0](https://github.com/lddubeau/saxes/tree/v6.0.0) parser and its MIT-licensed [xmlchars 2.2.0](https://github.com/lddubeau/xmlchars/tree/v2.2.0) dependency in the Electron main process. Their full notices are installed as `Resources/licenses/Saxes-ISC.txt` and `Resources/licenses/Xmlchars-MIT.txt`.

- Local MCP server support in the Electron main process bundles `@modelcontextprotocol/server` 2.4.0, `@modelcontextprotocol/core` 2.4.0, and `@modelcontextprotocol/node` 2.1.2 (Apache-2.0 with retained MIT notice for Copyright (c) 2024-2025 Model Context Protocol a Series of LF Projects, LLC). The composite license text is preserved verbatim in installed `Resources/licenses/MCP-TypeScript-SDK-Apache-2.0-MIT.txt`.

- Schema validation for the local MCP server uses `zod` 4.6.7 (MIT, Copyright (c) 2025 Colin McDonnell); its license text is installed as `Resources/licenses/Zod-MIT.txt`.

- The MCP Node HTTP adapter uses `hono` 4.13.22 (MIT, Copyright (c) 2021 - present, Yusuke Wada and Hono contributors; with retained in-package MIT headers in `dist/types/jsx/intrinsic-elements.d.ts` and `dist/helper/css/common.js` / `dist/cjs/helper/css/common.js`) and `@hono/node-server` 2.1.11 (MIT, Copyright (c) 2022 - present, Yusuke Wada and Hono contributors). Their license texts are installed as `Resources/licenses/Hono-MIT.txt` and `Resources/licenses/Hono-Node-Server-MIT.txt`.
