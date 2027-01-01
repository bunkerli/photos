//! `bunkerli-seed <server url> <username> <password> [count] [data dir] [--located] [--video <file>]… [--photo <file>]… [--live <still>]…`:
//! makes (or signs in to) an account on a local server and fills its vault with synthetic photos;
//! `--located` gives them places (home, and two trips), `--video` and `--photo` add a video or picture file as the newest items,
//! `--live` a live photo whose clip is the `.mov` of the same name beside the still. `--newest <ms>`
//! dates the newest photo and `--first <n>` starts the pictures at n, so a later seed (one commit)
//! adds newer, different-looking photos. `--duplicates` makes a few photos again from earlier ones
//! (an exact copy, a likely duplicate and a burst of similar shots) for the duplicates screen.
//! `--spacing-hours <h>` puts the photos h hours apart (1 by default); with `--located`, the trips
//! are 20 to 26 and 60 to 64 days back, so only a seed spanning a few months makes them trips.

use std::path::PathBuf;

use bunkerli_photos::seed::{SeedOptions, seed};
use bunkerli_app::session::VaultSession;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let located = args.iter().any(|a| a == "--located");
    let duplicates = args.iter().any(|a| a == "--duplicates");
    args.retain(|a| a != "--located" && a != "--duplicates");
    let mut take = |flag: &str| {
        let mut found = Vec::new();
        while let Some(at) = args.iter().position(|a| a == flag) {
            args.remove(at);
            if at < args.len() {
                found.push(PathBuf::from(args.remove(at)));
            }
        }
        found
    };
    let newest = take("--newest").pop().and_then(|v| v.to_str()?.parse().ok());
    let spacing_hours: Option<u64> = take("--spacing-hours").pop().and_then(|v| v.to_str()?.parse().ok());
    let first = take("--first").pop().and_then(|v| v.to_str()?.parse().ok()).unwrap_or(0);
    let videos = take("--video");
    let photos = take("--photo");
    let live = take("--live").into_iter().map(|still| (still.clone(), still.with_extension("mov"))).collect();
    if args.len() < 3 {
        eprintln!("usage: bunkerli-seed <server url> <username> <password> [count] [data dir] [--located] [--duplicates] [--newest <ms>] [--first <n>]");
        std::process::exit(2);
    }
    let count = args.get(3).and_then(|c| c.parse().ok()).unwrap_or(200);
    let dir = args.get(4).map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join(format!("bunkerli-seed-{}", args[1].len())));
    let session = match VaultSession::sign_in(&args[0], &args[1], &args[2], &dir) {
        Ok(s) => s,
        Err(_) => VaultSession::register(&args[0], &args[1], &args[2], None, &dir).expect("the account is made"),
    };
    let started = std::time::Instant::now();
    let defaults = SeedOptions::default();
    let root = seed(&session, &SeedOptions { count, located, duplicates, videos, photos, live, first, newest_ms: newest.unwrap_or(defaults.newest_ms), spacing_ms: spacing_hours.map_or(defaults.spacing_ms, |h| h * 3_600_000), ..defaults }).expect("the photos are added");
    println!("seeded {count} photos into vault {} (root {root}) in {:.1}s", session.vault_id, started.elapsed().as_secs_f32());
}
