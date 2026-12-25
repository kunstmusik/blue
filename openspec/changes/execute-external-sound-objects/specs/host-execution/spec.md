## ADDED Requirements

### Requirement: Disabled-by-default bounded external score command execution

The host SHALL refuse `External` commands by default (`EXTERNAL_DISABLED`) without creating temporary files or spawning processes, and when explicitly allowed SHALL execute them in a bounded, cancellable shell with exclusive temporary files and guaranteed cleanup.

#### Scenario: Disabled by default

- **WHEN** `Options.external` is `false`
- **THEN** execution fails with `EXTERNAL_DISABLED` and creates no temporary files or child processes

#### Scenario: Input and output substitution

- **WHEN** an allowed command uses implicit or explicit `$infile` and optional `$outfile`
- **THEN** the host creates exclusive `0o600` temporary files, writes the input text, backdates `$outfile` to detect untouched empty output, enforces the 1 MiB output limit, and deletes the temporary files on exit, error, cancellation, or timeout

#### Scenario: Timeout or cancellation

- **WHEN** a running command exceeds its timeout or the cancellation flag is set
- **THEN** the host terminates the child process group/tree, cleans up temporary files, and returns an error
