//! A local HTTP server for the Semantic model download tests: no test reaches the internet.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// What the server answers for a path.
#[derive(Clone)]
pub enum Reply {
    /// 200 with these bytes.
    Body(Vec<u8>),
    /// 302 to this path on the same server.
    Redirect(String),
}

/// Serves `routes` on 127.0.0.1 until the test process ends; 404 for anything else.
pub struct Server {
    pub base: String,
    requests: Arc<Mutex<Vec<String>>>,
}

impl Server {
    pub fn start(routes: BTreeMap<String, Reply>) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(vec![]));
        let seen = requests.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                if reader.read_line(&mut first).is_err() {
                    continue;
                }
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                }
                let path = first.split_whitespace().nth(1).unwrap_or("").to_string();
                seen.lock().unwrap().push(path.clone());
                let _ = match routes.get(&path) {
                    Some(Reply::Body(body)) => stream
                        .write_all(
                            format!(
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\
                                 Content-Type: application/octet-stream\r\nConnection: close\r\n\r\n",
                                body.len()
                            )
                            .as_bytes(),
                        )
                        .and_then(|_| stream.write_all(body)),
                    Some(Reply::Redirect(to)) => stream.write_all(
                        format!(
                            "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\n\
                             Connection: close\r\n\r\n"
                        )
                        .as_bytes(),
                    ),
                    None => stream.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    ),
                };
            }
        });
        Server { base, requests }
    }

    /// The paths requested so far.
    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }
}

/// The tiny test Semantic model, as a folder.
pub fn tiny_model() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../aigrep-core/tests/fixtures/semantic/tiny")
}

/// The tiny model packed as a model asset is (a flat tar), its id set to `id` and with a
/// `NOTICE` saying `notice` (another notice, another version of the model).
pub fn tiny_asset(id: &str, notice: &str) -> Vec<u8> {
    let mut tar = tar::Builder::new(vec![]);
    for entry in std::fs::read_dir(tiny_model()).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().into_string().unwrap();
        let mut bytes = std::fs::read(entry.path()).unwrap();
        if name == "aigrep-model.json" {
            let mut spec: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            spec["id"] = id.into();
            bytes = spec.to_string().into_bytes();
        }
        append(&mut tar, &name, &bytes);
    }
    append(&mut tar, "NOTICE", notice.as_bytes());
    tar.into_inner().unwrap()
}

fn append(tar: &mut tar::Builder<Vec<u8>>, name: &str, bytes: &[u8]) {
    let mut header = tar::Header::new_ustar();
    header.set_size(bytes.len() as u64);
    header.set_mode(0o644);
    header.set_cksum();
    tar.append_data(&mut header, name, bytes).unwrap();
}

pub fn sha256(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A pinned model entry (as in `semantic-models.json`) for `asset` served at `url`. Its file
/// list is left empty: any installed model with its id counts as this version, unless
/// `files_of` gives the asset's files.
pub fn pinned(id: &str, url: &str, asset: &[u8]) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "source": { "repo": format!("aigrep-tests/tiny-{id}") },
        "asset": {
            "name": format!("tiny-{id}.tar"),
            "url": url,
            "size": asset.len(),
            "sha256": sha256(asset),
        },
        "files": files_of(asset),
    })
}

/// The `{name, size, sha256}` of each file in a tar.
pub fn files_of(asset: &[u8]) -> serde_json::Value {
    let mut archive = tar::Archive::new(asset);
    let mut files = vec![];
    for entry in archive.entries().unwrap() {
        let mut entry = entry.unwrap();
        let name = entry.path().unwrap().to_string_lossy().into_owned();
        let mut bytes = vec![];
        std::io::Read::read_to_end(&mut entry, &mut bytes).unwrap();
        files.push(
            serde_json::json!({ "name": name, "size": bytes.len(), "sha256": sha256(&bytes) }),
        );
    }
    files.into()
}

/// Writes a `semantic-models.json` holding `models` in `dir`; returns its path.
pub fn manifest(dir: &Path, models: &[serde_json::Value]) -> PathBuf {
    let path = dir.join("semantic-models.json");
    let json = serde_json::json!({ "generation": "semantic-models-test", "models": models });
    std::fs::write(&path, json.to_string()).unwrap();
    path
}
