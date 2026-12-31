use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.png");
    println!("cargo:rerun-if-env-changed=CATSTROLITH_RELEASE_ID");
    let release_id = std::env::var("CATSTROLITH_RELEASE_ID")
        .unwrap_or_else(|_| std::env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION missing"));
    let is_version = release_id.split('.').count() == 3
        && release_id
            .split('.')
            .all(|part| part.parse::<u32>().is_ok());
    let is_date = chrono::NaiveDate::parse_from_str(&release_id, "%d.%m.%Y").is_ok();
    assert!(
        is_version || is_date,
        "CATSTROLITH_RELEASE_ID must use YY.VV.V or DD.MM.YYYY"
    );
    println!("cargo:rustc-env=CATSTROLITH_RELEASE_ID={release_id}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR missing"));
        let ico_path = out_dir.join("icon.ico");

        let img = image::open("assets/icon.png")
            .expect("Could not open assets/icon.png")
            .resize_exact(256, 256, image::imageops::FilterType::Lanczos3);
        img.save_with_format(&ico_path, image::ImageFormat::Ico)
            .expect("Could not write generated icon.ico");

        let mut res = winresource::WindowsResource::new();
        res.set_icon(ico_path.to_str().expect("Non-UTF8 OUT_DIR path"));
        res.set("ProductName", "Catstrolith");
        res.set("FileDescription", &format!("Catstrolith {release_id}"));
        res.set("OriginalFilename", "Catstrolith.exe");
        res.set("InternalName", "Catstrolith");
        if is_version {
            res.set("ProductVersion", &release_id);
            res.set("FileVersion", &release_id);
        }
        res.set("Comments", &format!("Release {release_id}"));
        res.compile().expect("Failed to compile Windows resources");
    }
}
