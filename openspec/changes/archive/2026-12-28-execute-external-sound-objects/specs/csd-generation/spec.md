## ADDED Requirements

### Requirement: External script needs, fingerprinting, and live-refresh isolation

Generation SHALL report `External` script needs across Score, `Machine(EXTERNAL)`, Library, `PolyObject`, Clips, Blue Live, and `Frozen` originals, fingerprint both command lines and text bodies, support host-backed Score Object Test, and never execute `External` commands during live Clips refresh.

#### Scenario: Needs and fingerprint

- **WHEN** a project contains a `Content::External` or `Content::Machine(EXTERNAL)` object
- **THEN** `script_source(ScriptKind::External)` covers both command lines and text bodies, and `render_script_needs`, `clip_script_needs`, and `blue_live_script_needs` report `external` when required

#### Scenario: Live Clips refresh

- **WHEN** a user edits an `External` clip while Clips are playing
- **THEN** `prepare_clip_updates_incremental` refuses the edited clip without running any shell command

#### Scenario: Host-free Score Object Test

- **WHEN** host-free `test_score_object` is called on a non-empty `External` object
- **THEN** it continues to refuse with `"External commands are unavailable in Score Object Test."` while `test_external_score_object_with_host` executes with an explicit host callback
