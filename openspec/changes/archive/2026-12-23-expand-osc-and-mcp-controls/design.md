## Context

GPUI starts OSC and MCP for one selected editable project. MCP listens on the loopback address with a access token, Host and Origin checks and request limits. Electron's read tools are in `packages/blue-app/src/main/mcp-tools.ts` and its resources in `packages/blue-app/src/main/mcp-resources.ts`.

## Decisions

### OSC setting

The application setting "Enable OSC" is off by default. Turning it on starts the server at once and at each application start. Turning it off closes the socket. While it is on, the socket listens on `0.0.0.0`, as in Electron, so other computers on the network can send messages. OSC has no password. The settings say that any device on the network can start and stop playback, and show the port. As in Electron, a busy port makes OSC try the next higher ports. The settings then show the port in use and say that senders must use it. When no port can be opened, the settings show an error. Neither case blocks the start of the application.

OSC accepts only its seven existing transport and Blue Live messages. It cannot read a project. Rewind and the marker messages move the saved start position, like the transport buttons, so they mark the project as changed. Each is one undo step, as with the buttons, because the history cannot merge steps. A device on the network can therefore add many steps, which the settings warn about. As with the buttons, Play, Rewind and the marker messages first commit an unfinished edit of the user, such as a typed marker name. A message cannot carry any project data. Messages act on the project that is active when they arrive and do nothing when there is none. The existing packet, queue and rate limits stay, because senders are no longer only local. A Blue Live message gives no script permission.

### MCP setting

"Enable MCP" works like the OSC setting: off by default, applied at once, saved, and started with the application while it is on. The owner approved this on 2026-12-23. The socket stays on the loopback address. Access from other computers was approved for OSC only, because MCP can read and, with permission, change projects.

The server no longer belongs to one selected project. As in Electron, each request reads the project that is active when it arrives, and is refused when there is none. No read tool names a document or revision. A generated CSD is refused when the project changed while it was made. A failed start is shown in the settings and never blocks the application.

### Access key

The owner approved on 2026-12-23 that the access key is saved, so that configured clients keep working after a restart. As in Electron (`packages/blue-app/src/main/mcp-credential.ts`), the key is 32 random bytes in the operating system's credential store and never in the settings file, a project or a log. GPUI's own `write_credentials`, `read_credentials` and `delete_credentials` reach that store on macOS, Linux and Windows, so no dependency is added.

- Without a credential store the key lasts for the session only, and the settings say so. It is never written to a plain file.
- When the settings were lost and the store cannot be read, a session key is used, the stored key is left alone, and the settings offer Retry.
- A saved key that is locked or unreadable is not silently replaced. MCP stays stopped, and the settings offer Retry and Rotate.
- Rotate ends the old key and closes its sessions before it creates the new one. A replacement that cannot be saved is reported, and the old key stays refused.
- Reading the store runs off the UI thread and never blocks the start of the application. The store is not read while MCP is off.

### Ports

Preferred ports are application settings, not project data. The settings file holds the port and the setting, never the token. When the MCP port is taken, the next free port is used within a bounded range and the settings show the port in use. A client that is still set up for the preferred port then sends its key to the program that holds that port. The settings warn about this and advise rotating the key and copying the configuration again. Electron has the same exposure without the warning. Applying a port to a running server takes exactly that port or keeps the current one and says that it is busy. An invalid or privileged saved port falls back to the default.

### Read tools

Tool names, input schemas and results match Electron. All data comes from the committed document of the active project. Each request names nothing outside that project, and a closed or replaced project refuses it.

`generate_csd` uses the portable compiler without any script, Java, file or external-command host. A project that needs one gets an error that names the reason. It never starts a runtime, reads media or changes the playing pass. A project whose CSD needs an audio file is refused, while Electron accepts some of these projects. The error says so. It runs off the UI thread with an output limit.

### Resources

Resources return the same data as the tools plus engine status. Console text is left out of engine status, because it can contain local paths and script output. This differs from Electron and is documented.

### Client configuration

Copy produces Electron's configuration text for each client with the current address and token. It is copied only by a user action, and the settings say that it contains a credential valid until the user rotates it. GPUI does not write any client's configuration file.

## Electron UI reference

- Source: `packages/blue-app/src/renderer/components/settings/McpSettings.tsx`
- Revision: `fff17d9bf`
- Capture baseline: MCP and OSC settings while off and while listening on a fallback port, in the dark theme at 100% zoom.

## Testing

- Differential tests of tool schemas and results for one fixture project.
- Host tests: missing or wrong token, foreign Host and Origin, oversized body, port fallback, unknown resource, project replaced during a request.
- A project with scripts, Java objects and external commands makes `generate_csd` fail without any host call.
- Settings tests: persistence, invalid ports and no token in the settings file.
- Access key tests: kept after a restart, no credential store, locked store, a failed save, and rotation that refuses the old key. Tests use a fake store and never the user's own.
- MCP tests: off by default, start with the application, no open project, two open projects and a switch between them.
- OSC tests: off by default, start with the application, a busy port at start, turning it off, a sender on another interface, a flood of packets and messages without an open project.

## Constitution and license review

- No MCP request in this change can edit a project, start playback or run a script. OSC messages can control playback and the saved start position, and cannot give a script permission.
- MCP listens on the loopback address and runs only while the user's setting is on. OSC listens on the network only while the user's setting is on, as the owner approved on 2026-12-23.
- Existing GPL and MIT project sources only. No dependency, asset or C++ source changes.
