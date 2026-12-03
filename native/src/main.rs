mod ffi;
mod model;
mod ui;
fn main() {
    if let Err(error) = ui::run() {
        eprintln!("Native widget: {error}");
        std::process::exit(1);
    }
}
