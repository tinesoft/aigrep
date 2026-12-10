use std::process::Command;

fn run(bin: &str, arg: &str) -> String {
    let out = Command::new(bin).arg(arg).output().expect("binary runs");
    assert!(out.status.success(), "{bin} {arg} failed");
    String::from_utf8(out.stdout).expect("utf-8 stdout")
}

#[test]
fn both_binaries_print_the_version() {
    let version = env!("CARGO_PKG_VERSION");
    for bin in [env!("CARGO_BIN_EXE_aigrep"), env!("CARGO_BIN_EXE_aig")] {
        assert!(run(bin, "--version").contains(version));
    }
}

#[test]
fn help_names_the_invoked_binary() {
    for (bin, name) in [
        (env!("CARGO_BIN_EXE_aigrep"), "aigrep"),
        (env!("CARGO_BIN_EXE_aig"), "aig"),
    ] {
        let usage = run(bin, "--help")
            .lines()
            .find(|l| l.starts_with("Usage: "))
            .map(str::to_owned);
        let usage_bin = usage.as_deref().and_then(|l| l.split_whitespace().nth(1));
        assert_eq!(usage_bin, Some(name), "usage line was {usage:?}");
    }
}
