fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=assets/tinyasr.png");
        let png = std::fs::read("assets/tinyasr.png").expect("read application icon");
        embedinator::ResourceBuilder::from_env()
            .add_manifest(include_str!("assets/app.manifest").to_owned())
            .add_icon(1, embedinator::Icon::from_png_bytes(png))
            .finish();
    }
}
