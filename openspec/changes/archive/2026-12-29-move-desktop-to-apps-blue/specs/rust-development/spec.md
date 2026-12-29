## MODIFIED Requirements

### Requirement: Zero desktop Node.js helper coupling

The GPUI desktop application in `apps/blue` and `blue-host` SHALL have no temporary `native` module/API indirection, no `Runtime`/`Backend` helper layers, and no dependency on `rust/libraries/`, `apps/blue/library-bundle.sh`, Node.js, or `packages/blue-app`.

#### Scenario: Desktop dependency check enforces zero helper sites

- **WHEN** `node scripts/check-desktop-dependencies.mjs` and its test suite run
- **THEN** they inspect the desktop in `apps/blue`, pass with zero reviewed helper sites in desktop production code and confirm `rust/libraries/` and `library-bundle.sh` are absent
