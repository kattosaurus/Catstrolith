use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.png");
    println!("cargo:rerun-if-env-changed=CATSTROLITH_RELEASE_DATE");

    let build_date = match std::env::var("CATSTROLITH_RELEASE_DATE") {
        Ok(value) => chrono::NaiveDate::parse_from_str(&value, "%d.%m.%Y")
            .expect("CATSTROLITH_RELEASE_DATE must use DD.MM.YYYY"),
        Err(_) => chrono::Utc::now().date_naive(),
    };
    let dmy_date = build_date.format("%d.%m.%Y").to_string();
    let iso_date = build_date.format("%Y-%m-%d").to_string();

    println!("cargo:rustc-env=CATSTROLITH_BUILD_DATE={dmy_date}");
    println!("cargo:rustc-env=CATSTROLITH_BUILD_DATE_ISO={iso_date}");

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
        res.set("FileDescription", &format!("Catstrolith (Built {iso_date})"));
        res.set("OriginalFilename", "Catstrolith.exe");
        res.set("InternalName", "Catstrolith");
        res.set("Comments", &format!("Compiled on {iso_date}"));
        res.set("BuildDate", &dmy_date);
        res.compile().expect("Failed to compile Windows resources");
    }
}
