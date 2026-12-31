## MODIFIED Requirements

### Requirement: Shared runtime meter generation

Shared runtime-score generation SHALL accept an explicit metering request. Profiles that accept an enabled mixer SHALL then emit the same `bm_meter_rms_*` and `bm_meter_peak_*` taps and binding map as ordinary realtime generation for the same project snapshot.

#### Scenario: Request meters for shared generation

- **WHEN** a caller requests metering for qualified Scheduled, live-only or TrackMedia generation of a project with an enabled mixer
- **THEN** the startup declares the meter channels, each strip taps its own gated output, the binding map equals the ordinary map and the dependency signature differs from the unmetered startup

#### Scenario: No request or no mixer

- **WHEN** no metering is requested or the mixer is disabled
- **THEN** no meter taps or binding map are produced and the unmetered output is byte-identical to the previous result

#### Scenario: Metering decision is shared with the ordinary plan

- **WHEN** a shared candidate and the ordinary plan are prepared from one snapshot
- **THEN** both use the same metering decision, so a metered startup never matches an unmetered one

#### Scenario: Profiles without mixer support

- **WHEN** a caller requests metering for Stock, plain shared or Clips generation of a project with an enabled mixer
- **THEN** generation refuses the project with the same error as without metering
