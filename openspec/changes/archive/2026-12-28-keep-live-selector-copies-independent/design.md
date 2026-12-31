## Context

Electron packages/blue-app/src/main/live-mixer-playback.integration.test.ts around lines 2834–3064 checks file and numeric controls on a retained owner. Phase 309b qualifies a single controlled comparison. The existing numeric paths already separate stable keys from physical installation tokens.

## Decisions

Use ordered key and label pairs for desktop comparisons. Match by key when comparing installations across a move. Each verified processor has one private numeric and one private string port. Duplicate allocates a new owner and initializes both ports. Moving a surviving owner retains its token. Validate the whole batch against the same generation before staging. Keep cancellation and uncertain reply rules. A gate-only update retains prior controls.

Bound admission to two enabled instances of the qualified comparison on the ordinary stereo Score path. Allow the existing Master Pre site and the eligible Source Pre and Master Post sites. Keep Master last. Mixed processor families, bypass, live startup control of saved selectors, arbitrary strings, media reading and shared launchers are outside this qualification.

## Risks and verification

Check both values on both owners, independent history and removal. A second identical program overwrites the left channel. Change the earlier instance first, check the later one is unchanged, then reverse their order to hear the earlier change. Verify both lanes with a held note. Validate stale and failed writes before relying on the result. Roll back by limiting eligibility to one owner, retaining authored XML.

## UI scope

No visible change. Existing Mixer actions initiate the edits. Queue checks do not establish native pointer or hardware behavior.

## Constitution and license review

Original Rust code in existing license scopes using the existing controlled selector fixture. No additional material, runtime, OS service or permission. The comparison never opens either label.
