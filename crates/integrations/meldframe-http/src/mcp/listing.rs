//! How a built-in tool is listed to a client.

use crate::adapter::{change_tool_listing, read_tool_listing};
use meldframe_mcp_defs::ToolDef;
use rmcp::model::Tool;

pub(super) fn tool_of(d: &ToolDef) -> Tool {
    let list = if d.tier == meldframe_module::RiskTier::Read {
        read_tool_listing
    } else {
        change_tool_listing
    };
    list(d.name, d.description, d.input_schema())
}
