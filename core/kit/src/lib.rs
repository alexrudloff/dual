//! What every app here is built on: a window in the look of this computer, parts that agents and people can work, a place to save, agents to ask, and a list of what the app can do, which anything on this computer can call without a window.
//! Apps are built from source again and again as they and this change, so what is public here is only ever added to: `examples/all.rs` uses all of it and has to go on compiling.
mod can; mod data; mod look; mod parts; mod window;
pub use can::{Can, Given};
pub use data::*;
pub use look::*;
pub use parts::*;
pub use window::run;
pub use egui::{self, Align, Color32, Key, Layout, RichText, ScrollArea, Sense, TextEdit, Ui};
pub use serde::{self, de::DeserializeOwned, Deserialize, Serialize};
pub use serde_json::{self, json, Value};
use std::{io::{BufRead, Write}, path::PathBuf, sync::mpsc};

pub trait App {
    /// The window, drawn anew for every frame.
    fn ui(&mut self, ui: &mut Ui);
    /// What agents, scripts and other apps can have it do, without the window. See `Can::on`.
    fn can(&mut self, can: &mut Can) { let _ = can; }
}

/// The name of this app: its folder in ~/apps.
fn id() -> String { std::env::current_exe().ok().and_then(|p| Some(p.file_name()?.to_string_lossy().trim_end_matches(" (deleted)").to_string())).unwrap_or("app".into()) }
fn trying() -> bool { std::env::var_os("DUAL_TRY").is_some() }
/// The name, or that of the copy an agent tries.
fn copy() -> String { id() + if trying() { ".try" } else { "" } }
fn folder() -> PathBuf { PathBuf::from(std::env::var("HOME").unwrap_or("/tmp".into())).join(".local/share/apps").join(copy()) }
fn store(name: &str) -> PathBuf { folder().join(format!("{name}.json")) }
/// What was saved under this name, or the default. What does not fit the type any more is put aside, not lost.
pub fn load<T: DeserializeOwned + Default>(name: &str) -> T {
    let Ok(b) = std::fs::read(store(name)) else { return T::default() };
    serde_json::from_slice(&b).unwrap_or_else(|e| { eprintln!("{name}: {e}"); let _ = std::fs::write(folder().join(format!("{name}.lost")), format!("{e}\n{}", String::from_utf8_lossy(&b))); T::default() })
}
/// How often something was saved.
pub(crate) static SAVED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
pub fn save<T: Serialize>(name: &str, v: &T) {
    SAVED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let p = store(name);
    let _ = std::fs::create_dir_all(p.parent().unwrap());
    let t = p.with_extension("new");
    if serde_json::to_vec_pretty(v).is_ok_and(|b| std::fs::write(&t, b).is_ok()) { let _ = std::fs::rename(t, p); }
}

/// Work done beside the window. Look at `get` on every frame; the window wakes up when it is there.
pub struct Work<T>(mpsc::Receiver<T>, Option<T>);
impl<T> Work<T> { pub fn get(&mut self) -> Option<&T> { if self.1.is_none() { self.1 = self.0.try_recv().ok(); } self.1.as_ref() } }
pub fn work<T: Send + 'static>(ui: &Ui, f: impl FnOnce() -> T + Send + 'static) -> Work<T> {
    let ((tx, rx), ctx) = (mpsc::channel(), ui.ctx().clone());
    std::thread::spawn(move || { let _ = tx.send(f()); ctx.request_repaint(); });
    Work(rx, None)
}
/// One line to the desktop, and its answer.
fn tell(v: Value) -> Result<Value, Box<dyn std::error::Error>> {
    let mut s = std::net::TcpStream::connect("127.0.0.1:7778")?;
    writeln!(s, "{v}")?;
    let mut l = String::new(); std::io::BufReader::new(s).read_line(&mut l)?;
    Ok(serde_json::from_str(&l)?)
}
/// Any tool of this computer, the same ones agents have: `tool("schedule", json!({"do": "add", "what": "...", "when": "daily 08:00"}))`. What takes longer goes in `work`.
pub fn tool(name: &str, mut args: Value) -> Result<String, String> {
    args["as"] = json!(copy());
    let v = tell(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } })).map_err(|e| e.to_string())?;
    let r = &v["result"];
    let t = r["content"][0]["text"].as_str().or(v["error"]["message"].as_str()).unwrap_or("").to_string();
    if r["isError"] == false { Ok(t) } else { Err(t) }
}
/// An agent does this and answers. It can use the whole computer: files, the network, other apps.
pub fn ask(ui: &Ui, text: impl Into<String>) -> Work<Result<String, String>> {
    let text = text.into();
    work(ui, move || {
        let v = tell(json!({ "cmd": "ask", "from": id(), "text": text })).map_err(|e| e.to_string())?;
        match v["error"].as_str() { Some(e) => Err(e.into()), None => Ok(v["result"].as_str().unwrap_or("").into()) }
    })
}
