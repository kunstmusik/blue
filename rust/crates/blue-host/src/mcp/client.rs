//! Electron's client configuration text.
//! Mirrors packages/blue-app/src/main/mcp-client-config.ts.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Client {
    Cursor,
    VsCode,
    Codex,
    OpenCode,
    Antigravity,
}

impl Client {
    pub const ALL: [Self; 5] = [
        Self::Cursor,
        Self::VsCode,
        Self::Codex,
        Self::OpenCode,
        Self::Antigravity,
    ];

    /// Electron's name for this client.
    pub fn id(self) -> &'static str {
        match self {
            Self::Cursor => "cursor",
            Self::VsCode => "vscode",
            Self::Codex => "codex",
            Self::OpenCode => "opencode",
            Self::Antigravity => "antigravity",
        }
    }

    /// The text for the server on `port`. The key is hexadecimal and the
    /// address is fixed, so neither needs escaping.
    pub fn config(self, port: u16, key: &str) -> String {
        let url = format!("http://127.0.0.1:{port}/mcp");
        match self {
            Self::Cursor => format!(
                r#"{{
  "mcpServers": {{
    "blue": {{
      "url": "{url}",
      "headers": {{
        "Authorization": "Bearer {key}"
      }}
    }}
  }}
}}"#
            ),
            Self::VsCode => format!(
                r#"{{
  "inputs": [
    {{
      "type": "promptString",
      "id": "blue-mcp-token",
      "description": "Blue local MCP bearer token",
      "password": true
    }}
  ],
  "servers": {{
    "blue": {{
      "type": "http",
      "url": "{url}",
      "headers": {{
        "Authorization": "Bearer ${{input:blue-mcp-token}}"
      }}
    }}
  }}
}}"#
            ),
            Self::Codex => format!(
                "[mcp_servers.blue]\nurl = \"{url}\"\nbearer_token_env_var = \"BLUE_MCP_TOKEN\"\n"
            ),
            Self::OpenCode => format!(
                r#"{{
  "mcp": {{
    "servers": {{
      "blue": {{
        "type": "remote",
        "url": "{url}",
        "oauth": false,
        "headers": {{
          "Authorization": "Bearer {key}"
        }}
      }}
    }}
  }}
}}"#
            ),
            Self::Antigravity => format!(
                r#"{{
  "mcpServers": {{
    "blue": {{
      "serverUrl": "{url}",
      "headers": {{
        "Authorization": "Bearer {key}"
      }}
    }}
  }}
}}"#
            ),
        }
    }
}
