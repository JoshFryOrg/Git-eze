//! Git-eze's library: everything both programs share. `git-eze` (src/main.rs) is the windowed
//! app; `git-eze-cli` (src/bin/git-eze-cli.rs) is the command line. Both call the same typed
//! functions here, through the same `git::Runner`.

pub mod ai;
pub mod app;
pub mod avatar;
pub mod cli;
pub mod control;
pub mod forge;
pub mod git;
pub mod graph;
pub mod josh;
pub mod logging;
pub mod offload;
pub mod secret;
pub mod terminal;
#[cfg(test)]
pub mod test_server;
pub mod ui;
pub mod updates;
