## MODIFIED Requirements

### Requirement: OSC from other computers

When enabled the host SHALL listen on all IPv4 interfaces for OSC transport and Blue Live commands. It MUST NOT expose project data or arbitrary editing. Rewind and marker commands MAY change the saved range, including clearing its end, or seek a shared performance without changing the range. Blue SHALL validate each datagram before dispatching the first matching prefix of each message in bundle order.

#### Scenario: Message from another computer

- **WHEN** another computer sends `/score/play` for an eligible active project
- **THEN** Blue requests Play under the unattended transport checks, which may join a shared session or replace a nonshared run

#### Scenario: Unavailable or unauthorized playback

- **WHEN** playback is unavailable or would need an additional script grant
- **THEN** the request cannot grant permission, run the unauthorized script or present interactive engine recovery

#### Scenario: Unknown or oversized message

- **WHEN** a sender floods the port or sends malformed packets
- **THEN** Blue drops malformed or oversized packets and polls valid bursts within the receive budget

#### Scenario: Prefix routing

- **WHEN** a valid OSC message arrives
- **THEN** Blue uses the first case-sensitive matching address prefix in this order — `/score/play`, `/score/stop`, `/score/rewind`, `/score/markerNext`, `/score/markerPrevious`, `/blueLive/onOff`, `/blueLive/allNotesOff`
- **AND** the supported arguments (`i`, `f`, `m`, `s`, `b`, `T`, `F`, `N`) are validated then ignored, unmatched addresses issue no command and trailing address text does not prevent a prefix match

#### Scenario: Ordered nested bundles

- **WHEN** a datagram contains an OSC bundle
- **THEN** Blue validates the entire datagram before accepting commands, visits nested messages in packet order and ignores timetags
- **AND** it rejects a malformed member or a datagram exceeding 16 KiB, eight bundle levels or 64 packets including the outer packet and nested bundles
