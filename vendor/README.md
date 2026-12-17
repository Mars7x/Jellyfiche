# Vendored code

Nothing is vendored or patched here. MP4 and QuickTime posters read the
movie with Aera's own reader (`crates/aera-core/src/mp4.rs`), only the boxes a
poster needs, where the unmaintained `mp4` crate was patched before.

## Skaera, blade-graphics and kbvm

These aren't vendored here: Skaera (started from GPUI 0.2.2) is the checkout beside
Aera, `../skaera`, shared with Skiff and Luma, with blade-graphics 0.7.0 and kbvm 0.2.0
in its own `vendor/`. Its history keeps one commit per change over the pristine
releases, and its README lists them; change them there, where their tests run.

`upstream/kbvm.md` is the drafted upstream report for Skaera's kbvm fix, not yet
sent.
