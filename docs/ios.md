# Jellyfiche on iOS

The preview is for iOS 15 and later. In [iOS builds](https://github.com/Mars7x/Jellyfiche/actions/workflows/ios.yml), the **jellyfiche-ios** artifact contains an unsigned IPA. Sign it with an Apple development identity and a provisioning profile for your device before installing. **iphone-preview** contains screenshots from the simulator, including Browse in light and dark mode. Browse uses Skaera’s sidebar rows and muted folder symbols. Recognised folders such as Downloads, Minecraft and KDE Connect have distinct icons.

## Browsing

- Open **Browse → Jellyfiche** to see this app’s Documents folder. Files can also show this folder under On My iPhone. Private app settings stay outside it.
- **Browse** uses the same places list, row highlights and scrolling as the narrow Linux window. Favourites and Locations list destinations. Muted Downloads and Documents rows are suggestions. Tap **Choose folder** and select a folder with that name. The name check cannot verify which provider owns the folder.
- **Browse menu → Add Locations** opens the system folder picker. Select one or more available folders, such as Downloads or a shared app folder. One selection opens immediately. Multiple selections stay in Browse. Jellyfiche saves a bookmark for each folder across launches. Providers control which folders can be selected together. Sideloading does not grant access to the entire Files hierarchy or system Recently Deleted list. Use **Remove from Browse** in the menu to forget a folder without deleting it. If a provider revokes access, reconnect it and add the folder again.
- **Import Files** and **Import from Photos** in the menu copy selected items into the current folder, or into Jellyfiche from Browse. The Photos picker lets you choose individual photos and videos. Jellyfiche does not index the photo library.
- **Recent** remembers the last 80 distinct files opened or imported in Jellyfiche. Clearing Recent leaves the files alone. Search filters the current folder, recent files or locations by name.
- Swipe right to go back or left to go forward. The Recent and Browse tabs retain separate scroll positions. Tap Browse again from a folder to return to Locations.
- **Settings** controls list view, hidden files and file history. Disabling history stops new additions. **Clear Recent** removes the existing history. **About Jellyfiche** shows the version, release notes, credits and system details.
- Use **Sort by** in a folder to order files by name, date modified, size or type, or reverse the order.
- Use the menu for grid or list view, hidden items, refresh, favourites and new folders. Hold an item to copy, move, rename or delete it. After copying or choosing Move, open a destination and tap Paste or Move Here. Transfers never replace an existing item. Delete requires confirmation and only removes files or empty folders. There is no undo.

## Quick Look

Visible photos, videos and unlocked PDFs show thumbnails in folders and Recent. Videos have a play marker. The browser keeps its visible thumbnails while Quick Look is open so the picture can expand from its tile and return there on dismissal.

Tap a file from any location or Recent. Jellyfiche displays it in its own viewer. Swipe horizontally to change files, pinch to zoom a picture, or swipe down on the picture to close. Both builds compile [QuickView](../src/quick/mod.rs), including the pager, zoom, find, glass controls and playback gestures. The [iOS adapter](../packaging/ios/src/preview.rs) maps authorized locations and file commands to that view.

For a consistent read, the viewer works on a temporary copy obtained through the file coordinator. Opening a large video can require a download and enough free space for a copy. The shared PDF renderer runs on a background thread with a 64 MiB input limit and a 20,000 page limit on iOS. ImageIO decodes pictures and AVFoundation supplies audio and video frames. CSV and TSV use the same table reader as Linux. The interface stays inside Jellyfiche. Unsupported formats get an unavailable preview. Desktop archive browsing, editing, OCR, network mounts and Linux-specific codecs are outside this preview.

## Building

Check out [Skaera 0.3.11](https://github.com/Mars7x/Skaera/tree/39c4adb1b99bf3972230202b194a228da071dc2b) next to this checkout as `../skaera`. Use a Mac with Xcode and the Rust toolchain in this repository. From the Jellyfiche root run

```sh
export IPHONEOS_DEPLOYMENT_TARGET=15.0
target=aarch64-apple-ios
rustup target add "$target"
cargo build --manifest-path packaging/ios/Cargo.toml --target-dir target --locked --release --target "$target"
rustc --edition 2024 ../skaera/tools/ios-app/src/main.rs -o target/ios-app
target/ios-app "target/$target/release/jellyfiche-ios" packaging/ios/Info.plist out
```

For the Apple silicon simulator set `target=aarch64-apple-ios-sim` instead. The packager produces `out/Jellyfiche.app` for the simulator or `out/Jellyfiche.ipa` for a device.

The [workflow](../.github/workflows/ios.yml) seeds a disposable simulator container, checks creation, copying, collisions, moving, preview snapshots and deletion, and captures the UI. On Linux, run `cargo test --locked --manifest-path packaging/ios/Cargo.toml --lib` to check the location model and `cargo test --locked -p jellyfiche --features ui-tests` for the desktop UI. Verify permission prompts, provider revocation, Photos imports, large media and touch behaviour on a signed device before distribution.
