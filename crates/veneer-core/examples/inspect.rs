// Veneer — GPL-3.0-only.
//! Dev tool: prints what a package holds, read-only.
//!     cargo run -p veneer-core --example inspect -- path/to/Package_SF.upk [--png out.png]
//! Lists the names, imports and exports (with class and size), and with
//! --png writes the first Texture2D Veneer can decode.

use std::path::Path;
use veneer_core::upk::crypto::KeyRing;
use veneer_core::upk::package::Package;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = Path::new(args.get(1).expect("usage: inspect <file.upk> [--png out.png]"));
    let png_out = args.iter().position(|a| a == "--png").and_then(|i| args.get(i + 1));
    let bytes = std::fs::read(path).expect("read");
    let name = path.file_name().unwrap().to_string_lossy().to_string();
    let keys = KeyRing::load(veneer_core::BUNDLED_KEYS, veneer_core::BUNDLED_KEYS_MAP);
    let pkg = match Package::open(&bytes, &name, &keys) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("open failed: {e}");
            std::process::exit(1);
        }
    };
    println!("{name}: {} bytes, {} names, {} imports, {} exports", bytes.len(), pkg.names.len(), pkg.imports.len(), pkg.exports.len());
    println!("\n-- imports (class / object)");
    for i in &pkg.imports {
        println!("  {:<28} {}", pkg.name(i.class_name), pkg.name(i.name));
    }
    println!("\n-- exports (class / object / size)");
    for e in &pkg.exports {
        println!("  {:<34} {:<48} {:>8}", pkg.class_of(e), pkg.name(e.name), e.data.len());
    }
    println!("\n-- names");
    println!("  {}", pkg.names.join(", "));
    if let Some(out) = png_out {
        let tex = pkg.exports.iter().filter(|e| pkg.class_of(e) == "Texture2D");
        for e in tex {
            if let Some(img) = veneer_core::thumbs::texture_image(&pkg, e, 512) {
                std::fs::write(out, veneer_core::thumbs::encode_png(&img).unwrap()).unwrap();
                println!("\nwrote {} ({}x{}) from {}", out, img.width, img.height, pkg.name(e.name));
                return;
            }
        }
        println!("\nno Texture2D could be decoded");
    }
}
