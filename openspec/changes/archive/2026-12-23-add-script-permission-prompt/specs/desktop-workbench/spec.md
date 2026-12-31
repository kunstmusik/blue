## ADDED Requirements

### Requirement: Script permission prompt

Blue SHALL ask before a user action first runs a project's scripts, say what they can do, and offer Don't Allow, Allow Once and Always Allow for This Project.

#### Scenario: Play a project with scripts

- **WHEN** a user presses Play in a project with a Python object that was not allowed
- **THEN** Blue asks, and after Allow Once the project plays without another action

#### Scenario: A clip alone has scripts

- **WHEN** a user presses Play and only a clip needs a script that was not allowed
- **THEN** the Score plays without a prompt, and launching the clip when nothing is playing asks

#### Scenario: Project Audio without scripts

- **WHEN** a user turns on Project Audio and chooses Don't Allow, or OSC turns it on
- **THEN** it starts with input, and the scripts do not run

#### Scenario: Launch a clip that Project Audio left out

- **WHEN** Project Audio runs without clips for want of a permission or the Java helper and a user launches a clip
- **THEN** a message gives that reason and says to turn Project Audio off and on, no prompt opens and the input keeps running

#### Scenario: Don't Allow

- **WHEN** the user chooses Don't Allow or presses Escape
- **THEN** nothing runs, a message names the script and the next Play asks again

#### Scenario: Playback continues

- **WHEN** the prompt opens while the project plays
- **THEN** playback continues whatever the answer is

### Requirement: Remembered script permission

Blue SHALL remember Always Allow only for the same project file with the same scripts and let the user withdraw it.

#### Scenario: Reopen the project

- **WHEN** a user reopens an always-allowed project whose scripts did not change outside Blue
- **THEN** its scripts run without a prompt

#### Scenario: Scripts changed outside Blue

- **WHEN** another program changed the project's scripts
- **THEN** Blue asks again and says that the scripts changed

#### Scenario: Copied project

- **WHEN** a user opens a copy or saves the project under another name
- **THEN** the new file has no permission

#### Scenario: Withdraw

- **WHEN** a user removes the project in the settings
- **THEN** the next action that needs a script asks again
