//! Passes the ESP-IDF build settings of `esp-idf-sys` on to this crate.

fn main() {
    embuild::espidf::sysenv::output();
}
