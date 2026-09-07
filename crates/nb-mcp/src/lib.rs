//! `notebrowse-mcp` internals.
//!
//! Exposed as a library so the conformance tests can drive a real server over
//! an in-process pipe, with a real MCP client on the other end, rather than
//! asserting on the handler's return values directly. A test that never goes
//! through the protocol cannot catch a schema the client refuses to parse.

pub mod audit;
pub mod policy;
pub mod schemas;
pub mod server;
pub mod vault;
