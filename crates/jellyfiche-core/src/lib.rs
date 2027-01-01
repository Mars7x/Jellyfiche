//! Filesystem services shared by Jellyfiche frontends.
//!
//! iOS shares the catalog, navigation and file types. Listing publishes batches and
//! supports cancellation. Search and watching return channels that a frontend
//! can integrate into its event loop. Filenames retain their native bytes.
//! File operations and archive jobs expose conflict choices, progress, and undo
//! types independently of how a frontend presents them.

mod archive_names;
pub mod catalog;
pub mod file_types;
pub mod find;
pub mod names;
pub mod navigation;
pub mod selection;
pub mod type_accents;
pub mod values;

// Services that depend on the Linux desktop or its preview workers.
#[cfg(not(target_os = "ios"))]
pub mod archive;
#[cfg(not(target_os = "ios"))]
pub mod archive_input;
#[cfg(not(target_os = "ios"))]
pub mod batch_rename;
#[cfg(not(target_os = "ios"))]
pub mod dirs;
#[cfg(not(target_os = "ios"))]
pub mod drag_motion;
#[cfg(not(target_os = "ios"))]
pub mod edited;
#[cfg(not(target_os = "ios"))]
pub mod extract;
#[cfg(not(target_os = "ios"))]
pub mod folder_preview;
#[cfg(not(target_os = "ios"))]
pub mod folder_watch;
#[cfg(not(target_os = "ios"))]
pub mod formerly;
#[cfg(not(target_os = "ios"))]
pub mod inside;
#[cfg(not(target_os = "ios"))]
pub mod item_press;
#[cfg(not(target_os = "ios"))]
pub mod leftovers;
#[cfg(not(target_os = "ios"))]
pub mod linux;
#[cfg(not(target_os = "ios"))]
pub mod media;
#[cfg(not(target_os = "ios"))]
pub mod operations;
#[cfg(not(target_os = "ios"))]
pub mod outside;
mod pdf_render;
#[cfg(all(test, not(target_os = "ios")))]
mod pdf_ios;
#[cfg(not(target_os = "ios"))]
pub mod pdf;
#[cfg(target_os = "ios")]
#[path = "pdf_ios.rs"]
pub mod pdf;
pub mod pdf_links;
pub mod pdf_text;
#[cfg(not(target_os = "ios"))]
pub mod preferences;
#[cfg(not(target_os = "ios"))]
pub mod progress;
#[cfg(not(target_os = "ios"))]
pub mod properties;
#[cfg(not(target_os = "ios"))]
pub mod reading;
#[cfg(not(target_os = "ios"))]
pub mod recent;
#[cfg(not(target_os = "ios"))]
mod scan;
#[cfg(not(target_os = "ios"))]
pub mod search;
#[cfg(not(target_os = "ios"))]
pub mod settle;
#[cfg(not(target_os = "ios"))]
pub mod sheets;
#[cfg(not(target_os = "ios"))]
pub mod solid;
#[cfg(not(target_os = "ios"))]
pub mod sorting;
#[cfg(not(target_os = "ios"))]
pub mod trash;
#[cfg(not(target_os = "ios"))]
pub mod undo;
#[cfg(not(target_os = "ios"))]
pub mod usual;
#[cfg(not(target_os = "ios"))]
pub mod volumes;
#[cfg(not(target_os = "ios"))]
pub mod watch;
#[cfg(not(target_os = "ios"))]
pub mod words;
#[cfg(not(target_os = "ios"))]
mod xml;
#[cfg(not(target_os = "ios"))]
mod embedded;
#[cfg(not(target_os = "ios"))]
mod exe_icon;
#[cfg(not(target_os = "ios"))]
mod lz4;
#[cfg(not(target_os = "ios"))]
mod md5;
#[cfg(not(target_os = "ios"))]
mod mp4;
#[cfg(not(target_os = "ios"))]
mod poster;
#[cfg(not(target_os = "ios"))]
mod poster_av1;
#[cfg(not(target_os = "ios"))]
mod poster_choice;
#[cfg(not(target_os = "ios"))]
mod poster_color;
#[cfg(not(target_os = "ios"))]
mod poster_mov;
#[cfg(not(target_os = "ios"))]
mod poster_ts;
#[cfg(not(target_os = "ios"))]
mod raw_preview;
#[cfg(not(target_os = "ios"))]
mod svg_preview;
#[cfg(not(target_os = "ios"))]
mod thumbnail_cache;
#[cfg(not(target_os = "ios"))]
pub use thumbnail_cache::drop_strips;
