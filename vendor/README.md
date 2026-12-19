# Vendored code

Nothing is vendored or patched here.

- **MP4 and QuickTime posters** are read by Aera's own reader
  (`crates/aera-core/src/mp4.rs`), which reads only the boxes a poster needs.
  It replaced the unmaintained `mp4` crate, which Aera had patched.
- **Skaera**, Aera's UI toolkit (started from GPUI 0.2.2), is the checkout
  beside Aera, `../skaera`. It's shared with Skiff and Luma. Skaera vendors
  blade-graphics, blade-util, blade-macros, kbvm and taffy in its own
  `vendor/`, each with a `PATCHES.md` of its changes. Skaera's
  `docs/fork-changes.md` lists what it changed from GPUI. Change any of them in
  Skaera, where their tests run.

`upstream/kbvm.md` is a drafted bug report for kbvm, the keyboard-layout
library, about the build fix Skaera carries. It hasn't been sent yet.
