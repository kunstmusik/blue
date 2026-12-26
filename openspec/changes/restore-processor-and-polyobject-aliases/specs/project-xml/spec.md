## ADDED Requirements

### Requirement: Reusable processor and PolyObject aliases

The typed loaders SHALL normalize documented processor aliases, named chains and historical PolyObject attributes without overwriting unequal authored forms.

#### Scenario: Named chains

- **WHEN** a legacy chain and its wrapped counterpart share a name
- **THEN** merge only equivalent canonical contents and reject same-form duplicates.

#### Scenario: PolyObject timing

- **WHEN** an attribute and a child disagree in value or authored time base
- **THEN** reject the candidate before publishing it.

#### Scenario: Direct historical TimeUnit

- **WHEN** a SoundObject contains a direct BeatTime, TimeValue or FrameValue through startTimeUnit, subjectiveDurationUnit or durationUnit
- **THEN** preserve its authored coordinate in the canonical position or duration. Refuse unsupported types, nested wrappers and unequal aliases.
