//! Model Context Protocol server: lets AI assistants (Claude, Cursor and other MCP clients)
//! read Clutch's state and control it, through the same paths as the UI and obs-websocket.
//!
//! The HTTP endpoint runs on its own threads ([`http`]); the app calls [`Mcp::tick`] from its
//! UI tick to answer queued tool calls through the [`Studio`] trait and the command bus.

pub mod http;
pub mod tools;

use crate::studio::Studio;

pub use http::PROTOCOL_VERSIONS;

/// The default port (obs-websocket uses 4455, the overlay server 4466).
pub const DEFAULT_PORT: u16 = 4477;

pub struct Mcp {
    server: http::Server,
}

impl Mcp {
    /// Starts the endpoint on 127.0.0.1:`port` (0 = any free port).
    pub fn start(port: u16, token: String) -> std::io::Result<Self> {
        Ok(Self {
            server: http::Server::start(port, token)?,
        })
    }

    pub fn port(&self) -> u16 {
        self.server.port()
    }

    /// Assistants that talked to Clutch in the last two minutes, by name.
    pub fn clients(&self) -> Vec<String> {
        self.server.clients()
    }

    /// Answers queued tool calls. `allow_outputs` is the user's "Allow going live and
    /// stopping outputs". Call often (every UI tick).
    pub fn tick(&mut self, studio: &mut dyn Studio, allow_outputs: bool) {
        let calls: Vec<_> = self.server.pending().collect();
        for call in calls {
            let result = tools::call(studio, &call.tool, &call.arguments, allow_outputs);
            if tools::changes_state(&call.tool) {
                match &result {
                    Ok(_) => {
                        tracing::info!(client = %call.client, tool = %call.tool, "AI assistant action")
                    }
                    Err(e) => {
                        tracing::info!(client = %call.client, tool = %call.tool, error = %e, "AI assistant action refused")
                    }
                }
            }
            let _ = call.reply.send(result);
        }
    }
}
