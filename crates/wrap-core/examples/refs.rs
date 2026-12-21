// Wrap — GPL-3.0-only.
//! Dev tool: numbered object table, to follow object references.
use wrap_core::upk::{crypto::KeyRing, package::Package};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let b = std::fs::read(&a[1]).unwrap();
    let f = std::path::Path::new(&a[1]).file_name().unwrap().to_string_lossy().to_string();
    let k = KeyRing::load(wrap_core::BUNDLED_KEYS, wrap_core::BUNDLED_KEYS_MAP);
    let p = Package::open(&b, &f, &k).unwrap();
    for (i, x) in p.imports.iter().enumerate() { println!("{:>6} import {} {}", -(i as i32) - 1, p.name(x.class_name), p.name(x.name)); }
    for (i, x) in p.exports.iter().enumerate() { println!("{:>6} export {} {} {}", i + 1, p.class_of(x), p.name(x.name), x.data.len()); }
}
