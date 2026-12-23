## Why

The GPUI File Manager can preview files but cannot place them in a project. In Electron, an audio file can be dragged onto a Track or a Clips bin, and a library instrument can be assigned to a Track. GPUI has none of these.

## What Changes

- Drop one audio file from the File Manager or the operating system on a Track layer or a Clips bin.
- Assign a library instrument to a Track by drag and drop and from the library.
- Beyond Electron: drop an instrument, UDO, sound object or effect file on Orchestra, UDO lists, Score or Mixer, and open a dropped `.blue` file in a new window.

Audio stays limited to the formats and folders that GPUI already accepts.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `desktop-workbench`: Drop targets and their feedback.
- `project-editing`: Assigning a library instrument to a Track.

## Impact

- `apps/blue-gpui/src/workbench/{file_manager,timeline,clips,orchestra,mixer,opcodes}*`, `library_transfer.rs`
- `rust/crates/blue-data/src/project` for one typed Track instrument operation
- No C++, XML or dependency change and no new permission.
