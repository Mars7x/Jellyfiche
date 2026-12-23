# kbvm 0.2.0: `Ok(counter)` fails to infer with log's key-values on

A draft for upstream. Not submitted: send it only once the user says so.

## Issue

**Title:** Build fails with "type annotations needed" in `xkb/diagnostic.rs` when `log`'s key-value features are on

kbvm 0.2.0 doesn't compile in a dependency graph where `log` has a `kv*`
feature enabled (here `kv_unstable_serde`, which GPUI enables):

```
error[E0282]: type annotations needed
    --> kbvm-0.2.0/src/xkb/diagnostic.rs:2166:21
     |
2166 |                     Ok(counter)
     |                     ^^ cannot infer type of the type parameter `E` declared on the enum `Result`
```

The closure `send` in `diagnostic.rs` returns `Ok(counter)` in one branch and
uses `?` on `fmt::Result` calls before it. Its error type is inferred only
from the `?` conversions, `From<fmt::Error> for E`. With log's key-values on,
`log::kv::Error` and `value_bag::Error` both implement `From<fmt::Error>`, so
`E` is no longer unique and inference fails. Nothing in kbvm changes; another
crate in the graph turning a feature on breaks it.

### Reproduce

```toml
[package]
name = "kbvm-repro"
version = "0.0.0"
edition = "2024"

[dependencies]
kbvm = "=0.2.0"
log = { version = "0.4", features = ["kv_unstable_serde"] }
```

```rust
fn main() { let _ = kbvm::xkb::Context::default(); }
```

`cargo build` fails as above (log 0.4.35, value-bag 1.14.1, rustc 1.100.0).
Without the `log` features it builds.

## Patch

```diff
--- a/src/xkb/diagnostic.rs
+++ b/src/xkb/diagnostic.rs
@@ -2163,7 +2163,7 @@
                             }
                         }
                     }
-                    Ok(counter)
+                    Ok::<usize, std::fmt::Error>(counter)
                 } else {
                     write!(f, "{}", s.as_bstr())?;
                     Ok(s.len())
```

Annotating the closure's return type
(`let mut send = |s: &[u8]| -> Result<usize, fmt::Error> { ... }`) works as
well, if upstream prefers it.

## State in Jellyfiche

Carried as `vendor/patches/kbvm-jellyfiche.patch` on the vendored 0.2.0. Drop it
once a fixed release is out.
