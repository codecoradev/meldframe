//! The agent tool of the export: its name, its text and the module that registers it.

use meldframe_module::{Module, Registrar, RiskTier};

/// The tool text an agent reads (English, part of the contract; `docs/mcp-tools.json` lists it).
pub const DESCRIPTION: &str = "Export a frame of a file, and everything inside it, as a whole HTML document with the styles of a design that matches the canvas. Pass file and frame (the id of a frame; a top-level frame sits at its own x and y, a frame inside another at the origin). format is css (the default: one rule per node in an inline stylesheet) or tailwind (Tailwind v4 utilities on each element; the css in the result is the input of the Tailwind compiler, and the html links it as meldframe.css). Variables the frame uses become CSS variables (--collection-name) on :root, one rule per extra mode, and a bound fill, radius or opacity is var(--...); pass modes, an object of collection id to mode id, to export a mode other than the default (the result says it in the html attributes). The result lists under report what the export could not carry: unsupported (a shader is approximated by a gradient, a border or image on text is dropped, a border on a frame that clips is clipped) and warnings (layout findings, bindings that do not resolve, text a browser breaks differently), and the ids of the images the html refers to under assets (the files are not included; the font is inter.woff2 next to the document). Text sizes come from the server's stub measurer, not the browser's (half an em per character, no weight), so text boxes are only as exact as that. Every text has its line-height from the stub, with or without a warning; a text whose box the stub decides (a hug width, pinned as min-width, or a hug height) is also named in one text_size_estimated warning of the result. Its absence does not make any line-height exact, and the sizes may be far from the canvas and the Export dialog, which measure with the real font: do not hand them on as exact. A frame whose export is over the size limit is refused as E_EXPORT_TOO_LARGE: export a smaller frame; a node that is not in the file is E_NODE_NOT_FOUND and one that is not a frame E_NOT_A_FRAME. Changes nothing.";

/// The name of the agent tool.
pub const TOOL: &str = "export_frame";

/// The export module. It registers one Read-tier agent tool: an export changes nothing.
#[derive(Debug, Clone, Copy)]
pub struct ExportModule;

impl Module for ExportModule {
    fn name(&self) -> &'static str {
        "export"
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.agent_tool(TOOL, DESCRIPTION, RiskTier::Read);
    }
}
