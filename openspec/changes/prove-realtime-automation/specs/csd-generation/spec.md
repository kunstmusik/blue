## ADDED Requirements

### Requirement: Prepare elapsed-time automation for ordinary playback

For a supported ordinary playback pass the compiler SHALL provide the unique owner, channel, exact canonical resolution, effective initial value and ordered curve in elapsed seconds. The existing numeric projection and file-generation profiles MUST remain compatible.

#### Scenario: Start inside a line

- **WHEN** a pass starts midway through a curve with a tempo change and an endpoint beyond the render window
- **THEN** the initial value agrees with evaluation at that beat, subsequent times use the same effective clock as the played Score, and the endpoint still determines interpolation inside the window
- **AND** equal-time transitions keep their reference order and another pass starts with a fresh origin

#### Scenario: A seeded or already finished line

- **WHEN** fewer than two authored or projected points remain for this pass
- **THEN** preparation initializes the effective value without installing a running curve, and authored automation still protects the parameter against competing edits

#### Scenario: Preserve exact quantization

- **WHEN** resolutions with significant trailing zeroes, integer steps and continuous values are prepared for the same supported controls on native and WASM
- **THEN** the exact decimal semantics agree with the reference without changing existing numeric consumers
- **AND** an unsupported clock, duplicate channel, nonfinite point or unrepresentable decimal prevents a partial plan
