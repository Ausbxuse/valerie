//! valerie mobile is the Valkrie app: `/app`, its release and its APK are the one valkrie's
//! publish-apk wrote, as `/app/latest` offers it.

mod common;

use valerie_proto::sync::Release;

#[test]
fn the_page_and_the_update_offer_the_valkrie_release() {
    let vault = common::Vault::new("mobile");
    let updates = vault.0.join("updates");
    std::fs::create_dir_all(&updates).unwrap();
    std::fs::write(updates.join("valkrie-410.apk"), b"APK!").unwrap();
    let release = r#"{"versionCode":410,"versionName":"0.51.0","size":4,"sha256":"ab","file":"valkrie-410.apk"}"#;
    std::fs::write(updates.join("latest.json"), release).unwrap();
    // (This test binary's own process: nothing else reads it.)
    std::env::set_var("VALERIE_UPDATES", &updates);
    let base = vault.serve();
    let http = common::http();

    let mut page = http.get(format!("{base}/app")).call().unwrap();
    assert!(page.body_mut().read_to_string().unwrap().contains("0.51.0"));
    for path in ["/app/valerie.json", "/app/latest"] {
        let mut got = http.get(format!("{base}{path}")).call().unwrap();
        let offered: Release = got.body_mut().read_json().unwrap();
        assert_eq!(
            (offered.version_code, offered.file.as_str()),
            (410, "valkrie-410.apk")
        );
    }
    let mut apk = http.get(format!("{base}/app/valerie.apk")).call().unwrap();
    assert_eq!(apk.body_mut().read_to_vec().unwrap(), b"APK!");
}
