fn main() {
    for library in [
        "libgtk-3.so.0",
        "libgdk-3.so.0",
        "libgdk_pixbuf-2.0.so.0",
        "libgobject-2.0.so.0",
        "libglib-2.0.so.0",
        "libcairo.so.2",
    ] {
        println!("cargo:rustc-link-arg=-l:{library}");
    }
}
