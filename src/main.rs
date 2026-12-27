//! Local operator CLI. This is a trusted host example, never a public service.
use serde_json::{Value, json};
use shushu::{
    Event, Result, Role,
    journal::{self, Journal},
};
use std::{
    env,
    io::{self, Read, Write},
    path::Path,
    process::ExitCode,
};

const HELP: &str = "Shushu Harness³ · reference CLI
  shushu catalog
  shushu demo
  shushu replay JOURNAL [TRUSTED_HEAD]
  shushu append JOURNAL EXPECTED_HEAD human|agent|witness   < EVENT.json
  shushu recall JOURNAL TRUSTED_HEAD NOW TAG,TAG [--ideas]
  shushu policy
Use root as the expected head on first append. One private file per audience.
The host validates identity, clock and source access. No operation delivers messages.";

fn demo() -> Result<Value> {
    let j = Journal::replay(include_bytes!("../samples/journey.jsonl").as_slice())?;
    let tags = journal::parse_tags("delivery")?;
    let denied: Event =
        serde_json::from_str(include_str!("../samples/denied.json")).map_err(|_| "bad fixture")?;
    let mut replay = Journal::replay(include_bytes!("../samples/journey.jsonl").as_slice())?;
    let reason = replay
        .step(Role::Agent, j.head(), &denied)
        .err()
        .ok_or("revoked permission was reused")?;
    Ok(json!({"task":j.state().view()["tasks"]["brief1"]["phase"],
        "events":j.state().view()["events"],"head":j.head(),
        "active":j.state().recall(16,&tags,false,6)?,
        "with_ideas":j.state().recall(16,&tags,true,6)?,
        "rejected_attempt":reason,"outbound_actions":0}))
}
fn read_event() -> Result<Event> {
    let mut bytes = Vec::new();
    io::stdin()
        .take(journal::MAX_EVENT as u64 + 2)
        .read_to_end(&mut bytes)
        .map_err(|_| "read failed")?;
    if bytes.len() > journal::MAX_EVENT + 1 {
        return Err("input too long");
    }
    serde_json::from_slice(&bytes).map_err(|_| "invalid event")
}
fn run(args: &[String]) -> Result<Value> {
    let fields: Vec<_> = args.iter().map(String::as_str).collect();
    match fields.as_slice() {
        ["catalog"] => serde_json::from_str(include_str!("../agent-manifest.json"))
            .map_err(|_| "invalid catalog"),
        ["demo"] => demo(),
        ["policy"] => {
            Ok(Journal::replay(include_bytes!("../samples/policy.jsonl").as_slice())?.view())
        }
        ["replay", p] => Ok(journal::load(Path::new(p), None)?.view()),
        ["replay", p, head] => Ok(journal::load(Path::new(p), Some(head))?.view()),
        ["append", p, head, via] => {
            let via = match *via {
                "human" => Role::Human,
                "agent" => Role::Agent,
                "witness" => Role::Witness,
                _ => return Err("invalid role"),
            };
            let event = read_event()?;
            let journal = journal::append(Path::new(p), via, head, &event)?;
            Ok(json!({"id":event.id,"head":journal.head()}))
        }
        ["recall", p, head, at, tags, rest @ ..] => {
            let ideas = match rest {
                [] => false,
                ["--ideas"] => true,
                _ => return Err("unknown option"),
            };
            let journal = journal::load(Path::new(p), Some(head))?;
            let hits = journal.state().recall(
                at.parse().map_err(|_| "invalid time")?,
                &journal::parse_tags(tags)?,
                ideas,
                6,
            )?;
            Ok(json!({"head":journal.head(),"hits":hits}))
        }
        _ => Err("unknown command or wrong argument count, see --help"),
    }
}
fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.is_empty() || args == ["--help"] || args == ["-h"] {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    if args == ["--version"] {
        println!("shushu {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    match run(&args) {
        Ok(value) => {
            if writeln!(io::stdout().lock(), "{value}").is_ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err(e) => {
            eprintln!("{}", json!({"error":e}));
            ExitCode::from(2)
        }
    }
}
