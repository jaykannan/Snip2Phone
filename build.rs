fn main() {
    println!("cargo:rerun-if-changed=assets/windows.rc");
    println!("cargo:rerun-if-changed=assets/snip2phone.ico");
    println!("cargo:rerun-if-changed=assets/tool2phone.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let version = std::env::var("CARGO_PKG_VERSION").unwrap();
        let major = std::env::var("CARGO_PKG_VERSION_MAJOR").unwrap();
        let minor = std::env::var("CARGO_PKG_VERSION_MINOR").unwrap();
        let patch = std::env::var("CARGO_PKG_VERSION_PATCH").unwrap();
        embed_resource::compile(
            "assets/windows.rc",
            &[
                format!("S2P_VERSION_NUM={major},{minor},{patch},0"),
                format!("S2P_VERSION_TEXT=\"{version}\\0\""),
            ],
        )
        .manifest_required()
        .expect("could not embed the Snip2Phone Windows icon and version");
    }
}
