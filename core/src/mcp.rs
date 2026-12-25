//! For programs outside: the same tools over MCP, and tools to run this computer's agents.
use crate::{agent::{cut, log_file, trace_file, Hub, Is, SYSTEM}, models::Source, tools::{tools, PNG}, Res};
use serde_json::{json, Value};
use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

impl Hub {
    /// The model server or subscription somebody means: by name, address, program or model.
    pub fn source(&self, what: &str) -> Res<Source> {
        let (all, l) = (self.sources.lock().unwrap(), what.trim().trim_end_matches('/').to_lowercase());
        let of = |s: &&Source| [&s.name, &s.url, &s.kind, &s.model].iter().any(|x| x.to_lowercase() == l) || s.url.to_lowercase() == format!("{l}/v1");
        all.iter().find(of).or_else(|| all.iter().find(|s| s.name.to_lowercase().contains(&l) || s.models.iter().any(|m| m.to_lowercase() == l))).cloned().ok_or_else(|| format!("no model server {what:?}; `agents` lists them").into())
    }
    /// What programs outside can do besides using the computer: run its agents, as a person does on the panel.
    pub fn model(&self, m: &str) -> Res<Option<Source>> {
        if m.is_empty() { return Ok(None) }
        let mut f = self.source(m)?;
        if let Some(x) = f.models.iter().find(|x| x.eq_ignore_ascii_case(m)) { f.model = x.clone(); }
        if !f.ready() { return Err(format!("{} is not ready: {}", f.name, if f.off { "it is turned off" } else { &f.why }).into()) }
        Ok(Some(f))
    }
    /// Take what happened since then off the record; since 0 is all of it.
    pub fn forget(&self, since: f64) -> Res<()> {
        let mut all = self.traces.lock().unwrap();
        all.retain(|t| t.at < since);
        let f = trace_file();
        if since <= 0.0 { let _ = std::fs::remove_file(f.clone() + ".old"); }
        let old = std::fs::read_to_string(&f).unwrap_or_default();
        std::fs::write(&f, old.lines().filter(|l| serde_json::from_str::<Value>(l).is_ok_and(|v| v["at"].as_f64().unwrap_or(0.0) < since)).map(|l| format!("{l}\n")).collect::<String>())?;
        drop(all); self.poke(); Ok(())
    }
    pub fn manage(self: &Arc<Self>, tool: &str, a: &Value) -> Res<String> {
        let s = |k: &str| a[k].as_str().unwrap_or("").trim();
        let need = |k: &str| if s(k).is_empty() { Err(format!("`{k}` is missing")) } else { Ok(s(k)) };
        let model = |m: &str| self.model(m);
        match (tool, s("do")) {
            ("traces", _) => {
                let words: Vec<String> = s("find").to_lowercase().split_whitespace().map(String::from).collect();
                let n = a["limit"].as_u64().unwrap_or(40).clamp(1, 400) as usize;
                let all = self.traces.lock().unwrap();
                let v: Vec<String> = all.iter().rev().filter(|t| (s("who").is_empty() || t.who.eq_ignore_ascii_case(s("who"))) && (s("kind").is_empty() || t.kind == s("kind")) && t.has(&words)).take(n)
                    .map(|t| format!("{} {} {} {}{}", crate::view::clock_at(t.at as i64, c"%Y-%m-%d %H:%M:%S"), t.who, t.kind, t.what, if a["full"] == true && !t.more.is_empty() { format!("\n{}\n", t.more) } else { String::new() })).collect();
                Ok(if v.is_empty() { "nothing found".into() } else { v.join("\n") })
            }
            ("agents", _) if !s("name").is_empty() => {
                let all = self.agents.lock().unwrap();
                let g = all.get(s("name")).ok_or("no agent by that name")?;
                let log = std::fs::read_to_string(log_file(s("name"))).unwrap_or_default();
                let from = log.char_indices().rev().nth(12_000).map_or(0, |i| i.0);
                Ok(format!("{} is {:?} on {} {}\ntask: {}\nnow: {}\nresult: {}\n\nlast part of the log:\n{}", s("name"), g.is, g.src.name, g.src.model, g.task, g.doing, g.result, &log[from..]))
            }
            ("agents", _) => {
                let kept = self.book.lock().unwrap().agents.clone();
                let agents: Vec<Value> = self.agents.lock().unwrap().iter().map(|(n, g)| json!({ "name": n, "kept": kept.iter().any(|k| k.name == *n), "about": kept.iter().find(|k| k.name == *n).map_or("", |k| &k.about), "state": format!("{:?}", g.is).to_lowercase(), "task": cut(g.task.lines().next().unwrap_or(""), 200), "doing": if g.is == Is::Working { g.doing.as_str() } else { "" }, "result": cut(&g.result, 500), "model": g.src.model, "on": g.src.name, "team_of": g.boss, "tokens_read": g.tokens.0, "tokens_written": g.tokens.1 })).collect();
                let models: Vec<Value> = self.sources.lock().unwrap().iter().map(|s| json!({ "name": s.name, "kind": if s.kind == "server" { "server" } else { "subscription" }, "url": s.url, "ready": s.ready(), "off": s.off, "first": s.main, "problem": s.why, "model": s.model, "models": s.models, "has_key": !s.key.is_empty() })).collect();
                Ok(serde_json::to_string_pretty(&json!({ "agents": agents, "models": models }))?)
            }
            ("agent", "start" | "tell") => {
                let tell = s("do") == "tell";
                if tell && !self.agents.lock().unwrap().contains_key(need("name")?) { return Err(format!("no agent {}", s("name")).into()) }
                let n = self.request(tell.then(|| s("name")), model(s("model"))?, need("text")?, "")?;
                if a["wait"] == true { self.wait(&n, 3600) } else { Ok(format!("{n} is on it")) }
            }
            ("agent", "keep") => {
                let n = need("name")?;
                let old = self.book.lock().unwrap().agents.iter().find(|k| k.name.eq_ignore_ascii_case(n)).cloned();
                if !s("model").is_empty() { self.source(s("model"))?; }
                let k = crate::jobs::Kept { name: old.as_ref().map_or(n.to_string(), |k| k.name.clone()), about: if s("text").is_empty() { old.as_ref().map_or(String::new(), |k| k.about.clone()) } else { s("text").into() }, model: if a["model"].is_string() { s("model").into() } else { old.as_ref().map_or(String::new(), |k| k.model.clone()) } };
                self.keep(&old.map_or(String::new(), |k| k.name), k)?; Ok(format!("{n} is kept"))
            }
            ("agent", "dismiss") => { self.dismiss(need("name")?)?; Ok("gone; its notes are still in ~/agents".into()) }
            ("phone", "telegram") => { self.bot(s("value"))?; let p = self.book.lock().unwrap().phone.clone(); Ok(if p.bot.is_empty() { "off".into() } else { format!("send {} to @{} on Telegram to connect", p.code, p.bot) }) }
            ("phone", "ntfy") => { let mut b = self.book.lock().unwrap(); b.phone.ntfy = s("value").into(); b.save()?; drop(b); self.poke(); Ok("ok".into()) }
            ("phone", "test") => self.tell("", "This is a test. Your agents can reach you here."),
            ("agent", "wait") => self.wait(need("name")?, a["timeout_s"].as_u64().unwrap_or(600)),
            ("agent", "stop") => { let n = need("name")?; if !self.agents.lock().unwrap().contains_key(n) { return Err(format!("no agent {n}").into()) } self.stop(n); Ok(format!("stopping {n}")) }
            ("model", "add") => { let u = need("server")?; if !u.starts_with("http") { return Err("`server` must be an address such as http://host:8000/v1".into()) } self.change(&("server".into(), u.into()), "add", s("value"))?; self.refresh(); let f = self.source(u)?; Ok(if f.up { format!("added {}, using {}", f.name, f.model) } else { format!("added {}, but it does not answer: {}", f.name, f.why) }) }
            ("model", w @ ("remove" | "on" | "off" | "first" | "key" | "use")) => {
                let f = self.source(need("server")?)?;
                if w == "use" && !f.models.iter().any(|m| m == s("value")) { return Err(format!("it has {}", f.models.join(", ")).into()) }
                let what = match w { "first" if f.main => return Ok("ok".into()), "off" if f.off => return Ok("ok".into()), "first" => "main".to_string(), "use" => format!("model {}", s("value")), w => w.into() };
                self.change(&(f.kind, f.url), &what, s("value"))?;
                if w == "key" { self.refresh(); }
                self.poke(); Ok("ok".into())
            }
            _ => Err("`do` is missing or unknown".into()),
        }
    }
    pub fn mcp(self: &Arc<Self>, q: &Value, me: &mut String) -> Option<Value> {
        let r: Res<Value> = match q["method"].as_str().unwrap_or("") {
            "initialize" => { if me.is_empty() { *me = q["params"]["clientInfo"]["name"].as_str().unwrap_or("guest").chars().take(20).collect(); }
                Ok(json!({ "protocolVersion": q["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"), "capabilities": { "tools": {} }, "serverInfo": { "name": "dual", "version": "0.1" }, "instructions": SYSTEM.replace("{name}", me) + &crate::skills::known() + &crate::workshop::known() })) }
            // Since version 2026-07-28 there is no `initialize`; a client may ask this first.
            "server/discover" => Ok(json!({ "supportedVersions": ["2026-07-28"], "capabilities": { "tools": {} }, "_meta": { "io.modelcontextprotocol/serverInfo": { "name": "dual", "version": "0.1" } }, "instructions": SYSTEM.replace("{name}", if me.is_empty() { "guest" } else { me }) + &crate::skills::known() + &crate::workshop::known(), "ttlMs": 0, "cacheScope": "private" })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tools().into_iter().chain(managing()).chain(crate::workshop::as_tools()).map(|mut t| { t["inputSchema"]["properties"]["as"] = json!({ "type": "string", "description": "Who is working, if this connection serves several agents. Each gets a cursor of its own." }); t }).collect::<Vec<_>>() })),
            "tools/call" => {
                let (tool, a) = (q["params"]["name"].as_str().unwrap_or(""), &q["params"]["arguments"]);
                let client = q["params"]["_meta"]["io.modelcontextprotocol/clientInfo"]["name"].as_str().unwrap_or("guest").chars().take(20).collect::<String>();
                let who = a["as"].as_str().unwrap_or(if me.is_empty() { &client } else { me }).to_string();
                if !self.agents.lock().unwrap().contains_key(&who) { let _ = self.inbox.send((json!({ "cmd": "hello", "actor": who }), std::sync::mpsc::channel().0)); }
                let r = self.work(&who, tool, a);
                let (t, bad) = match r { Ok(t) => (t, false), Err(e) => (e.to_string(), true) };
                Ok(json!({ "content": [if let Some(p) = t.strip_prefix(PNG) { json!({ "type": "image", "data": p, "mimeType": "image/png" }) } else { json!({ "type": "text", "text": cut(&t, 40_000) }) }], "isError": bad }))
            }
            m => Err(format!("no method {m}").into()),
        };
        if q["id"].is_null() { return None }
        Some(match r { Ok(mut v) => { v["resultType"] = json!("complete"); if q["method"] == "tools/list" { (v["ttlMs"], v["cacheScope"]) = (json!(60_000), json!("private")); } json!({ "jsonrpc": "2.0", "id": q["id"], "result": v }) } Err(e) => json!({ "jsonrpc": "2.0", "id": q["id"], "error": { "code": -32601, "message": e.to_string() } }) })
    }
}

/// The tools for running the agents themselves; only for programs that come in over MCP.
pub fn managing() -> Vec<Value> {
    let s = |d: &str| json!({ "type": "string", "description": d });
    let t = |name: &str, d: &str, p: Value, need: &[&str]| json!({ "name": name, "description": d, "inputSchema": { "type": "object", "properties": p, "required": need } });
    vec![
        t("agents", "List this computer's own agents (state, task, result) and the model servers and subscriptions they think with. With a name: everything about that agent, and its log.", json!({ "name": s("") }), &[]),
        t("traces", "Search the record of everything agents and people did here, also in earlier sessions, newest first: tasks, thoughts, actions, results and failures. Good for finding out how something was done before.", json!({ "find": s("Words that must all occur"), "who": s("Only this agent"), "kind": { "type": "string", "enum": ["started", "told", "thought", "did", "failed", "done", "stopped"] }, "limit": { "type": "integer" }, "full": { "type": "boolean", "description": "Also the full input and output" } }), &[]),
        t("agent", "Run this computer's own agents. start: a new one for `text`; tell: more for one that is working or done; wait: until it is done, and get its answer; stop: it and its team; keep: make or change one that stays, with a name, a purpose and notes of its own; dismiss: let such a one go.", json!({ "do": { "type": "string", "enum": ["start", "tell", "wait", "stop", "keep", "dismiss"] }, "name": s("Which agent; not for start"), "text": s("The task or message; for keep, what the agent is for"), "model": s("Model, model server or subscription for a new agent; default the first choice"), "wait": { "type": "boolean", "description": "Return its answer instead of returning at once" }, "timeout_s": { "type": "integer", "description": "For wait; default 600" } }), &["do"]),
        t("phone", "How agents reach the person when away. telegram: connect a bot by its token (empty: off); ntfy: a topic; test: send a message.", json!({ "do": { "type": "string", "enum": ["telegram", "ntfy", "test"] }, "value": s("") }), &["do"]),
        t("model", "Change the model servers and subscriptions agents think with. add: an OpenAI-style server by address, with its key as `value` if it needs one; use: pick its model; first: the first choice for new agents; key; on; off; remove.", json!({ "do": { "type": "string", "enum": ["add", "use", "first", "key", "on", "off", "remove"] }, "server": s("Address or name"), "value": s("The key or the model") }), &["do", "server"]),
    ]
}

/// Not `io::copy`: between a socket and a pipe that uses splice(2), which keeps the pipe locked while it waits for more,
/// and whoever reads the other end hangs in the kernel.
pub fn pour(mut from: impl Read, mut to: impl std::io::Write) -> std::io::Result<()> {
    let mut b = [0; 1 << 16];
    loop { let n = from.read(&mut b)?; if n == 0 { return Ok(()) } to.write_all(&b[..n])?; to.flush()?; }
}

/// `dual mcp NAME`: MCP over stdin and stdout, for a program on this machine.
pub fn bridge(name: &str) -> Res<()> {
    let mut s = std::net::TcpStream::connect("127.0.0.1:7778")?;
    std::io::Write::write_all(&mut s, format!("{}\n", json!({ "cmd": "am", "name": name })).as_bytes())?;
    let back = s.try_clone()?;
    std::thread::spawn(move || { let _ = pour(back, std::io::stdout()); std::process::exit(0) });
    pour(std::io::stdin(), &s)?;
    s.shutdown(std::net::Shutdown::Write)?;
    std::thread::sleep(Duration::from_secs(600)); // until the last answer has gone out
    Ok(())
}
