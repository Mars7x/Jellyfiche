//! Filesystem services shared by Jellyfiche frontends.
//!
//! Listing publishes batches and supports cancellation. Search and watching
//! return channels that a frontend can integrate into its event loop.
//! Filenames retain their native bytes.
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
pub mod archive;
pub mod archive_input;
pub mod batch_rename;
pub mod dirs;
pub mod drag_motion;
pub mod edited;
pub mod extract;
pub mod folder_preview;
pub mod folder_watch;
pub mod formerly;
pub mod inside;
pub mod item_press;
pub mod leftovers;
pub mod linux;
pub mod media;
pub mod operations;
pub mod outside;
mod pdf_render;
pub mod pdf;
pub mod pdf_links;
pub mod pdf_text;
pub mod preferences;
pub mod progress;
pub mod properties;
pub mod reading;
pub mod recent;
mod scan;
pub mod search;
pub mod settle;
pub mod sheets;
pub mod solid;
pub mod sorting;
pub mod trash;
pub mod undo;
pub mod usual;
pub mod volumes;
pub mod watch;
pub mod words;
mod xml;
mod embedded;
mod exe_icon;
mod lz4;
mod md5;
mod mp4;
mod poster;
mod poster_av1;
mod poster_choice;
mod poster_color;
mod poster_mov;
mod poster_ts;
mod raw_preview;
mod svg_preview;
mod thumbnail_cache;
pub use thumbnail_cache::drop_strips;
