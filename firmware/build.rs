//! Passes the ESP-IDF build settings of `esp-idf-sys` on to this crate.

/// Symbols of the C++ standard library that the face libraries of Espressif need: parts of
/// its hash maps.
///
/// In the link line the standard library comes before those libraries, so the linker has
/// passed it when the need shows up. Asking for the symbols up front makes it take them on
/// the first pass.
const CXX_SYMBOLS: [&str; 2] = [
    "_ZSt11_Hash_bytesPKvjj",
    "_ZNKSt8__detail20_Prime_rehash_policy14_M_need_rehashEjjj",
];

fn main() {
    embuild::espidf::sysenv::output();

    for symbol in CXX_SYMBOLS {
        println!("cargo:rustc-link-arg=-Wl,-u,{symbol}");
    }
}
