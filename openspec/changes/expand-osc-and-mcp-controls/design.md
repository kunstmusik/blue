## Context

GPUI starts OSC and MCP for one selected editable project. MCP listens on the loopback address with a session token, Host and Origin checks and request limits. Electron's read tools are in `packages/blue-app/src/main/mcp-tools.ts` and its resources in `packages/blue-app/src/main/mcp-resources.ts`.

## Decisions

### Ports

Preferred ports are application settings, not project data. Only the port is saved, never the token or the running state. When the MCP port is taken, the next free port is used within a bounded range and the settings show the port in use. An invalid or privileged saved port falls back to the default.

### Read tools

Tool names, input schemas and results match Electron. All data comes from the committed document of the selected project. Each request names nothing outside that project, and a stopped or replaced project refuses it.

`generate_csd` uses the portable compiler without any script, Java, file or external-command host. A project that needs one gets an error that names the reason. It never starts a runtime, reads media or changes the playing pass. It runs off the UI thread with an output limit.

### Resources

Resources return the same data as the tools plus engine status. Console text is left out of engine status, because it can contain local paths and script output. This differs from Electron and is documented.

### Client configuration

Copy produces Electron's configuration text for each client with the current address and token. It is copied only by a user action, and the settings say that it contains a credential valid until the server stops. GPUI does not write any client's configuration file.

## Electron UI reference

- Source: `packages/blue-app/src/renderer/components/settings/McpSettings.tsx`
- Revision: `fff17d9bf`
- Capture baseline: MCP and OSC settings while disabled and while listening on a fallback port, in the dark theme at 100% zoom.

## Testing

- Differential tests of tool schemas and results for one fixture project.
- Host tests: missing or wrong token, foreign Host and Origin, oversized body, port fallback, unknown resource, project replaced during a request.
- A project with scripts, Java objects and external commands makes `generate_csd` fail without any host call.
- Settings tests: persistence, invalid ports and no stored token.

## Constitution and license review

- No command in this change can edit a project, start playback or run a script.
- Listening stays on the loopback address and starts only by a user action.
- Existing GPL and MIT project sources only. No dependency, asset or C++ source changes.
