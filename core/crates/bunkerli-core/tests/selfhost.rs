//! Against a self-hosted server (scripts/selfhost-smoke.sh starts one from backend/selfhost):
//! `BUNKERLI_SELFHOST_URL=http://localhost:8080 cargo test -p bunkerli-core --test selfhost -- --ignored`,
//! with `BUNKERLI_SELFHOST_INVITE=<code>` when the server requires one.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bunkerli_client::{Client, ReqwestHttp};
use bunkerli_core::blobs::HttpBlobs;
use bunkerli_core::vault::{Engine, Op, Vault};

fn hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    bunkerli_crypto::rng::fill(&mut buf);
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
#[ignore]
fn a_self_hosted_server_takes_a_sign_up_and_an_upload() {
    let Ok(url) = std::env::var("BUNKERLI_SELFHOST_URL") else {
        eprintln!("skipped: set BUNKERLI_SELFHOST_URL (scripts/selfhost-smoke.sh does)");
        return;
    };
    let invite = std::env::var("BUNKERLI_SELFHOST_INVITE").ok();
    let runtime = bunkerli_core::blobs::runtime();
    let client = Client::new(&url, Arc::new(ReqwestHttp::new().unwrap()));
    let register = |invite: Option<&str>| runtime.block_on(client.register(&format!("user-{}", hex(6)), &hex(16), &hex(32), &hex(32), &hex(72), &hex(72), invite));
    if invite.is_some() {
        assert!(register(Some("WRONG-CODE-0000")).is_err(), "a wrong invite code is refused");
    }
    let session = register(invite.as_deref()).expect("signs up");

    const KEY: [u8; 32] = [9; 32];
    let blobs = || Arc::new(HttpBlobs::with_token(&url, &session.user.id, Some(&session.token)));
    let counter = Arc::new(AtomicUsize::new(0));
    let vault = |counter: Arc<AtomicUsize>| Vault::with_options(KEY, blobs(), 16, Box::new(move || format!("selfhost-{}", counter.fetch_add(1, Ordering::Relaxed))));

    let scratch = std::env::temp_dir().join(format!("bunkerli-selfhost-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let content: Vec<u8> = (0..1024 * 1024u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 11) as u8).collect();
    std::fs::write(scratch.join("photo"), &content).unwrap();
    let batch = Engine::new(vault(counter.clone())).batch();
    let hash = batch.add_file(&scratch.join("photo"), &Op::default()).unwrap().hash;
    batch.flush().unwrap();

    Engine::new(vault(counter)).read_file_to(&hash, &scratch.join("read"), &Op::default()).unwrap();
    assert_eq!(std::fs::read(scratch.join("read")).unwrap(), content);
    std::fs::remove_dir_all(&scratch).unwrap();
}
