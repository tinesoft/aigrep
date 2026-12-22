//! The Semantic model download (ADR 0004), against a local HTTP server: a good asset, a corrupt
//! one and a redirect. No test reaches the internet.

mod serve;

use std::collections::BTreeMap;

use aigrep::download::{self, Asset};
use serve::{Reply, Server};

fn asset(server: &Server, path: &str, bytes: &[u8]) -> Asset {
    Asset {
        name: "tiny.tar".into(),
        url: server.url(path),
        size: bytes.len() as u64,
        sha256: serve::sha256(bytes),
    }
}

fn files_in(dir: &std::path::Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect()
}

#[test]
fn a_good_asset_lands_in_a_temp_file_with_its_bytes_and_progress() {
    let bytes = serve::tiny_asset("english", "v1");
    let server = Server::start(BTreeMap::from([(
        "/good.tar".into(),
        Reply::Body(bytes.clone()),
    )]));
    let dir = tempfile::TempDir::new().unwrap();
    let mut progress = vec![];
    let file = download::fetch(
        &asset(&server, "/good.tar", &bytes),
        dir.path(),
        &mut |done, total| progress.push((done, total)),
    )
    .unwrap();
    assert_eq!(std::fs::read(file.path()).unwrap(), bytes);
    assert!(file.path().starts_with(dir.path()));
    let total = bytes.len() as u64;
    assert_eq!(progress.last(), Some(&(total, total)));
    drop(file);
    assert!(
        files_in(dir.path()).is_empty(),
        "the temp file goes with it"
    );
}

#[test]
fn a_redirect_to_the_asset_host_is_followed() {
    let bytes = serve::tiny_asset("english", "v1");
    let server = Server::start(BTreeMap::from([
        (
            "/release/tiny.tar".into(),
            Reply::Redirect("/objects/tiny.tar".into()),
        ),
        ("/objects/tiny.tar".into(), Reply::Body(bytes.clone())),
    ]));
    let dir = tempfile::TempDir::new().unwrap();
    let file = download::fetch(
        &asset(&server, "/release/tiny.tar", &bytes),
        dir.path(),
        &mut |_, _| {},
    )
    .unwrap();
    assert_eq!(std::fs::read(file.path()).unwrap(), bytes);
    assert_eq!(
        server.requests(),
        ["/release/tiny.tar", "/objects/tiny.tar"]
    );
}

#[test]
fn a_corrupt_asset_fails_its_checksum_and_keeps_nothing() {
    let bytes = serve::tiny_asset("english", "v1");
    let mut corrupt = bytes.clone();
    let middle = corrupt.len() / 2;
    corrupt[middle] ^= 0xff;
    let server = Server::start(BTreeMap::from([(
        "/corrupt.tar".into(),
        Reply::Body(corrupt),
    )]));
    let dir = tempfile::TempDir::new().unwrap();
    let err = download::fetch(
        &asset(&server, "/corrupt.tar", &bytes),
        dir.path(),
        &mut |_, _| {},
    )
    .unwrap_err();
    assert!(err.to_string().contains("checksum"), "{err}");
    assert!(files_in(dir.path()).is_empty());
}

#[test]
fn a_short_or_missing_asset_keeps_nothing() {
    let bytes = serve::tiny_asset("english", "v1");
    let server = Server::start(BTreeMap::from([(
        "/short.tar".into(),
        Reply::Body(bytes[..100].to_vec()),
    )]));
    let dir = tempfile::TempDir::new().unwrap();
    for path in ["/short.tar", "/missing.tar"] {
        let err = download::fetch(&asset(&server, path, &bytes), dir.path(), &mut |_, _| {});
        assert!(err.is_err(), "{path}");
        assert!(files_in(dir.path()).is_empty(), "{path}");
    }
}

#[test]
fn consent_is_a_yes_typed_at_the_prompt() {
    for (typed, yes) in [
        ("y\n", true),
        ("yes\n", true),
        ("Y\n", true),
        ("\n", false),
        ("n\n", false),
        ("", false),
        ("whatever\n", false),
    ] {
        let mut out = vec![];
        let answer = download::ask(
            "Download 46 MB from github.com?",
            &mut typed.as_bytes(),
            &mut out,
        )
        .unwrap();
        assert_eq!(answer, yes, "{typed:?}");
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "Download 46 MB from github.com? [y/N] "
        );
    }
}

#[test]
fn sizes_read_in_decimal_units() {
    assert_eq!(download::size(45_872_128), "46 MB");
    assert_eq!(download::size(252_425_216), "252 MB");
    assert_eq!(download::size(1_500_000), "1.5 MB");
    assert_eq!(download::size(61_440), "61 KB");
    assert_eq!(download::size(12), "1 KB");
}
