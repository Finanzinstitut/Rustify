fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-env-changed=RUSTIFY_CLIENT_ID");
    // Symbol der EXE im Explorer
    #[cfg(windows)]
    winresource::WindowsResource::new().set_icon("assets/icon.ico").compile().expect("EXE-Symbol");
}
