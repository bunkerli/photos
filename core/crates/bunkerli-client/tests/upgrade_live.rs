use bunkerli_client::upgraded_server_url;

fn run<T>(f: impl std::future::Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(f)
}

#[test]
#[ignore = "needs BUNKERLI_LIVE_REDIRECT_HOST, a host that redirects http to https"]
fn plain_http_server_that_redirects_is_used_over_https() {
    let host = std::env::var("BUNKERLI_LIVE_REDIRECT_HOST").expect("BUNKERLI_LIVE_REDIRECT_HOST");
    assert_eq!(run(upgraded_server_url(&format!("http://{host}"))), format!("https://{host}"));
    assert_eq!(run(upgraded_server_url(&format!("http://{host}/"))), format!("https://{host}"));
    assert_eq!(run(upgraded_server_url(&format!("https://{host}"))), format!("https://{host}"));
}

#[test]
fn unreachable_or_non_redirecting_servers_keep_their_address() {
    assert_eq!(run(upgraded_server_url("http://127.0.0.1:9")), "http://127.0.0.1:9");
}
