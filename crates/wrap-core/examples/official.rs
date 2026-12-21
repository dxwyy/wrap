// Wrap — GPL-3.0-only.
//! Dev tool: applies an official paint to a package, or surveys a folder.
//!     cargo run -p wrap-core --example official -- in_SF.upk Black out_SF.upk
//!     cargo run -p wrap-core --example official -- folder/ Black
use wrap_core::official::{by_name, paint_package, Source};
use wrap_core::upk::crypto::KeyRing;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let keys = KeyRing::load(wrap_core::BUNDLED_KEYS, wrap_core::BUNDLED_KEYS_MAP);
    let paint = Source::Official(by_name(&a[2]).expect("paint name"));
    let path = std::path::Path::new(&a[1]);
    let items = wrap_core::load_items(wrap_core::BUNDLED_ITEMS).unwrap();
    let run = |p: &std::path::Path| {
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        let stem = wrap_core::upk::package_base(&wrap_core::upk::file_stem(&name)).to_string();
        let it = items.iter().find(|i| i.asset_package.eq_ignore_ascii_case(&stem));
        let obj = it.and_then(|i| i.object_name.clone()).unwrap_or(stem);
        (name.clone(), it.map(|i| i.category.clone()).unwrap_or_default(), it.and_then(|i| i.paintable).unwrap_or(false), paint_package(&std::fs::read(p).unwrap(), &name, &obj, &keys, paint))
    };
    if path.is_dir() {
        let (mut ok, mut all) = (0, 0);
        for e in std::fs::read_dir(path).unwrap().flatten() {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if !n.ends_with("_sf.upk") || n.ends_with("_t_sf.upk") { continue }
            let (name, cat, paintable, r) = run(&e.path());
            if !paintable { continue }
            all += 1;
            match r { Ok(_) => ok += 1, Err(e) => println!("{cat:15} {name}: {e}") }
        }
        println!("{ok}/{all} paintable items painted");
    } else {
        let out = run(path).3.unwrap();
        std::fs::write(&a[3], out).unwrap();
        println!("written to {}", a[3]);
    }
}
