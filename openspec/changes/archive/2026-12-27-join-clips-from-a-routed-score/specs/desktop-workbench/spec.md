## ADDED Requirements

### Requirement: Launch Clips from a routed Score

Blue SHALL let a qualified Score-first project use a shared routed graph when the same Mixer and controls can be served throughout Score and Clips playback. Unsupported plans SHALL retain ordinary playback before publication, with no repeated project execution or double performer.

#### Scenario: Join a Clip

- **WHEN** a qualifying Score starts and a Clip joins after a live Send edit
- **THEN** the Clip and the remaining Score use the confirmed graph, and returning to Score preserves the transport clock

#### Scenario: Unsafe admission

- **WHEN** shared routing cannot preserve the exact fallback, writer, permissions or source order
- **THEN** the original playback path stays available and no second performance begins after an uncertain result

#### Scenario: Preserve the original Score

- **WHEN** the launcher would change Score coordinates, substitute a different Score duration into Global Score or exceed a negotiated limit during local encoding
- **THEN** playback uses the ordinary prepared Score and its Mixer, with an explanation
- **AND** an uncertain response after publication cannot launch another performance
