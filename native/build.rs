fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        // Do not encode a developer's directory in the reproducible release.
        println!("cargo:rustc-cdylib-link-arg=-Wl,-install_name,@rpath/libshushu_harness.dylib");
    }
}
