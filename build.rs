fn main(){
    println!("cargo:rerun-if-env-changed=GITHUB_SHA");
    println!("cargo:rerun-if-env-changed=GITHUB_RUN_ID");
    let sha=std::env::var("GITHUB_SHA").unwrap_or_default();
    let run=std::env::var("GITHUB_RUN_ID").unwrap_or_default();
    println!("cargo:rustc-env=SUBLOADER_BUILD_SHA={}",if sha.len()==40&&sha.bytes().all(|b|b.is_ascii_hexdigit()){sha.as_str()}else{"unknown"});
    println!("cargo:rustc-env=SUBLOADER_BUILD_RUN={}",run.parse::<u64>().unwrap_or(0));
}
