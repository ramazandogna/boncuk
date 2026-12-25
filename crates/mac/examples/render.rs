//! `render <folder> <file> <goal> <resolution|auto> <h265|h264> <frames|auto> <sound>`

use std::path::Path;
use std::time::Instant;

use boncuk_mac::media::describe;
use boncuk_mac::render::{Choice, Plan};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, file, goal, resolution, codec, frames, sound] = &args[..] else { return Err("seven words".into()) };
    let open = |word: &str| (word != "auto").then(|| word.to_owned());
    let choice: Choice = serde_json::from_value(serde_json::json!({
        "goal": goal, "resolution": open(resolution), "codec": codec, "sound": sound,
        "frames": open(frames).map(|f| f.parse::<u32>().expect("a number")),
    }))
    .map_err(|e| e.to_string())?;
    let start = Instant::now();
    let plan = Plan::make(Path::new(file), &choice)?;
    let planned = start.elapsed().as_secs_f64();
    let made = plan.run(
        Path::new(file),
        &Path::new(folder).join("drafts"),
        Path::new(folder),
        &format!("{goal} {resolution} {codec} {frames}"),
        |_| true,
    )?;
    let bytes = std::fs::metadata(&made).map_err(|e| e.to_string())?.len();
    println!(
        "{:?}\n  guess in {planned:.1} s, {bytes} bytes in {:.1} s, {:?}",
        plan.guess,
        start.elapsed().as_secs_f64() - planned,
        describe(&made)?
    );
    Ok(())
}
