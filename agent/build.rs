fn main() {
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    println!("cargo:rerun-if-changed=assets/slate.ico");
    winresource::WindowsResource::new()
        .set_icon("assets/slate.ico")
        .set("ProductName", "Slate")
        .set("FileDescription", "Slate")
        .set("CompanyName", "Project Graphite")
        .compile()
        .expect("the Windows resources compile");
}
