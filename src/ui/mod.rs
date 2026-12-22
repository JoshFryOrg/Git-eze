//! Drawing: the windows, their tabs and panels. State lives in `crate::app`; git work in
//! `crate::git`.

#[macro_use]
pub mod keymap;
pub mod app_icons;
pub mod app_state;
pub mod autoscroll;
#[cfg(test)]
mod background_work;
pub mod button;
pub mod contrast;
pub mod cursor_scan;
pub mod edges;
pub mod graph_view;
pub mod icons;
pub mod labels;
pub mod layout;
pub mod markdown;
pub mod menus;
pub mod modal;
pub mod pattern;
pub mod remote;
pub mod scan;
pub mod settings_index;
pub mod shell;
pub mod size;
pub mod status;
pub mod strings;
pub mod tab;
mod tab_ghost;
mod terminal;
#[cfg(test)]
pub(crate) mod test_harness;
pub mod toolbar;
pub mod unusual;
pub mod zoom;
