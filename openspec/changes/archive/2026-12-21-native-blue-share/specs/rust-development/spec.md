## ADDED Requirements

### Requirement: Native Blue Share client without Node.js helper

`blue-host` under the `unified-library` feature SHALL implement Blue Share natively in Rust using `ureq` with `rustls`. It MUST enforce host-only cookies, no redirects, a 16 MiB response cap, a 30-second timeout, allowlisted error projection, XML publish validation, `410` removal, `401` expiry, and reconciliation fencing across dialog close/reopen. Production builds SHALL target only `https://blue.kunstmusik.com`, and loopback overrides SHALL accept only `http://127.0.0.1:<port>`.

#### Scenario: Full Blue Share browse, import, publish, and remove against loopback server

- **WHEN** a `blue_host::libraries::Client` configured with a loopback `http://127.0.0.1:<port>` origin browses categories/resources, imports an item into SQLite, signs in, prepares and publishes a library item, lists submissions, removes an item, and signs out
- **THEN** all operations succeed with exact cookie isolation, revision checks, and SQLite state updates without launching Node.js

#### Scenario: Strict error, redirect, cookie, and reconciliation enforcement

- **WHEN** the server returns 302 redirects, `Domain=` or HTTP `Secure` cookies, 401 expiry, 403 `TERMS_NOT_ACCEPTED`, 410 `RESOURCE_REMOVED`, invalid publish XML, stale source revisions, or a dropped publish/remove response
- **THEN** the client refuses redirects and invalid cookies, projects only fixed error wording, expires sessions on 401, treats 410 removal as confirmed absence, and fences subsequent writes until `mine` reconciliation completes

### Requirement: Zero desktop Node.js helper coupling

The GPUI desktop application and `blue-host` SHALL have no temporary `native` module/API indirection, no `Runtime`/`Backend` helper layers, and no dependency on `rust/libraries/`, `apps/blue-gpui/library-bundle.sh`, Node.js, or `packages/blue-app`.

#### Scenario: Desktop dependency check enforces zero helper sites

- **WHEN** `node scripts/check-desktop-dependencies.mjs` and its test suite run
- **THEN** they pass with zero reviewed helper sites in desktop production code and confirm `rust/libraries/` and `library-bundle.sh` are absent
