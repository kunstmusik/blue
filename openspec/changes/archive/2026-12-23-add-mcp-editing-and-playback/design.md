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

Tool names, input schemas, revision checks and results follow Electron. Each call is one typed operation in `ProjectHistory` with its own name in Undo. A call with an old revision is refused. A call that is invalid changes nothing. Tool edits are heard live where the running pass can take them, otherwise at the next Play, which the result says; they never stop playback. An edit made while a pass is being prepared lets that pass start. Instrument code that a sounding pass can be seen not to take is not sent to it. Code that is sent can still be refused by the engine, so the result always says that it may be heard only on the next Play. An open draft in an editor is not overwritten: the call is refused with the reason.

A permission to edit gives no permission to run anything. Text for scripts, commands and instruments is stored as data. It runs only when playback is started and only with the runtime permissions that the project already has. When a client adds or changes a script, the project's permission for that kind of script ends and Blue asks the user again (see `add-script-permission-prompt`).

### Playback

`transport_play` and `transport_stop` use the same commands as the toolbar. Play can run scripts of the project only as far as the user's own Play could. The answer reports what happened, including a refusal by an open prompt.

An edit can contain Csound code, which can write files and start commands, and which may be compiled into a sounding pass at once. The edit prompt always says so in one sentence. The playback and render prompts warn when editing is allowed, or when any client has edited the project in this server run, including through Allow Once or a permission that was later withdrawn. The settings repeat the warning.

Withdrawing the permission, stopping MCP, another project becoming active or the client leaving cancels a tool's Play that is still preparing and a tool's render before it publishes its file. It also cancels a Score join into a Clips run while the join is still queued in Blue. Once the engine has the join it cannot be cancelled, and the answer says what the engine did.

A Score that is already sounding, including a loop, continues after the permission is withdrawn, and the user ends it with Stop. Electron differs: it refuses further automatic loop restarts.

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
