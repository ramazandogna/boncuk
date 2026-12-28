//! Being one of the people that are counted.
//!
//! Once a day Boncuk tells the site its version, the kind of computer, the country that is
//! set there, and how many days ago it did so last. There is no name and no number of a
//! person or a computer in it, so nobody can be followed from one day to the next. The site
//! keeps only sums, and shows them to everyone. `api/count.php` there is the other end.
//! There is no switch for it. Settings, About says so, with the way to the privacy page.

use std::sync::Arc;
use std::time::Duration;

use boncuk_host::system;
use serde_json::json;
use tauri::async_runtime::block_on;

use crate::app::App;
use crate::library::now;

const DAY: u64 = 24 * 3600;

/// Trials of a development build must not be counted as people.
fn address() -> Option<String> {
    if cfg!(debug_assertions) {
        return std::env::var("BONCUK_COUNT").ok().filter(|link| !link.is_empty());
    }
    Some("https://boncuk.ramazandogna.com/api/count.php".into())
}

impl App {
    /// Says that this copy is used today. A copy that was never set up is nobody yet.
    pub fn count(self: &Arc<Self>) {
        let settings = self.settings();
        let passed = (now() / DAY).saturating_sub(settings.last_count / DAY);
        let Some(address) = address().filter(|_| settings.setup_seen && passed > 0) else { return };
        let told = json!({
            "version": env!("CARGO_PKG_VERSION"),
            "system": format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            "country": system::country(),
            "days": (settings.last_count > 0).then_some(passed),
        });
        let sent = block_on(async {
            let client = reqwest::Client::builder().timeout(Duration::from_secs(20)).build()?;
            client
                .post(address)
                .header("content-type", "application/json")
                .body(told.to_string())
                .send()
                .await?
                .error_for_status()
        });
        match sent {
            Ok(_) => self.remember("lastCount", now().into()),
            Err(e) => eprintln!("not counted: {e}"),
        }
    }
}
