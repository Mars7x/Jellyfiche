//! Video for Quick look, in Rust from the file to the frame.
//!
//! - [`source`] reads a file: its tracks, and its packets from any keyframe.
//! - [`chip`] has the computer's video chip decode them, through the kernel.
//!   A frame stays in the memory the chip wrote it to; what's handed on is
//!   its DMA-BUF.
//! - [`soft`] decodes with the processor what the chip can't.
//! - [`player`] puts them together: what shows when, and exact seeking.
//! - `reel` has the frames round a finger on the seek bar, going either way.
//! - [`strip`] makes the small pictures along a seek bar.
//! - [`subtitles`] reads what's said, in the video or beside it.
//! - [`trim`] saves a part of a video, or one turned, as it is.
//! - [`sound`] decodes and plays what's heard, and says what's heard now.
mod avi;
pub mod chip;
pub mod decode;
mod flv;
mod matroska;
mod mp4;
mod own;
pub mod player;
mod pulse;
pub mod reel;
pub mod soft;
pub mod sound;
pub mod source;
mod spread;
mod stream;
mod stretch;
pub mod strip;
pub mod subtitles;
pub mod trim;

/// A time in a video, in nanoseconds from its start.
pub type Time = i64;
