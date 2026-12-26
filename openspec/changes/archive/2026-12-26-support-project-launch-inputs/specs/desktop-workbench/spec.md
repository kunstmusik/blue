## ADDED Requirements

### Requirement: Command-line project opening and compilation

The desktop SHALL resolve native caller-relative paths and absolute local file URIs, process positional inputs independently and keep launch permissions limited to one named project. It SHALL generate a whole-score disk CSD without starting the workbench when given a compile request, and SHALL never replace an existing output.

#### Scenario: Mixed positional inputs

- **WHEN** a caller names several local projects or CSDs and one cannot be opened
- **THEN** Blue identifies the failed input and opens the other files independently, with positional projects read-only and no automatic script execution

#### Scenario: Ambiguous authority

- **WHEN** a caller combines a script or media permission with multiple inputs or a recovery copy
- **THEN** Blue refuses the request before opening or compiling any file

#### Scenario: Generate a disk CSD

- **WHEN** the caller supplies --compile or -c with one .blue project and optionally --output or -o with an unused .csd destination
- **THEN** Blue writes the full disk CSD to that destination or the project's sibling .csd by default, using only explicit grants

#### Scenario: Output or generation failure

- **WHEN** the destination already exists, another process creates it before publication, or loading, generation or writing fails
- **THEN** Blue returns an error without overwriting a file or publishing incomplete CSD text

#### Scenario: A recovery copy or media directory changes identity

- **WHEN** a .blue alias resolves to a .blue~ copy or an audio grant path becomes a symlink to another directory
- **THEN** Blue rejects the disguised recovery project before applying grants and never rebinds media access to the new target

#### Scenario: Startup recovery and explicit backups

- **WHEN** the caller selects several backups
- **THEN** the Welcome owner completes startup recovery and cleanup before the explicit backup questions, continues after cancellation or invalid input, and ignores stale replies

### Requirement: Stable desktop package startup probe

The desktop SHALL support a dedicated noninteractive package probe that requires no display, profile, network or audio service.

#### Scenario: Staged or packaged startup

- **WHEN** the executable receives --blue-package-probe as its only argument
- **THEN** it writes exactly blue-package-probe-v1 followed by one newline to standard output and exits successfully before initializing application services or writing profile files
