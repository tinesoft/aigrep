//! What a release ships besides the binaries: the app icons exported from the logo sheet, the
//! Windows exe/MSI icon wiring, the bundle metadata and the docs the archives pick up.

use std::fs;
use std::path::{Path, PathBuf};

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn repo() -> PathBuf {
    crate_dir().join("../..").canonicalize().unwrap()
}

fn read(path: &Path) -> Vec<u8> {
    fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn be32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

fn le16(b: &[u8]) -> u16 {
    u16::from_le_bytes([b[0], b[1]])
}

/// Width and height of a PNG, from its IHDR chunk.
fn png_size(png: &[u8]) -> (u32, u32) {
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n", "not a PNG");
    assert_eq!(&png[12..16], b"IHDR");
    (be32(&png[16..20]), be32(&png[20..24]))
}

/// The square sizes held by a `.ico`, in directory order (0 in the directory means 256).
fn ico_sizes(ico: &[u8]) -> Vec<u32> {
    assert_eq!(le16(&ico[0..2]), 0, "reserved");
    assert_eq!(le16(&ico[2..4]), 1, "type 1 = icon");
    let count = le16(&ico[4..6]) as usize;
    (0..count)
        .map(|i| {
            let e = &ico[6 + 16 * i..6 + 16 * (i + 1)];
            let (w, h) = (e[0] as u32, e[1] as u32);
            assert_eq!(w, h, "square entries");
            let len = u32::from_le_bytes([e[8], e[9], e[10], e[11]]) as usize;
            let off = u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as usize;
            assert!(off + len <= ico.len(), "entry {i} past the end");
            if w == 0 {
                256
            } else {
                w
            }
        })
        .collect()
}

/// The `(type, png size)` entries of a `.icns`.
fn icns_entries(icns: &[u8]) -> Vec<(String, (u32, u32))> {
    assert_eq!(&icns[..4], b"icns");
    assert_eq!(be32(&icns[4..8]) as usize, icns.len(), "header length");
    let mut out = Vec::new();
    let mut at = 8;
    while at < icns.len() {
        let kind = String::from_utf8(icns[at..at + 4].to_vec()).unwrap();
        let len = be32(&icns[at + 4..at + 8]) as usize;
        assert!(len >= 8 && at + len <= icns.len(), "entry {kind} length");
        out.push((kind, png_size(&icns[at + 8..at + len])));
        at += len;
    }
    out
}

#[test]
fn the_logo_sheet_is_exported_to_pngs_an_ico_and_an_icns() {
    let icons = repo().join("assets/icons");
    for n in [32, 128, 256, 512] {
        let png = read(&icons.join(format!("{n}x{n}.png")));
        assert_eq!(png_size(&png), (n, n), "{n}x{n}.png");
    }
    let ico = ico_sizes(&read(&icons.join("icon.ico")));
    for n in [16, 24, 32, 48, 64, 128, 256] {
        assert!(ico.contains(&n), "icon.ico lacks {n}px: {ico:?}");
    }
    let icns = icns_entries(&read(&icons.join("icon.icns")));
    for (kind, n) in [
        ("icp4", 16),
        ("icp5", 32),
        ("ic07", 128),
        ("ic08", 256),
        ("ic09", 512),
    ] {
        assert!(
            icns.contains(&(kind.to_string(), (n, n))),
            "icon.icns lacks {kind} at {n}px: {icns:?}"
        );
    }
}

#[test]
fn the_exe_and_msi_icon_is_the_exported_ico_kept_inside_the_crate() {
    // wix/icon.ico ships in the published crate (cargo install on Windows needs it too).
    assert_eq!(
        read(&crate_dir().join("wix/icon.ico")),
        read(&repo().join("assets/icons/icon.ico")),
        "wix/icon.ico is a copy of assets/icons/icon.ico"
    );
    let build = String::from_utf8(read(&crate_dir().join("build.rs"))).unwrap();
    assert!(build.contains(r#"set_icon("wix/icon.ico")"#), "{build}");
    let wxs = String::from_utf8(read(&crate_dir().join("wix/main.wxs"))).unwrap();
    assert!(wxs.contains(r"<Icon Id='ProductICO' SourceFile='wix\icon.ico'/>"));
    assert!(wxs.contains("<Property Id='ARPPRODUCTICON' Value='ProductICO' />"));
}

#[test]
fn the_bundle_metadata_points_at_the_exported_icons() {
    let manifest: toml::Value =
        toml::from_str(&String::from_utf8(read(&crate_dir().join("Cargo.toml"))).unwrap()).unwrap();
    assert!(
        manifest["build-dependencies"].get("winres").is_some(),
        "winres embeds the exe icon"
    );
    let bundle = &manifest["package"]["metadata"]["bundle"];
    assert_eq!(bundle["name"].as_str(), Some("aigrep"));
    assert_eq!(bundle["identifier"].as_str(), Some("com.tinesoft.aigrep"));
    assert_eq!(
        bundle["short_description"].as_str(),
        manifest["package"]["description"].as_str()
    );
    let icons: Vec<&str> = bundle["icon"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(icons.iter().any(|i| i.ends_with("icon.icns")), "{icons:?}");
    for icon in icons {
        assert!(crate_dir().join(icon).is_file(), "{icon} does not exist");
    }
}

/// Every relative link and image of a markdown file, `[x](path)`, `![x](path)` or
/// `src="path"` / `srcset="path"`.
fn local_links(md: &str) -> Vec<String> {
    let re = regex::Regex::new(r#"\]\(([^)\s]+)\)|(?:src|srcset)="([^"]+)""#).unwrap();
    re.captures_iter(md)
        .map(|c| c.get(1).or(c.get(2)).unwrap().as_str().to_string())
        .filter(|l| !l.contains("://") && !l.starts_with('#') && !l.starts_with("mailto:"))
        .map(|l| l.split('#').next().unwrap().to_string())
        .collect()
}

#[test]
fn the_readme_and_contributing_guide_link_only_to_files_that_exist() {
    for doc in ["README.md", "CONTRIBUTING.md"] {
        let md = String::from_utf8(read(&repo().join(doc))).unwrap();
        let links = local_links(&md);
        assert!(!links.is_empty() || doc == "CONTRIBUTING.md", "{doc}");
        for link in links {
            assert!(repo().join(&link).exists(), "{doc} links to missing {link}");
        }
    }
}

#[test]
fn the_readme_shows_screenshots_and_a_demo_gif() {
    let md = String::from_utf8(read(&repo().join("README.md"))).unwrap();
    let images: Vec<String> = local_links(&md)
        .into_iter()
        .filter(|l| l.ends_with(".png") || l.ends_with(".gif"))
        .collect();
    assert!(images.iter().any(|l| l.ends_with(".gif")), "{images:?}");
    assert!(
        images.iter().filter(|l| l.ends_with(".png")).count() >= 3,
        "{images:?}"
    );
    for image in images {
        let bytes = read(&repo().join(&image));
        assert!(
            bytes.starts_with(b"GIF89a") || bytes.starts_with(b"\x89PNG"),
            "{image} is not an image"
        );
    }
}

#[test]
fn every_installer_carries_the_redaction_rules_third_party_notices() {
    let copyrights = [
        "Copyright (c) 2019 Zachary Rice",
        "Copyright 2022 Brian Smith",
    ];
    let notices = String::from_utf8(read(&repo().join("THIRD_PARTY_NOTICES.md"))).unwrap();
    let msi_licence = String::from_utf8(read(&crate_dir().join("wix/License.rtf"))).unwrap();
    for c in copyrights {
        assert!(notices.contains(c), "THIRD_PARTY_NOTICES.md lacks {c}");
        assert!(msi_licence.contains(c), "wix/License.rtf lacks {c}");
    }
}
