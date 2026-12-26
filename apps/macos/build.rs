fn main() {
    #[cfg(target_os = "macos")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=native");
        cc::Build::new()
            .file("native/video.m")
            .file("native/metal.m")
            .file("native/visibility.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("mote_video");
        for name in [
            "VideoToolbox",
            "CoreMedia",
            "CoreVideo",
            "MetalKit",
            "Metal",
            "AppKit",
            "QuartzCore",
        ] {
            println!("cargo:rustc-link-lib=framework={name}");
        }
    }
}
