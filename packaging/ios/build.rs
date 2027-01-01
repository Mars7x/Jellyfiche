fn main() {
    println!("cargo:rerun-if-changed=src/decoder.m");
    if cfg!(target_os = "macos") && std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("ios") {
        cc::Build::new()
            .file("src/decoder.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("decoder");
        for framework in [
            "AVFoundation",
            "CoreMedia",
            "CoreVideo",
            "CoreImage",
            "ImageIO",
            "PDFKit",
            "UIKit",
        ] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
    }
}
