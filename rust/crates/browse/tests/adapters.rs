//! `rowser install` writes the adapter's declared MCP surface explicitly (`--tools plain` for the priority harnesses)
//! while keeping the heuristic for generic adapters, the user's own `--tools`, unrelated keys/comments and foreign
//! entries. `doctor --json` reports the effective surface of each priority adapter.

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

fn scratch(name: &str) -> PathBuf {
    let unique = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let home = std::env::temp_dir().join(format!("rowser-adapters-{name}-{}-{unique}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    home
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// This binary in a throwaway environment: no real agent configs, relays, pairings or browse roots. PATH is an empty
/// folder so host binaries and Chrome can't change what install detects.
fn rowser(home: &Path, port: u16) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rowser"));
    command
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("xdg-data"))
        .env("XDG_STATE_HOME", home.join("xdg-state"))
        .env("XDG_CACHE_HOME", home.join("xdg-cache"))
        .env("XDG_BIN_HOME", home.join("bin"))
        .env("OPENCODE_BROWSER_HOME", home.join("browse-home"))
        .env("OPENCODE_BROWSER_PORT", port.to_string())
        .env("OPENCODE_BROWSER_AUTOSTART", "0")
        .env("OPENCODE_BROWSER_AUTO_UPDATE", "off")
        .env("OPENCODE_BROWSER_UPDATE_CHECK", "0")
        .env("PATH", home.join("empty-path"))
        .env_remove("OPENCODE_BROWSER_PROFILE")
        .env_remove("OPENCODE_BROWSER_CHROME")
        .env_remove("OPENCODE_BROWSER_TOOLS")
        .env_remove("OPENCODE_BROWSER_ROWSER_TOOLS")
        .env_remove("OPENCODE_BROWSER_RELEASE_SERVICE")
        .env_remove("CODEX_HOME")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CLAUDE_CODE_ENTRYPOINT")
        .env_remove("CLAUDECODE")
        .env_remove("CODEX_THREAD_ID")
        .env_remove("GEMINI_CLI_HOME")
        .env_remove("GEMINI_CLI")
        .env_remove("OPENCODE")
        .env_remove("OPENCODE_SESSION_ID");
    command
}

fn install(home: &Path, port: u16, agents: &[&str]) -> Output {
    rowser(home, port).args(["install", "--agent"]).args(agents).args(["--no-open", "--no-wait", "--no-modify-path"]).output().expect("rowser install runs")
}

fn doctor_json(home: &Path, port: u16) -> Value {
    let output = rowser(home, port).args(["doctor", "--json"]).output().expect("rowser doctor runs");
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}: {}", String::from_utf8_lossy(&output.stdout)))
}

/// Parses JSON or JSONC with `//` comments on their own lines (what these tests seed).
fn json(path: &Path) -> Value {
    let text = std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let stripped: Vec<&str> = text.lines().map(|line| if line.trim_start().starts_with("//") { "" } else { line }).collect();
    serde_json::from_str(&stripped.join("\n")).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn toml(path: &Path) -> toml_edit::DocumentMut {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display())).parse().unwrap()
}

fn opencode_path(home: &Path) -> PathBuf {
    home.join("config/opencode/opencode.json")
}

fn codex_path(home: &Path) -> PathBuf {
    home.join(".codex/config.toml")
}

fn claude_path(home: &Path) -> PathBuf {
    home.join(".claude.json")
}

fn gemini_path(home: &Path) -> PathBuf {
    home.join(".gemini/settings.json")
}

/// The browse entry's command line, as one string list (`command` array, or `command`/`cmd` + `args`).
fn line(entry: &Value) -> Vec<String> {
    match entry.get("command") {
        Some(Value::Array(parts)) => parts.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        _ => {
            let mut out: Vec<String> =
                entry.get("command").or_else(|| entry.get("cmd")).and_then(Value::as_str).map(|s| vec![s.to_owned()]).unwrap_or_default();
            out.extend(entry.get("args").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned));
            out
        }
    }
}

fn entry_toml(file: &Path) -> Value {
    let doc = toml(file);
    let entry = &doc["mcp_servers"]["browse"];
    let args: Vec<Value> = entry["args"].as_array().map(|a| a.iter().map(|v| json!(v.as_str().unwrap_or_default())).collect()).unwrap_or_default();
    json!({ "command": entry["command"].as_str().unwrap_or_default(), "args": args })
}

fn seed(file: &Path, text: &str) {
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
}

#[test]
fn install_declares_plain_surface_for_priority_adapters_and_reports_it_in_doctor() {
    let home = scratch("priority");
    let port = free_port();
    seed(
        &opencode_path(&home),
        "{\n  // mine\n  \"mcp\": { \"servers\": { \"other\": { \"type\": \"local\", \"command\": [\"/bin/other\", \"mcp\"] } } }\n}\n",
    );
    seed(&codex_path(&home), "# keep-codex\nmodel = \"canary\"\n\n[mcp_servers.other]\ncommand = \"/bin/other\"\n");
    seed(&claude_path(&home), r#"{"theme":"canary-theme","mcpServers":{"other":{"type":"stdio","command":"/bin/other","args":["mcp"]}}}"#);
    seed(&gemini_path(&home), r#"{"mcpServers":{"other":{"command":"/bin/other","args":["mcp"]}}}"#);

    let output = install(&home, port, &["opencode", "codex", "claude", "gemini"]);
    let text = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    for label in ["OpenCode", "Codex", "Claude Code", "Gemini CLI"] {
        assert!(text.contains(&format!("Added rowser to {label}")), "{label}: {text}");
    }

    let opencode_text = std::fs::read_to_string(opencode_path(&home)).unwrap();
    assert!(opencode_text.contains("// mine"), "comments stay: {opencode_text}");
    let opencode = json(&opencode_path(&home));
    assert_eq!(opencode["mcp"]["servers"]["other"], json!({ "type": "local", "command": ["/bin/other", "mcp"] }));
    assert_eq!(line(&opencode["mcp"]["servers"]["browse"]).last().map(String::as_str), Some("plain"));
    assert_eq!(&line(&opencode["mcp"]["servers"]["browse"])[1..], ["mcp", "--tools", "plain"]);

    assert_eq!(entry_toml(&codex_path(&home))["args"], json!(["mcp", "--tools", "plain"]));
    assert!(std::fs::read_to_string(codex_path(&home)).unwrap().contains("# keep-codex"));

    let claude = json(&claude_path(&home));
    assert_eq!(claude["theme"], "canary-theme");
    assert_eq!(claude["mcpServers"]["browse"]["type"], "stdio");
    assert_eq!(claude["mcpServers"]["browse"]["args"], json!(["mcp", "--tools", "plain"]));

    let gemini = json(&gemini_path(&home));
    assert_eq!(gemini["mcpServers"]["browse"]["args"], json!(["mcp", "--tools", "plain"]));
    assert_eq!(gemini["mcpServers"]["other"], json!({ "command": "/bin/other", "args": ["mcp"] }));

    // Doctor reports the effective surface each priority entry gets, read-only.
    let report = doctor_json(&home, port);
    assert_eq!(report["schema"], 1);
    assert_eq!(report["adapters"]["relayEnv"], Value::Null);
    let entries = report["adapters"]["entries"].as_array().unwrap();
    for name in ["opencode", "codex", "claude", "gemini"] {
        let row = entries.iter().find(|row| row["name"] == name).unwrap();
        assert_eq!(row["configured"], true, "{name}: {row}");
        assert_eq!(row["surface"], "plain", "{name}: {row}");
        assert_eq!(row["source"], "entry", "{name}: {row}");
        assert_eq!(row["requested"], "plain", "{name}: {row}");
        assert_eq!(row["installSurface"], "plain", "{name}: {row}");
    }
    let check = report["checks"].as_array().unwrap().iter().find(|check| check["id"] == "adapter-surface").unwrap();
    assert_eq!(check["status"], "ok", "{report}");
    assert_eq!(report["ok"], true);
    // Doctor never writes into the isolated root.
    assert!(!home.join("browse-home/relay-token").exists());
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn install_rerun_is_idempotent_and_generic_adapters_keep_the_heuristic() {
    let home = scratch("generic");
    let port = free_port();
    let output = install(&home, port, &["opencode", "codex", "claude", "gemini", "cursor", "amp"]);
    let text = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(text.contains("Added rowser to Cursor"), "{text}");

    // Generic adapters keep the flag-free `["mcp"]`: their surface stays the relay heuristic.
    let cursor = json(&home.join(".cursor/mcp.json"));
    assert_eq!(cursor["mcpServers"]["browse"]["args"], json!(["mcp"]));
    let amp = json(&home.join(".config/amp/settings.json"));
    assert_eq!(amp["amp.mcpServers"]["browse"]["args"], json!(["mcp"]));
    let doctor = doctor_json(&home, port);
    assert!(!doctor["adapters"]["entries"].as_array().unwrap().iter().any(|row| row["name"] == "cursor"));

    let paths = [
        opencode_path(&home),
        codex_path(&home),
        claude_path(&home),
        gemini_path(&home),
        home.join(".cursor/mcp.json"),
        home.join(".config/amp/settings.json"),
    ];
    let before: Vec<Vec<u8>> = paths.iter().map(|path| std::fs::read(path).unwrap()).collect();
    let again = install(&home, port, &["opencode", "codex", "claude", "gemini", "cursor", "amp"]);
    let again_text = String::from_utf8_lossy(&again.stdout).to_string();
    assert_eq!(again_text.matches("already has browse").count(), 6, "{again_text}");
    let after: Vec<Vec<u8>> = paths.iter().map(|path| std::fs::read(path).unwrap()).collect();
    assert_eq!(before, after, "a second install changes no config bytes");
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn install_keeps_the_users_tools_flags_and_repairs_old_entries() {
    let home = scratch("user-tools");
    let port = free_port();
    // A user-chosen surface is kept on the priority adapters, both `--tools x` and `--tools=x` forms.
    seed(
        &opencode_path(&home),
        r#"{"mcp":{"servers":{"browse":{"type":"local","command":["/old/rowser","mcp","--tools","execute"],"cwd":"/x","pool":true}}}}"#,
    );
    seed(&codex_path(&home), "[mcp_servers.browse]\ncommand = \"/old/rowser\"\nargs = [\"mcp\", \"--tools=all\"]\n");
    seed(&claude_path(&home), r#"{"mcpServers":{"browse":{"type":"stdio","command":"/old/rowser","args":["mcp","--tools","plain"]}}}"#);
    seed(&gemini_path(&home), r#"{"mcpServers":{"browse":{"command":"/old/rowser","args":["mcp"]}}}"#);

    let output = install(&home, port, &["opencode", "codex", "claude", "gemini"]);
    let text = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(text.contains("Updated rowser in OpenCode"), "{text}");
    assert!(text.contains("Updated rowser in Codex"), "{text}");
    assert!(text.contains("Updated rowser in Gemini CLI"), "{text}");

    let opencode = json(&opencode_path(&home));
    assert_eq!(&line(&opencode["mcp"]["servers"]["browse"])[1..], ["mcp", "--tools", "execute"]);
    assert_eq!(entry_toml(&codex_path(&home))["args"], json!(["mcp", "--tools=all"]));
    let claude = json(&claude_path(&home));
    assert_eq!(claude["mcpServers"]["browse"]["args"], json!(["mcp", "--tools", "plain"]));
    // An old flag-free entry gains the adapter's declared plain surface.
    let gemini = json(&gemini_path(&home));
    assert_eq!(gemini["mcpServers"]["browse"]["args"], json!(["mcp", "--tools", "plain"]));

    let before = std::fs::read(gemini_path(&home)).unwrap();
    let again = install(&home, port, &["opencode", "codex", "claude", "gemini"]);
    assert_eq!(String::from_utf8_lossy(&again.stdout).matches("already has browse").count(), 4, "{}", String::from_utf8_lossy(&again.stdout));
    assert_eq!(before, std::fs::read(gemini_path(&home)).unwrap());

    // Doctor reports the user's explicit choices honestly (execute/all) and keeps the warning for nothing.
    let report = doctor_json(&home, port);
    let entries = report["adapters"]["entries"].as_array().unwrap();
    let row = |name: &str| entries.iter().find(|row| row["name"] == name).unwrap();
    assert_eq!(row("opencode")["surface"], "execute");
    assert_eq!(row("opencode")["source"], "entry");
    assert_eq!(row("codex")["surface"], "all");
    assert_eq!(row("claude")["surface"], "plain");
    let check = report["checks"].as_array().unwrap().iter().find(|check| check["id"] == "adapter-surface").unwrap();
    assert_eq!(check["status"], "ok", "{report}");
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn install_leaves_a_foreign_browse_entry_untouched_and_doctor_flags_it() {
    let home = scratch("foreign");
    let port = free_port();
    let foreign = r#"{"mcpServers":{"browse":{"command":"other-tool","args":["serve"]}}}"#;
    seed(&claude_path(&home), foreign);
    let output = install(&home, port, &["claude", "codex"]);
    assert_eq!(std::fs::read_to_string(claude_path(&home)).unwrap(), foreign, "a foreign browse entry is not rewritten");
    assert!(String::from_utf8_lossy(&output.stdout).contains("left it unchanged"));
    let codex = entry_toml(&codex_path(&home));
    assert_eq!(codex["args"], json!(["mcp", "--tools", "plain"]), "the other adapter is still set up");

    let report = doctor_json(&home, port);
    let entries = report["adapters"]["entries"].as_array().unwrap();
    let claude = entries.iter().find(|row| row["name"] == "claude").unwrap();
    assert_eq!(claude["configured"], false);
    assert_eq!(claude["foreign"], true);
    assert_eq!(claude["requested"], Value::Null);
    let codex = entries.iter().find(|row| row["name"] == "codex").unwrap();
    assert_eq!(codex["configured"], true);
    assert_eq!(codex["surface"], "plain");
    let _ = std::fs::remove_dir_all(home);
}
