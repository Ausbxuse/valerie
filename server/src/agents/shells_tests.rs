//! Tests for `shells`: real Claude Code line shapes, a turn ended with shells running to their ends.

use super::*;
use crate::agents::list::Session;
use serde_json::json;
use valerie_proto::Status;

/// A Bash call, as Claude Code writes it (`run_in_background`, or not for one moved there).
fn call(id: &str, command: &str, background: bool) -> Value {
    json!({"type":"assistant","timestamp":"2026-12-16T16:20:00.000Z","message":{"content":[
        {"type":"tool_use","id":id,"name":"Bash","input":{"command":command,
        "description":"Wait","run_in_background":background}}],"stop_reason":"tool_use"}})
}

/// The call's result: the shell running in the background with this task id.
fn started(id: &str, task: &str, at: &str) -> Value {
    let text = format!(
        "Command running in background with ID: {task}. Output is being written to: \
         /tmp/claude-1000/-p/s1/tasks/{task}.output"
    );
    json!({"type":"user","timestamp":at,"message":{"role":"user","content":[{"type":
        "tool_result","tool_use_id":id,"content":text,"is_error":false}]},
        "toolUseResult":{"stdout":"","stderr":"","interrupted":false,"isImage":false,
        "noOutputExpected":false,"backgroundTaskId":task}})
}

/// The turn's end.
fn end_turn() -> Value {
    json!({"type":"assistant","timestamp":"2026-12-16T16:20:05.000Z","message":{"content":[
        {"type":"text","text":"Both are running."}],"stop_reason":"end_turn"}})
}

/// The shell's task notification, queued, then handed to the agent as a prompt.
fn ended(id: &str, task: &str, status: &str) -> [Value; 2] {
    let note = format!(
        "<task-notification>\n<task-id>{task}</task-id>\n<tool-use-id>{id}</tool-use-id>\n\
         <output-file>/tmp/claude-1000/-p/s1/tasks/{task}.output</output-file>\n<status>{status}\
         </status>\n<summary>Background command \"Wait\" {status} (exit code 0)</summary>\n\
         </task-notification>"
    );
    [
        json!({"type":"queue-operation","operation":"enqueue",
            "timestamp":"2026-12-16T16:21:00.000Z","sessionId":"s1","content":note}),
        json!({"type":"user","timestamp":"2026-12-16T16:21:00.100Z",
            "message":{"role":"user","content":note}}),
    ]
}

fn append(path: &Path, lines: &[Value]) {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    for line in lines {
        writeln!(file, "{line}").unwrap();
    }
}

fn idle(shells: u32) -> Session {
    let at = 1_765_900_000_000_u64;
    let json = format!(r#"{{"pid":1,"cwd":"/","status":"idle","statusUpdatedAt":{at}}}"#);
    let session: Session = serde_json::from_str(&json).unwrap();
    Session { shells, ..session }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("valerie-shells-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("s1.jsonl")
}

#[test]
fn an_agent_is_working_until_its_last_background_shell_ends() {
    let path = scratch("two");
    let mut shells = Shells::default();
    let at = "2026-12-16T16:20:01.000Z";
    append(
        &path,
        &[
            call("toolu_a", "sleep 60", true),
            started("toolu_a", "b1", at),
        ],
    );
    append(
        &path,
        &[
            call("toolu_b", "sleep 90", true),
            started("toolu_b", "b2", at),
        ],
    );
    append(&path, &[end_turn()]);
    let seen = |shells: &mut Shells| {
        let session = idle(shells.count(&path, None));
        let done = crate::usage::done_at(&session);
        (session.shells, session.agent().status, done > 0)
    };
    assert_eq!(
        seen(&mut shells),
        (2, Status::Busy, false),
        "turn ended, 2 run"
    );
    append(&path, &ended("toolu_a", "b1", "completed"));
    assert_eq!(seen(&mut shells), (1, Status::Busy, false), "one ended");
    append(&path, &ended("toolu_b", "b2", "killed"));
    assert_eq!(
        seen(&mut shells),
        (0, Status::Idle, true),
        "both ended: done"
    );
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn asking_wins_over_a_running_shell() {
    let json = r#"{"pid":1,"cwd":"/","status":"waiting","statusUpdatedAt":5}"#;
    let session: Session = serde_json::from_str(json).unwrap();
    let session = Session {
        shells: 2,
        ..session
    };
    assert_eq!(session.agent().status, Status::Waiting);
    assert_eq!(crate::usage::done_at(&session), 0);
}

#[test]
fn a_command_moved_to_the_background_counts_a_monitor_does_not() {
    let path = scratch("moved");
    let mut moved = started("toolu_m", "by86ijw51", "2026-12-16T16:20:01.000Z");
    moved["message"]["content"][0]["content"] = json!(
        "Command did not complete within its \
        600s timeout and was moved to the background (ID: by86ijw51). Output is being written \
        to: /tmp/claude-1000/-p/s1/tasks/by86ijw51.output."
    );
    moved["toolUseResult"]["timedOutAfterMs"] = json!(600_000);
    let monitor = json!({"type":"user","message":{"content":[{"type":"tool_result",
        "tool_use_id":"toolu_w","content":"Monitor started"}]},
        "toolUseResult":{"taskId":"bgoj6n0ii","timeoutMs":600000,"persistent":false}});
    append(
        &path,
        &[call("toolu_m", "cargo test", false), moved, monitor],
    );
    assert_eq!(Shells::default().count(&path, None), 1);
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn shells_of_an_earlier_process_and_half_written_lines_do_not_count() {
    let path = scratch("dead");
    let mut shells = Shells::default();
    append(
        &path,
        &[started("toolu_a", "b1", "2026-12-16T16:20:01.000Z")],
    );
    let restarted = chrono::DateTime::parse_from_rfc3339("2026-12-16T16:30:00Z").unwrap();
    assert_eq!(shells.count(&path, Some(restarted.timestamp() as u64)), 0);
    assert_eq!(shells.count(&path, None), 1);
    // the notification's line still being written: read once it is whole
    let [queued, _] = ended("toolu_a", "b1", "completed");
    let line = format!("{queued}\n");
    let (head, rest) = line.split_at(40);
    std::fs::write(
        &path,
        format!("{}{head}", std::fs::read_to_string(&path).unwrap()),
    )
    .unwrap();
    assert_eq!(shells.count(&path, None), 1);
    let whole = format!("{}{rest}", std::fs::read_to_string(&path).unwrap());
    std::fs::write(&path, whole).unwrap();
    assert_eq!(shells.count(&path, None), 0);
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[tokio::test]
async fn an_idle_agents_transcript_is_watched_for_its_shells_end() {
    let path = scratch("watch");
    append(
        &path,
        &[started("toolu_a", "b1", "2026-12-16T16:20:01.000Z")],
    );
    let mut shells = Shells::default();
    assert_eq!(shells.count(&path, None), 1);
    shells.keep(std::slice::from_ref(&path), vec![path.clone()]);
    append(&path, &ended("toolu_a", "b1", "completed"));
    let woke = tokio::time::timeout(std::time::Duration::from_secs(5), shells.changed());
    assert!(woke.await.is_ok());
    assert_eq!(shells.count(&path, None), 0);
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}
