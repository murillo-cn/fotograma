fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/mac/fotograma.m");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        cc::Build::new().file("src/mac/fotograma.m").flag("-fobjc-arc").compile("fotograma_mac");
        for f in ["Foundation", "Metal", "CoreVideo", "CoreMedia", "CoreMediaIO", "VideoToolbox", "AVFoundation"] {
            println!("cargo:rustc-link-lib=framework={f}");
        }
    }
}
