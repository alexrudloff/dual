//! Where thinking comes from: model servers near and far, and the big labs' own programs, which use a person's subscription.
use crate::Res;
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Clone, Default, Debug)]
pub struct Source {
    pub name: String,
    /// "server", or the program of a subscription: "claude", "codex".
    pub kind: String,
    pub url: String, pub key: String, pub model: String,
    pub off: bool,
    /// The one new agents get first.
    pub main: bool,
    /// Kept in the settings.
    pub kept: bool,
    // What the last check found.
    pub up: bool, pub models: Vec<String>, pub why: String,
}
/// Subscriptions: program, name, how to install it, how to sign in, how to tell that it is signed in.
pub const LABS: [(&str, &str, &str, &str, &str); 2] = [
    ("claude", "Claude", "curl -fsSL https://claude.ai/install.sh | bash", "claude auth login", "claude auth status"),
    ("codex", "ChatGPT (Codex)", "mkdir -p ~/.local/bin && for p in codex-code-mode-host codex; do curl -fsSL https://github.com/openai/codex/releases/latest/download/$p-$(uname -m)-unknown-linux-musl.tar.gz | tar xz -C /tmp && mv /tmp/$p-$(uname -m)-unknown-linux-musl ~/.local/bin/$p || break; done", "codex login", "codex login status"),
];

impl Source {
    pub fn server(url: &str) -> Source {
        let url = url.trim().trim_end_matches('/');
        let host = url.split("://").nth(1).unwrap_or(url).split('/').next().unwrap_or("");
        Source { name: host.into(), kind: "server".into(), url: url.into(), ..Default::default() }
    }
    pub fn local(&self) -> bool {
        let h = self.url.split("://").nth(1).unwrap_or("").split([':', '/']).next().unwrap_or("");
        let n: Vec<u8> = h.split('.').filter_map(|p| p.parse().ok()).collect();
        h == "localhost" || h.ends_with(".local") || (n.len() == 4 && (matches!(n[0], 10 | 127) || (n[0] == 192 && n[1] == 168) || (n[0] == 172 && (16..32).contains(&n[1])) || (n[0] == 100 && (64..128).contains(&n[1]))))
    }
    pub fn ready(&self) -> bool { self.up && !self.off }
    /// Is it there, and what does it offer?
    pub fn check(&mut self) {
        if self.kind != "server" {
            let Some(l) = LABS.iter().find(|l| l.0 == self.kind) else { return };
            let ok = |c: &str| crate::agent::sh(c).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success());
            (self.up, self.why) = if !ok(&format!("command -v {}", l.0)) { (false, "not installed".into()) } else if !ok(&format!("timeout 15 {}", l.4)) { (false, "not signed in".into()) } else { (true, String::new()) };
            return;
        }
        // The address may be given with or without /v1.
        let tries = if self.url.ends_with("/v1") { vec![self.url.clone()] } else { vec![format!("{}/v1", self.url), self.url.clone()] };
        self.up = false;
        for u in tries {
            match http(&format!("{u}/models"), &self.key, None, 4) {
                Ok(v) if v["data"].is_array() => {
                    self.models = v["data"].as_array().into_iter().flatten().filter(|m| m["model_type"].as_str().is_none_or(|t| matches!(t, "llm" | "vlm"))).filter_map(|m| m["id"].as_str().map(String::from)).collect();
                    if !self.models.contains(&self.model) { self.model = self.models.first().cloned().unwrap_or_default(); }
                    (self.url, self.up, self.why) = (u, !self.models.is_empty(), if self.models.is_empty() { "it has no models".into() } else { String::new() });
                    return;
                }
                Ok(_) => self.why = "no model list there".into(),
                Err(e) => self.why = e.to_string(),
            }
        }
    }
}

/// What went wrong on the way, for people.
pub fn plain(e: ureq::Error) -> String {
    let t = e.to_string();
    let l = t.to_lowercase();
    if l.contains("refused") || l.contains("unreachable") { "nothing answers there".into() } else if l.contains("timeout") || l.contains("timed out") { "it takes too long to answer".into() } else if l.contains("lookup") || l.contains("host not found") { "there is no such address".into() } else { t }
}
pub fn http(url: &str, key: &str, body: Option<&Value>, secs: u64) -> Res<Value> {
    let auth = format!("Bearer {}", if key.is_empty() { "none" } else { key });
    let t = Some(Duration::from_secs(secs));
    let mut r = match body {
        Some(b) => ureq::post(url).config().timeout_global(t).http_status_as_error(false).build().header("authorization", &auth).send_json(b),
        None => ureq::get(url).config().timeout_global(t).http_status_as_error(false).build().header("authorization", &auth).call(),
    }.map_err(plain)?;
    let (code, t) = (r.status(), r.body_mut().read_to_string()?);
    if matches!(code.as_u16(), 401 | 403) { return Err("it needs a key".into()) }
    if !code.is_success() { return Err(format!("{} {}", code.as_u16(), t.chars().take(300).collect::<String>()).into()) }
    Ok(serde_json::from_str(&t)?)
}

pub fn saved() -> String { std::fs::read_to_string(file()).unwrap_or_default() }
fn file() -> String { std::env::var("HOME").unwrap_or_default() + "/.config/dual/models.json" }

/// What the person has given, and the subscriptions there are; all checked. Nothing is looked for: a new machine knows of no server.
pub fn find() -> Vec<Source> {
    let saved: Value = serde_json::from_str(&saved()).unwrap_or_default();
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let mut all: Vec<Source> = saved.as_array().into_iter().flatten().map(|v| Source { name: if v["kind"] == "server" { Source::server(&s(v, "url")).name } else { s(v, "name") }, kind: s(v, "kind"), url: s(v, "url"), key: s(v, "key"), model: s(v, "model"), off: v["off"] == true, main: v["main"] == true, kept: true, ..Default::default() }).collect();
    let mut add = |src: Source| if !all.iter().any(|a| a.kind == src.kind && a.url.trim_end_matches("/v1") == src.url.trim_end_matches("/v1")) { all.push(src) };
    for l in LABS { add(Source { name: l.1.into(), kind: l.0.into(), kept: true, ..Default::default() }); }
    let checks: Vec<_> = all.into_iter().map(|mut s| std::thread::spawn(move || { s.check(); s })).collect();
    checks.into_iter().filter_map(|t| t.join().ok()).filter(|s| s.kept || s.up).collect()
}
pub fn save(all: &[Source]) -> Res<()> {
    let v: Vec<Value> = all.iter().filter(|s| s.kept).map(|s| json!({ "name": s.name, "kind": s.kind, "url": s.url, "key": s.key, "model": s.model, "off": s.off, "main": s.main })).collect();
    crate::settings::keep(&file(), &json!(v))
}
