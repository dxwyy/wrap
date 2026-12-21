// Dev tool: recolours a package into a new file (never in place).
//     cargo run -p veneer-core --example paint -- in_SF.upk out_SF.upk "#f26cb4"
use veneer_core::upk::crypto::KeyRing;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let hex = a[3].trim_start_matches('#');
    let rgb = [0, 2, 4].map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap());
    let input = std::fs::read(&a[1]).unwrap();
    let name = std::path::Path::new(&a[1]).file_name().unwrap().to_string_lossy().to_string();
    let keys = KeyRing::load(veneer_core::BUNDLED_KEYS, veneer_core::BUNDLED_KEYS_MAP);
    match veneer_core::paint::recolor_package(&input, &name, &keys, rgb) {
        Ok((out, n)) => {
            std::fs::write(&a[2], &out).unwrap();
            println!("{n} colour values changed, {} -> {} bytes, written to {}", input.len(), out.len(), a[2]);
        }
        Err(e) => println!("error: {e}"),
    }
}
