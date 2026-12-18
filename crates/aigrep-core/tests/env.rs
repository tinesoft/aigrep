//! The injected environment: what a front end resolves paths against.

use std::path::{Path, PathBuf};

use aigrep_core::Env;

fn env() -> Env {
    Env::new(
        PathBuf::from("/home/me"),
        PathBuf::from("/home/me/.local/share"),
        [],
    )
}

#[test]
fn the_current_directory_is_the_home_until_one_is_given() {
    assert_eq!(env().cwd(), Path::new("/home/me"));
    let env = env().with_cwd(PathBuf::from("/work/repo"));
    assert_eq!(env.cwd(), Path::new("/work/repo"));
    // `expand` still reads a relative value under the home, as config values are.
    assert_eq!(env.expand("code"), Path::new("/home/me/code"));
}
