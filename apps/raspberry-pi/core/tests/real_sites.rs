//! Asks the real Facebook something without an account, to check secure connections. Needs the internet:
//!   cargo test -p core-engine --test real_sites -- --ignored --nocapture

#[test]
#[ignore = "needs the internet"]
fn facebook_answers() {
    let loop_ = glib::MainContext::default();
    let r = loop_.block_on(core_engine::meta::pages_for("1", "nothing", "nothing"));
    let e = r.expect_err("a made-up token can't have Pages");
    println!("Facebook says: {}", e.message);
    assert!(e.message.to_lowercase().contains("client") || e.message.to_lowercase().contains("app"), "not an answer from Facebook: {}", e.message);
}
