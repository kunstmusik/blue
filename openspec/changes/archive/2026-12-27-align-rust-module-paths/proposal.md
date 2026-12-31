## Why

Explicit paths currently obscure ordinary parent and child relationships.

## What Changes

Use ordinary Rust module paths for the library conflict helper, BlueX7 diagram data and launcher refresh tests. Keep one shared host audio fixture and document its integration test path.

## Capabilities

No runtime requirement changes. This is an engineering follow-up to the Phase 217 audit.

## Impact

Preserve module visibility, test names, generated references and all diagram content. Check for references before moving files.
