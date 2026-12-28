fn main(){
    // The Windows shell reads the executable's resources before eframe starts.
    println!("cargo:rerun-if-changed=assets/app/SubLoader.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/app/SubLoader.ico")
            .set("ProductName", "SubLoader")
            .set("FileDescription", "SubLoader")
            .set("OriginalFilename", "subloader.exe")
            .compile()
            .expect("Could not embed the SubLoader icon. Check the Windows SDK resource compiler.");
    }

    println!("cargo:rerun-if-env-changed=GITHUB_SHA");
    println!("cargo:rerun-if-env-changed=GITHUB_RUN_ID");
    let sha=std::env::var("GITHUB_SHA").unwrap_or_default();
    let run=std::env::var("GITHUB_RUN_ID").unwrap_or_default();
    println!("cargo:rustc-env=SUBLOADER_BUILD_SHA={}",if sha.len()==40&&sha.bytes().all(|b|b.is_ascii_hexdigit()){sha.as_str()}else{"unknown"});
    println!("cargo:rustc-env=SUBLOADER_BUILD_RUN={}",run.parse::<u64>().unwrap_or(0));
}
