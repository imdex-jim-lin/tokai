use super::judge::{claude_checks, codex_checks, memory_checks, tokens};
use super::repair::{apply, pending, plan, Change};
use super::*;
use serde_json::Value;

fn inputs(claude: Option<&str>, codex: Option<&str>) -> Inputs {
    Inputs {
        claude: Some(ConfigFile {
            path: "settings.json".into(),
            text: claude.map(str::to_string),
        }),
        codex: Some(ConfigFile {
            path: "config.toml".into(),
            text: codex.map(str::to_string),
        }),
        ..Inputs::default()
    }
}

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

fn failing(c: &Checkup) -> Vec<&str> {
    c.checks
        .iter()
        .filter(|c| !c.ok)
        .map(|c| c.id.as_str())
        .collect()
}

fn checkup(i: &Inputs) -> Checkup {
    let mut errors = Vec::new();
    let mut checks = claude_checks(i, &mut errors);
    checks.extend(codex_checks(i, &mut errors));
    Checkup {
        checks,
        repairs: pending(i),
        errors,
    }
}

const TUNED_CLAUDE: &str = r#"{"autoCompactWindow":400000,"env":{"CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS":"3","CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH":"1","CLAUDE_CODE_MAX_TOOL_USE_CONCURRENCY":"2","CLAUDE_CODE_SUBAGENT_MODEL":"haiku"}}"#;
const TUNED_CODEX: &str = "model_auto_compact_token_limit = 300000\n[agents]\nmax_depth = 1\nmax_concurrent_threads_per_session = 2\ndefault_subagent_reasoning_effort = \"low\"\n";

#[test]
fn a_tuned_setup_passes_and_has_nothing_to_fix() {
    let c = checkup(&inputs(Some(TUNED_CLAUDE), Some(TUNED_CODEX)));
    assert_eq!(failing(&c), Vec::<&str>::new());
    assert_eq!(c.checks.len(), 9);
    assert!(c.repairs.is_empty());
}

#[test]
fn missing_files_fail_every_setting_and_offer_every_repair() {
    let c = checkup(&inputs(None, None));
    assert_eq!(failing(&c).len(), 9);
    assert_eq!(c.repairs.len(), 9);
    assert!(c.errors.is_empty());
}

#[test]
fn the_process_variable_wins_and_accepts_k_suffixes() {
    let mut i = inputs(Some(r#"{"autoCompactWindow":400000}"#), None);
    i.env
        .insert("CLAUDE_CODE_AUTO_COMPACT_WINDOW".into(), "1m".into());
    let c = checkup(&i);
    let window = c
        .checks
        .iter()
        .find(|c| c.id == "claude-context")
        .map(|c| (c.ok, c.value.clone()));
    assert_eq!(window, Some((false, "1000k".into())));
    assert_eq!(tokens("400k"), Some(400_000));
    assert_eq!(tokens("400"), Some(400_000));
    assert_eq!(tokens("x"), None);
}

#[test]
fn broken_files_skip_their_checks_with_an_error() {
    let c = checkup(&inputs(Some("[1,2]"), Some("agents = [")));
    assert!(c.checks.is_empty());
    assert_eq!(c.errors.len(), 2);
    assert!(plan(&inputs(Some("[1]"), None), &ids(&["claude-model"])).is_err());
    assert!(plan(&inputs(None, Some("agents = 3\n")), &ids(&["codex-depth"])).is_err());
}

#[test]
fn long_memory_indexes_fail_one_row_each() {
    let mut i = inputs(None, None);
    i.memory = vec![("a/MEMORY.md".into(), 120), ("b/MEMORY.md".into(), 201)];
    let rows = memory_checks(&i.memory);
    assert_eq!(rows.len(), 1);
    assert!(!rows[0].ok && rows[0].detail.starts_with("b/MEMORY.md has 201 lines"));
    i.memory.pop();
    assert!(memory_checks(&i.memory)[0].ok);
}

#[test]
fn claude_repairs_keep_order_lower_caps_and_a_pinned_model() {
    let before = r#"{"theme":"dark","env":{"CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS":"2","CLAUDE_CODE_SUBAGENT_MODEL":"haiku","CLAUDE_CODE_AUTO_COMPACT_WINDOW":"900k","OTHER":"x"},"zeta":1}"#;
    let all = ids(&[
        "claude-context",
        "claude-workers",
        "claude-tools",
        "claude-model",
        "claude-depth",
    ]);
    let changes = plan(&inputs(Some(before), None), &all).unwrap();
    let after: Value = serde_json::from_str(&changes[0].after).unwrap();
    let keys: Vec<_> = after.as_object().unwrap().keys().cloned().collect();
    assert_eq!(keys, ["theme", "env", "zeta", "autoCompactWindow"]);
    assert_eq!(after["autoCompactWindow"], 400_000);
    let env = &after["env"];
    assert_eq!(env["CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS"], "2");
    assert_eq!(env["CLAUDE_CODE_SUBAGENT_MODEL"], "haiku");
    assert_eq!(env["CLAUDE_CODE_AUTO_COMPACT_WINDOW"], "400000");
    assert_eq!(env["CLAUDE_CODE_MAX_TOOL_USE_CONCURRENCY"], "4");
    assert_eq!(env["CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH"], "1");
    assert_eq!(env["OTHER"], "x");
    // Only the ticked repair runs, and a second run changes nothing.
    let one = plan(&inputs(Some(before), None), &ids(&["claude-tools"])).unwrap();
    assert!(!one[0].after.contains("autoCompactWindow"));
    assert!(plan(&inputs(Some(&changes[0].after), None), &all)
        .unwrap()
        .is_empty());
    assert!(plan(&inputs(None, None), &ids(&["bogus"])).is_err());
}

#[test]
fn codex_repairs_keep_comments_and_create_the_agents_table() {
    let before = "# my config\nmodel = \"gpt\" # keep\nmodel_auto_compact_token_limit = 900000 # was big\n\n[agents]\nmax_depth = 0\n# workers\nmax_concurrent_threads_per_session = 8\n\n[mcp_servers.x]\ncommand = \"y\"\n";
    let all = ids(&[
        "codex-context",
        "codex-workers",
        "codex-effort",
        "codex-depth",
    ]);
    let after = &plan(&inputs(None, Some(before)), &all).unwrap()[0].after;
    assert!(after.starts_with(
        "# my config\nmodel = \"gpt\" # keep\nmodel_auto_compact_token_limit = 300000 # was big\n"
    ));
    assert!(after.contains("max_depth = 0\n# workers\nmax_concurrent_threads_per_session = 3\n"));
    assert!(after.contains("default_subagent_reasoning_effort = \"medium\""));
    assert!(after.contains("[mcp_servers.x]\ncommand = \"y\"\n"));
    let fresh = &plan(&inputs(None, None), &ids(&["codex-depth"])).unwrap()[0].after;
    assert_eq!(fresh, "[agents]\nmax_depth = 1\n");
    let dotted = &plan(
        &inputs(None, Some("agents.max_depth = 4\n")),
        &ids(&["codex-depth"]),
    )
    .unwrap()[0]
        .after;
    assert_eq!(dotted, "agents.max_depth = 1\n");
}

#[test]
fn apply_backs_up_first_with_numbered_names() {
    let dir = std::env::temp_dir().join(format!("tokai-checkup-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("settings.json");
    std::fs::write(&path, "{}").unwrap();
    std::fs::write(dir.join("settings.json.tokai-backup"), "older").unwrap();
    let change = Change {
        path: path.clone(),
        before: Some("{}".into()),
        after: "{\"a\":1}\n".into(),
    };
    let new_file = Change {
        path: dir.join("sub").join("config.toml"),
        before: None,
        after: "x = 1\n".into(),
    };
    let applied = apply(vec![change, new_file]).unwrap();
    let backup = dir.join("settings.json.tokai-backup.1");
    assert_eq!(applied.backups, [backup.display().to_string()]);
    assert_eq!(std::fs::read_to_string(&backup).unwrap(), "{}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"a\":1}\n");
    assert_eq!(
        std::fs::read_to_string(dir.join("sub").join("config.toml")).unwrap(),
        "x = 1\n"
    );
    assert_eq!(applied.updated.len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}
