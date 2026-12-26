## ADDED Requirements

### Requirement: BlueX7 keyboard voice bank selection

The BlueX7 bank chooser SHALL reveal keyboard focus and import only the confirmed slot into the original target.

#### Scenario: Choose an offscreen voice

- **WHEN** keyboard navigation moves to the end of the bank and confirms
- **THEN** the last voice is visible and its import can be undone

#### Scenario: Cancel or close

- **WHEN** the user cancels selection or closes the requesting frame before a reply
- **THEN** no voice is applied
