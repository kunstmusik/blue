## ADDED Requirements

### Requirement: Resume batch automation on the first processing block after reclamation

With one performer and a serialized publisher, the native automation store SHALL support first-block evaluation of an acknowledged batch after normal retirement reclamation resumes, including a binding generation change.

#### Scenario: A prepared control becomes resolvable under retirement pressure

- **GIVEN** retirement pressure has deferred a snapshot and an automation target could not resolve in the previous generation
- **WHEN** ordinary reclamation resumes, the store accepts a final batch and the processor binding generation advances
- **THEN** the next process call uses the new binding and the current elapsed-time value without a separate manual reclamation call
