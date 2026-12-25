//! `shrink <folder> <file>...`: every level for each file, with sizes and time.

use std::path::Path;
use std::time::Instant;

use boncuk_mac::media::describe;
use boncuk_mac::shrink::{Level, Plan};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    for file in &args[1..] {
        let path = Path::new(file);
        let start = Instant::now();
        let plan = match Plan::make(path) {
            Ok(plan) => plan,
            Err(e) => {
                println!("{file}: {e}");
                continue;
            }
        };
        println!("{file}: {plan:?} planned in {:.1} s", start.elapsed().as_secs_f64());
        for level in [Level::Same, Level::Close, Level::Share] {
            let start = Instant::now();
            let made = plan.run(path, level, Path::new(&args[0]), "small", |_| {});
            let bytes = made.as_ref().ok().and_then(|p| Some(std::fs::metadata(p.as_ref()?).ok()?.len()));
            let about = made.as_ref().ok().and_then(|p| describe(p.as_ref()?).ok());
            println!("  {level:?}: {bytes:?} bytes in {:.1} s {made:?} {about:?}", start.elapsed().as_secs_f64());
        }
    }
}
