## Context

Electron has one stored setting, Read only or Read and write, in `packages/blue-app/src/renderer/components/settings/McpSettings.tsx`. A client with the token can then edit without another question. GPUI starts MCP from a saved setting and answers for the active project.

`expand-osc-and-mcp-controls` comes first and adds the remaining read tools.

## Decisions

### Permission

There are three permissions: Edit project, Control playback and Render to disk. All start as Ask. The token and the MCP setting alone never allow any of them.

The first tool call that needs one opens a prompt in the window of the active project. It names the client, the project and what the client wants, for example "Codex wants to edit My Song". The client's name is its own claim, so the prompt shows it as text and trusts nothing in it. The choices are:

- Don't Allow, which is the default and the Escape action.
- Allow Once, for this call only.
- Allow Until MCP Stops, for this permission, project and server run.

The client waits for the answer. No answer within 60 seconds, a stopped server, a closed or replaced project, or a client that disconnects counts as Don't Allow. Later calls that need the same permission wait behind the one prompt. After Don't Allow, the same permission is refused without a new prompt for 30 seconds, so a client cannot flood the user.

Nothing is saved. Stopping MCP, switching project or closing Blue withdraws every permission. The MCP settings show the permissions and can withdraw them, or allow them ahead of time for the current run.

This differs from Electron, where Read and write is a stored setting. The reason is that the user sees which client acts on which project.

### Edits

Tool names, input schemas, revision checks and results follow Electron. Each call is one typed operation in `ProjectHistory` with its own name in Undo. A call with an old revision is refused. A call that is invalid changes nothing. Edits while the project plays follow the same live rules as edits in the window and never stop playback. An open draft in an editor is not overwritten: the call is refused with the reason.

A permission to edit gives no permission to run anything. Text for scripts, commands and instruments is stored as data. It runs only when playback is started and only with the runtime permissions that the project already has. When a client adds or changes a script, the project's permission for that kind of script ends and Blue asks the user again (see `add-script-permission-prompt`).

### Playback

`transport_play` and `transport_stop` use the same commands as the toolbar. Play can run scripts of the project only as far as the user's own Play could. The answer reports what happened, including a refusal by an open prompt.

A client that may edit and play could place code in an instrument and play it. Csound code can write files and start commands. The prompt for the second permission says so when the first is already allowed, and the settings repeat it.

### Rendering to disk

`render_to_disk` follows Electron. The client gives a plain WAV file name. The file goes into the project's folder, or into a folder that the user picks in Blue. It is always a new file: an existing file is never replaced, and a name with a folder, a drive or a link out of the folder is refused. The render uses the normal Render to Disk job with its progress and Cancel. It needs its own permission, and scripts run only if the project already allows them. An unsaved project has no folder, so only a picked folder works.

## Electron UI reference

- Source: `packages/blue-app/src/renderer/components/settings/McpSettings.tsx`
- Revision: `fff17d9bf`
- Capture baseline: the MCP settings with read-only and read-and-write access, in the dark theme at 100% zoom. Electron has no permission prompt, so it is compared with the existing GPUI confirmation prompts for style.

## Testing

- Differential tests of schemas, results and errors for each tool against Electron.
- Permission tests: each choice, timeout, disconnect, server stop, project switch, queued calls, repeated refusals and a hostile client name.
- Render tests: existing name, path in the name, link in the project folder, cancel, project change during the render and an unsaved project.
- History tests: one undo step per call, stale revision, invalid input, open draft and edits during playback.
- Host tests: a missing or wrong token never opens a prompt.

## Constitution and license review

- Edits go through typed operations and `ProjectHistory`. XML stays canonical.
- No script, Java or external-command permission is given through MCP.
- Existing GPL and MIT project sources only. No dependency, asset or C++ source changes.
