// Dev tool: hex dump of one export's serialized data.
//     cargo run -p veneer-core --example dump_export -- file.upk ExportName [max_bytes]
use veneer_core::upk::{crypto::KeyRing, package::Package};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&a[1]).unwrap();
    let name = std::path::Path::new(&a[1]).file_name().unwrap().to_string_lossy().to_string();
    let keys = KeyRing::load(veneer_core::BUNDLED_KEYS, veneer_core::BUNDLED_KEYS_MAP);
    let pkg = Package::open(&bytes, &name, &keys).unwrap();
    let max: usize = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(512);
    for e in pkg.exports.iter().filter(|e| pkg.name(e.name) == a[2]) {
        println!("{} {} serial_offset={} size={}", pkg.class_of(e), a[2], e.serial_offset, e.data.len());
        for (i, ch) in e.data.chunks(16).take(max / 16).enumerate() {
            let hex: Vec<String> = ch.iter().map(|b| format!("{b:02x}")).collect();
            let ints: Vec<String> = ch.chunks(4).filter(|c| c.len() == 4).map(|c| {
                let v = i32::from_le_bytes(c.try_into().unwrap());
                if v >= 0 && (v as usize) < pkg.names.len() { format!("{v}:{}", pkg.names[v as usize]) } else { v.to_string() }
            }).collect();
            println!("{:04x}  {:<48} | {}", i * 16, hex.join(" "), ints.join("  "));
        }
    }
}
