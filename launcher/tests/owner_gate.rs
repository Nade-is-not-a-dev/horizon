//! The launch gate from the outside, in this full-offline build: with no account that owns
//! Minecraft: Java Edition in the launcher, neither `horizon-launcher play` nor the MCP
//! server's play is refused for the account — both pass sign-in offline and stop at the
//! prepared-files check, and `prepare --download` downloads from Mojang ownerless.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// The account refusal the gate used to answer with; play must no longer say this.
const ACCOUNT_REFUSAL: &str =
    "Sign in with a Microsoft account that owns Minecraft: Java Edition to play.";

/// Fresh homes with one installed (not prepared) version and an offline name from an older
/// launcher, as a player who played offline before the gate has.
fn home(name: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("horizon-owner-gate-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let version = root.join("launcher/versions/v2026.10.27.01");
    std::fs::create_dir_all(&version).unwrap();
    std::fs::write(version.join(".installed"), "").unwrap();
    std::fs::write(
        root.join("launcher/accounts.json"),
        r#"{"accounts":[],"selected":null,"offline":["Builder_1"],"offline_selected":"Builder_1"}"#,
    )
    .unwrap();
    root
}

fn launcher(root: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_horizon-launcher"));
    cmd.args(args)
        .env("HORIZON_HOME", root.join("game"))
        .env("HORIZON_LAUNCHER_HOME", root.join("launcher"))
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("HORIZON_LAUNCHER_NO_SELF_UPDATE", "1")
        .env("HORIZON_NO_AUDIO", "1")
        .env("HORIZON_TELEMETRY_URL", "off")
        // Memory only: the test never reads the player's keychain.
        .env("HORIZON_NO_KEYCHAIN", "1")
        .env("HORIZON_MSA_CLIENT_ID", "test-client");
    cmd
}

fn text(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

#[test]
fn the_cli_plays_offline_without_an_owner() {
    let root = home("cli");
    let out = launcher(&root, &["play"]).output().unwrap();
    let said = text(&out);
    // Not refused for the account: sign-in passes offline (no session), and Play stops at
    // the next step, the prepared-files check, because this fixture's version was never
    // prepared.
    assert!(!out.status.success(), "{said}");
    assert!(said.contains("checking prepared files"), "{said}");
    assert!(
        said.contains("v2026.10.27.01 is not prepared yet"),
        "{said}"
    );
    assert!(!said.contains(ACCOUNT_REFUSAL), "{said}");
    assert!(!said.contains("horizon-launcher account sign-in"), "{said}");
    // Offline means no session file was written, and nothing of the game ran.
    assert!(!root.join("game/sessions").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn prepare_download_downloads_from_mojang_without_an_owner() {
    let root = home("prepare-download");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../research-lock.json"),
        root.join("launcher/versions/v2026.10.27.01/research-lock.json"),
    )
    .unwrap();
    let out = launcher(
        &root,
        &["prepare", "--download", "--version", "v2026.10.27.01"],
    )
    .current_dir(&root)
    .env("HOME", &root)
    .env("HORIZON_LAUNCHER_TRASH", root.join("trash"))
    .env("HORIZON_LAUNCHER_CLIPBOARD", root.join("clipboard"))
    .env("HORIZON_LAUNCHER_DESKTOP", root.join("desktop"))
    .output()
    .unwrap();
    let said = text(&out);
    // No sign-in refusal: with no owning account at all, Mojang is downloaded from...
    assert!(said.contains("Downloading 26.4.1 from Mojang"), "{said}");
    assert!(
        said.contains("Downloading the 26.4.1 version file from Mojang"),
        "{said}"
    );
    assert!(
        !said.contains(
            "Sign in with a Microsoft account that owns Minecraft: Java Edition to download"
        ),
        "{said}"
    );
    // ...into Horizon's own store. Preparation then reaches for this fixture's missing
    // preparer tool (the bare installed-version folder has none) and stops there: python
    // exits 2 on the missing script, on every platform.
    assert!(
        root.join("launcher/minecraft/versions/26.4.1").is_dir(),
        "{said}"
    );
    assert!(said.contains("prepare_native_client.py"), "{said}");
    assert_eq!(out.status.code(), Some(2), "{said}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_mcp_server_plays_offline_without_an_owner() {
    let root = home("mcp");
    let mut child = launcher(&root, &["mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let requests = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"play","arguments":{}}}"#,
    ];
    let mut stdin = child.stdin.take().unwrap();
    for r in requests {
        writeln!(stdin, "{r}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let reply = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap())
        .find(|v| v["id"] == 2)
        .expect("a reply to play");
    // Still an error reply, but not the account refusal: sign-in passed offline and the
    // play stopped at the prepared-files check, as the CLI's does.
    assert_eq!(reply["result"]["isError"], true, "{reply}");
    let said = reply["result"]["content"][0]["text"].as_str().unwrap();
    assert!(
        said.contains("v2026.10.27.01 is not prepared yet"),
        "{said}"
    );
    assert!(!said.contains(ACCOUNT_REFUSAL), "{said}");
    let _ = std::fs::remove_dir_all(&root);
}
