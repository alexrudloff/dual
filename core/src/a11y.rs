//! Reading and operating any app by its contents, through AT-SPI (what screen readers use). GTK, Qt,
//! Chromium and Electron all implement it, so nothing here knows about any particular app.
use crate::Res;
use futures_util::future::{join_all, BoxFuture};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;
use zbus::{zvariant::{DynamicType, Type}, OwnedObjectPath, OwnedVariant};

const ACC: &str = "org.a11y.atspi.Accessible";
const ACTION: &str = "org.a11y.atspi.Action";
const TEXT: &str = "org.a11y.atspi.Text";
const EDIT: &str = "org.a11y.atspi.EditableText";
const VALUE: &str = "org.a11y.atspi.Value";
const COMPONENT: &str = "org.a11y.atspi.Component";
#[derive(Default, Clone, Copy)]
pub struct Rect { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }
/// Containers with more children than this (big tables, long lists) are only sampled.
const WIDE: usize = 300;
const MAX_NODES: usize = 4000;

pub type Ref = (String, OwnedObjectPath); // bus name, object

#[derive(Default)]
struct Ids { next: u32, by_ref: HashMap<Ref, u32>, by_id: HashMap<u32, Ref> }

pub struct A11y { conn: zbus::Connection, ids: Mutex<Ids>, of: Mutex<HashMap<u32, Ref>> } // of: which top-level element is which window

/// Apps ask here where to describe themselves: on the bus they are already on.
struct Bus(String);
#[zbus::interface(name = "org.a11y.Bus")]
impl Bus { fn get_address(&self) -> &str { &self.0 } }
/// Some apps build their description only if somebody reads it.
struct Status;
#[zbus::interface(name = "org.a11y.Status")]
impl Status { #[zbus(property)] fn is_enabled(&self) -> bool { true } #[zbus(property)] fn screen_reader_enabled(&self) -> bool { false } }

pub struct Node {
    pub id: u32,
    pub role: String,
    pub name: String,
    pub text: Option<String>,
    pub value: Option<f64>,
    pub state: u64,
    pub ifaces: Vec<String>,
    pub r: Rect,
    pub more: usize, // children not listed
    pub options: Vec<(Option<(Ref, i32)>, String)>, // choices of a combo box: (container, index), name
    pub kids: Vec<Node>,
}

const STATES: [(u32, &str); 8] = [(4, "checked"), (7, "editable"), (10, "expanded"), (12, "focused"),
    (16, "modal"), (20, "pressed"), (23, "selected"), (1, "active")];

impl Node {
    pub fn is(&self, bit: u32) -> bool { self.state & (1 << bit) != 0 }
    pub fn has(&self, iface: &str) -> bool { self.ifaces.iter().any(|i| i == iface) }
    pub fn toggle(&self) -> bool { matches!(self.role.as_str(), "check box" | "check menu item" | "toggle button" | "switch") }
    fn enabled(&self) -> bool { self.is(24) || self.is(8) }

    /// Worth a line of its own: something with words on it, or something you can operate.
    fn interesting(&self) -> bool {
        let words = !self.name.is_empty() || self.text.as_ref().is_some_and(|t| !t.trim_matches(['\u{fffc}', ' ', '\n']).is_empty());
        let box_ = matches!(self.role.as_str(), "panel" | "filler" | "section" | "generic" | "scroll pane" | "viewport"
            | "split pane" | "static" | "inline text box" | "redundant object" | "unknown" | "separator" | "scroll bar");
        (words && !matches!(self.role.as_str(), "inline text box" | "static")) || (self.has(ACTION) && !box_) || self.is(7) || self.more > 0
    }

    /// Positions are the element's middle in its window, as `click` takes them.
    pub fn line(&self) -> String {
        let q = |s: &str| {
            let t: String = s.chars().take(200).collect();
            format!("{:?}{}", t, if s.chars().count() > 200 { "…" } else { "" })
        };
        let mut l = format!("{} {}", self.id, self.role);
        if !self.name.is_empty() { l += &format!(" {}", q(&self.name)); }
        if let Some(t) = self.text.as_ref().filter(|t| self.role != "terminal" && **t != self.name && self.is(7) || !t.trim_matches(['\u{fffc}', ' ', '\n']).is_empty()) {
            // \u{fffc} stands for a child element, which has its own line.
            l += &format!(" text={}", q(t.replace('\u{fffc}', " ").trim_matches(if self.is(7) { '\0' } else { ' ' })));
        }
        if let Some(v) = self.value { l += &format!(" value={v}"); }
        for (b, n) in STATES { if self.is(b) && n != "active" { l += &format!(" {n}"); } }
        if !self.enabled() { l += " disabled"; }
        if self.r.w > 0 { l += &format!(" @{},{}", self.r.x + self.r.w / 2, self.r.y + self.r.h / 2); }
        if !self.options.is_empty() { l += &format!(" options={:?}", self.options.iter().take(40).map(|o| o.1.as_str()).collect::<Vec<_>>()); }
        if self.more > 0 { l += &format!(" (+{} children not listed)", self.more); }
        l
    }

    /// What is at this place in the window.
    pub fn at(&self, x: i32, y: i32) -> Option<&Node> {
        let r = &self.r;
        self.kids.iter().filter_map(|k| k.at(x, y)).min_by_key(|n| n.r.w * n.r.h).or_else(|| (self.interesting() && !self.wrapper() && x >= r.x && y >= r.y && x < r.x + r.w && y < r.y + r.h).then_some(self))
    }
    fn says(&self, s: &str) -> bool { self.name == s || self.text.as_deref() == Some(s) || self.kids.iter().any(|k| k.says(s)) }

    /// Elements with this name that can be set or pressed: an exact match, else one that contains it.
    pub fn named(&self, name: &str, set: bool) -> Vec<u32> {
        fn go<'a>(n: &'a Node, set: bool, out: &mut Vec<&'a Node>) {
            let ok = if set { n.toggle() || n.is(7) || !n.options.is_empty() || n.has(VALUE) } else { n.is(11) || n.has(ACTION) };
            if ok && n.enabled() && !matches!(n.role.as_str(), "label" | "paragraph" | "static" | "inline text box" | "table row" | "table cell") { out.push(n); }
            for k in &n.kids { go(k, set, out); }
        }
        let (mut all, want) = (vec![], name.trim().to_lowercase());
        go(self, set, &mut all);
        let mut hit: Vec<&Node> = all.iter().filter(|n| n.name.to_lowercase() == want).copied().collect();
        if hit.is_empty() { hit = all.into_iter().filter(|n| n.name.to_lowercase().contains(&want)).collect(); }
        // A field without a name goes by the words before it, as in "Name: [    ]".
        if hit.is_empty() && set {
            fn label<'a>(n: &'a Node, want: &str) -> Option<&'a Node> { if n.role == "label" && n.name.to_lowercase().trim_end_matches([':', ' ']) == want { Some(n) } else { n.kids.iter().find_map(|k| label(k, want)) } }
            if let Some(l) = label(self, want.trim_end_matches([':', ' '])) {
                let mut all = vec![]; go(self, set, &mut all);
                let mid = |r: &Rect| r.y + r.h / 2;
                hit = all.into_iter().filter(|n| n.name.is_empty() && n.r.x > l.r.x && (mid(&n.r) - mid(&l.r)).abs() < 14).min_by_key(|n| n.r.x).into_iter().collect();
            }
        }
        // A button and the picture on it may share a name: the one that takes focus is the control.
        if hit.len() > 1 && hit.iter().any(|n| n.is(11)) { hit.retain(|n| n.is(11)); }
        hit.iter().map(|n| n.id).collect()
    }

    fn any_interesting(&self) -> bool { self.interesting() || self.kids.iter().any(|k| k.any_interesting()) }

    /// Only holds other elements and says nothing they do not. Every line costs the reader time.
    fn wrapper(&self) -> bool {
        let words = if self.name.is_empty() { self.text.as_deref().unwrap_or("") } else { &self.name };
        let words = words.trim_matches(['\u{fffc}', ' ', '\n']);
        matches!(self.role.as_str(), "table row" | "table cell" | "paragraph" | "label" | "form" | "list" | "list item" | "table")
            && self.kids.iter().any(|k| k.any_interesting()) && (words.trim().is_empty() || self.kids.iter().any(|k| k.says(words)))
    }

    /// One line per interesting node, indented by its interesting ancestors.
    pub fn print(&self, find: &str, depth: usize, out: &mut Vec<String>) {
        let show = self.interesting() && !self.wrapper();
        if show {
            let l = self.line();
            if find.is_empty() { out.push("  ".repeat(depth) + &l); }
            else if l.to_lowercase().contains(find) { out.push(l); }
        }
        if self.role == "terminal" {
            // As a person sees it: line by line.
            for l in self.text.as_deref().unwrap_or("").trim_end().lines() {
                if find.is_empty() || l.to_lowercase().contains(find) { out.push(format!("{}| {}", "  ".repeat(depth), l.trim_end())); }
            }
        }
        for k in &self.kids { k.print(find, depth + show as usize, out); }
    }
}

impl A11y {
    /// The apps of one desktop, by its message bus.
    pub fn start(bus: &str) -> Res<A11y> {
        zbus::block_on(async {
            // A hung app must not hang its agent.
            let conn = zbus::connection::Builder::address(bus).method_timeout(Duration::from_secs(3))
                .serve_at("/org/a11y/bus", Bus(bus.into())).serve_at("/org/a11y/bus", Status).name("org.a11y.Bus").build().await?;
            Ok(A11y { conn, ids: Mutex::default(), of: Mutex::default() })
        })
    }

    async fn call<B, R>(&self, n: &Ref, iface: &str, method: &str, body: &B) -> Res<R>
    where B: serde::Serialize + DynamicType + Sync, R: serde::de::DeserializeOwned + Type {
        let m = self.conn.call_method(Some(n.0.as_str()), n.1.as_str(), Some(iface), method, body).await?;
        Ok(m.body().deserialize::<R>()?)
    }

    async fn prop<T: TryFrom<OwnedVariant>>(&self, n: &Ref, iface: &str, name: &str) -> Option<T> {
        let v: OwnedVariant = self.call(n, "org.freedesktop.DBus.Properties", "Get", &(iface, name)).await.ok()?;
        T::try_from(v).ok()
    }

    fn id(&self, n: &Ref) -> u32 {
        let mut ids = self.ids.lock().unwrap();
        if let Some(i) = ids.by_ref.get(n) { return *i }
        ids.next += 1;
        let i = ids.next;
        ids.by_ref.insert(n.clone(), i);
        ids.by_id.insert(i, n.clone());
        i
    }

    /// What it is. Rust apps (AccessKit) know only the number.
    async fn role(&self, n: &Ref) -> Res<String> {
        if let Ok(r) = self.call::<_, String>(n, ACC, "GetRoleName", &()).await { return Ok(r) }
        Ok(match self.call::<_, u32>(n, ACC, "GetRole", &()).await? {
            7 => "check box", 8 => "check menu item", 11 => "combo box", 16 => "dialog", 19 => "file chooser", 23 | 69 => "frame", 27 => "image", 29 | 73 => "label", 31 => "list", 32 => "list item", 33 => "menu", 34 => "menu bar", 35 => "menu item",
            37 => "page tab", 38 => "page tab list", 40 => "password text", 42 => "progress bar", 43 => "push button", 44 => "radio button", 48 => "scroll bar", 49 => "scroll pane", 51 => "slider", 52 => "spin button", 55 => "table", 56 => "table cell",
            60 => "terminal", 61 | 79 => "text", 62 => "toggle button", 65 => "tree", 83 => "heading", 88 => "link", 116 => "static", _ => "panel",
        }.into())
    }

    /// Everything about one element except its children; also returns how many it has.
    async fn node(&self, n: &Ref) -> Res<(Node, usize)> {
        let (role, name, state, ifaces, kids) = futures_util::join!(
            self.role(n),
            self.prop::<String>(n, ACC, "Name"),
            self.call::<_, Vec<u32>>(n, ACC, "GetState", &()),
            self.call::<_, Vec<String>>(n, ACC, "GetInterfaces", &()),
            self.prop::<i32>(n, ACC, "ChildCount"));
        let (state, ifaces) = (state?, ifaces.unwrap_or_default());
        let state = state.first().copied().unwrap_or(0) as u64 | (state.get(1).copied().unwrap_or(0) as u64) << 32;
        let has = |i: &str| ifaces.iter().any(|x| x == i);
        let (r, text, value) = futures_util::join!(
            async { if has(COMPONENT) { self.call::<_, (i32, i32, i32, i32)>(n, COMPONENT, "GetExtents", &(1u32,)).await.ok() } else { None } },
            async { if !has(TEXT) { return None } match self.call::<_, String>(n, TEXT, "GetText", &(0i32, 20000i32)).await { Ok(t) => Some(t), /* Some take no end past the last letter. */ Err(_) => self.call(n, TEXT, "GetText", &(0i32, -1i32)).await.ok() } },
            async { if has(VALUE) { self.prop::<f64>(n, VALUE, "CurrentValue").await } else { None } });
        let (x, y, w, h) = r.unwrap_or_default();
        let mut name = name.unwrap_or_default().trim().to_string();
        // Icon-only buttons often carry their label as a description (the tooltip).
        if name.is_empty() && has(ACTION) { name = self.prop::<String>(n, ACC, "Description").await.unwrap_or_default().trim().to_string(); }
        let (role, mut text, mut options) = (role?, text, vec![]);
        // A closed combo box hides its choices off screen. Show them, and which one is picked.
        if role == "combo box" {
            let mut groups: Vec<Ref> = vec![n.clone()];
            for _ in 0..3 {
                let mut next = vec![];
                for g in std::mem::take(&mut groups) {
                    if self.prop::<i32>(&g, ACC, "ChildCount").await.unwrap_or(0) > WIDE as i32 { continue }
                    let kids: Vec<Ref> = self.call(&g, ACC, "GetChildren", &()).await.unwrap_or_default();
                    for (i, k) in kids.into_iter().enumerate() {
                        let (r, nm, st) = futures_util::join!(self.role(&k),
                            self.prop::<String>(&k, ACC, "Name"), self.call::<_, Vec<u32>>(&k, ACC, "GetState", &()));
                        if matches!(r.as_deref(), Ok("menu item" | "list item" | "option" | "table cell")) {
                            let nm = nm.unwrap_or_default().trim().to_string();
                            if st.is_ok_and(|s| s.first().is_some_and(|b| b & (1 << 23) != 0)) && text.as_ref().is_none_or(|t| t.trim_matches(['\u{fffc}', ' ', '\n']).is_empty()) { text = Some(nm.clone()); }
                            options.push((Some((g.clone(), i as i32)), nm));
                        } else { next.push(k); }
                    }
                }
                if !options.is_empty() || next.is_empty() { break }
                groups = next;
            }
        }
        Ok((Node { id: self.id(n), role, name, text, value, state, ifaces, options,
            r: Rect { x, y, w, h }, more: 0, kids: vec![] }, kids.unwrap_or(0).max(0) as usize))
    }

    fn walk<'a>(&'a self, n: Ref, depth: usize, files: bool, left: &'a Mutex<usize>) -> BoxFuture<'a, Option<Node>> {
        Box::pin(async move {
            { let mut l = left.lock().unwrap(); if *l == 0 || depth > 60 { return None } *l -= 1; }
            let (mut node, count) = self.node(&n).await.ok()?;
            // Not on screen (a closed menu, another tab): neither are its children.
            if depth > 0 && !node.is(25) { return None }
            // GTK's file dialog crashes when its list is read while it fills: leave the list out.
            let files = files || node.role == "file chooser";
            let kids: Vec<Ref> = if count == 0 || files && node.role == "scroll pane" { vec![] } else if count <= WIDE {
                self.call(&n, ACC, "GetChildren", &()).await.unwrap_or_default()
            } else {
                // Possibly millions of cells: never ask for them all.
                join_all((0..40i32).map(|i| { let n = &n; async move { self.call::<_, Ref>(n, ACC, "GetChildAtIndex", &(i,)).await } })).await.into_iter().flatten().collect()
            };
            if count > WIDE { node.more = count - kids.len(); }
            node.kids = join_all(kids.into_iter().map(|k| self.walk(k, depth + 1, files, left))).await.into_iter().flatten().collect();
            Some(node)
        })
    }

    /// The element tree of a window. Err if its app does not describe itself. `size` tells windows with the same title apart,
    /// or else `nth`: how many older windows of the app have it too.
    pub fn look(&self, id: u32, title: &str, pid: u32, size: (i32, i32), nth: usize) -> Res<Node> {
        zbus::block_on(async {
            let root = ("org.a11y.atspi.Registry".to_string(), OwnedObjectPath::try_from("/org/a11y/atspi/accessible/root")?);
            let apps: Vec<Ref> = self.call(&root, ACC, "GetChildren", &()).await?;
            let bus = ("org.freedesktop.DBus".to_string(), OwnedObjectPath::try_from("/org/freedesktop/DBus")?);
            let pids = join_all(apps.iter().map(|a| { let bus = &bus; async move {
                self.call::<_, u32>(bus, "org.freedesktop.DBus", "GetConnectionUnixProcessID", &(a.0.as_str(),)).await } })).await;
            let mut tops: Vec<(Ref, Node)> = vec![];
            for (a, p) in apps.iter().zip(pids) {
                if p.ok() != Some(pid) { continue }
                for t in self.call::<_, Vec<Ref>>(a, ACC, "GetChildren", &()).await.unwrap_or_default() {
                    if let Ok((n, _)) = self.node(&t).await { tops.push((t, n)); }
                }
            }
            // Several windows in one app, perhaps with the same title: stay with the one picked first, and leave out those that belong to others.
            let mut of = self.of.lock().unwrap();
            of.retain(|_, r| r.0 != tops.first().map_or("", |t| &t.0.0) || tops.iter().any(|t| t.0 == *r));
            let same = |n: &Node| !title.is_empty() && n.name == title;
            let titled: Vec<usize> = (0..tops.len()).filter(|i| same(&tops[*i].1)).collect();
            let free: Vec<usize> = (0..tops.len()).filter(|i| !of.iter().any(|(k, r)| *k != id && *r == tops[*i].0)).collect();
            let sized: Vec<usize> = titled.iter().copied().filter(|i| (tops[*i].1.r.w, tops[*i].1.r.h) == size).collect();
            let i = (if sized.len() == 1 { Some(sized[0]) } else { None }).or_else(|| of.get(&id).and_then(|r| tops.iter().position(|t| t.0 == *r)).filter(|i| titled.is_empty() || same(&tops[*i].1)))
                .or(titled.get(nth).copied().filter(|i| free.contains(i))).or_else(|| titled.iter().find(|i| free.contains(i)).copied())
                .or(if free.len() == 1 { Some(free[0]) } else { None })
                .ok_or("this app does not describe its contents; use click, type and key with positions")?;
            of.insert(id, tops[i].0.clone());
            drop(of);
            self.walk(tops.swap_remove(i).0, 0, false, &Mutex::new(MAX_NODES)).await.ok_or_else(|| "the app did not answer".into())
        })
    }

    pub fn get(&self, id: u32) -> Res<Node> {
        let n = self.find(id)?;
        zbus::block_on(self.node(&n)).map(|n| n.0).map_err(|_| format!("element {id} is gone; `look` again").into())
    }

    fn find(&self, id: u32) -> Res<Ref> {
        self.ids.lock().unwrap().by_id.get(&id).cloned().ok_or_else(|| format!("no element {id}; ids come from `look`").into())
    }

    /// Do the element's own default action. False if it has none.
    pub fn press(&self, id: u32) -> Res<bool> {
        let n = self.find(id)?;
        zbus::block_on(async {
            if self.prop::<i32>(&n, ACTION, "NActions").await.unwrap_or(0) < 1 { return Ok(false) }
            self.call(&n, ACTION, "DoAction", &(0i32,)).await
        })
    }

    /// Replace the element's text or number directly. False if it offers no way to.
    pub fn set(&self, id: u32, node: &Node, v: &str) -> Res<bool> {
        let n = self.find(id)?;
        zbus::block_on(async {
            if node.has(EDIT) && node.is(7) {
                if !self.call::<_, bool>(&n, EDIT, "SetTextContents", &(v,)).await.unwrap_or(false) { return Ok(false) }
                return Ok(self.call::<_, String>(&n, TEXT, "GetText", &(0i32, -1i32)).await.is_ok_and(|t| t == v));
            }
            if let (true, Ok(x)) = (node.has(VALUE), v.parse::<f64>()) {
                self.call::<_, ()>(&n, "org.freedesktop.DBus.Properties", "Set",
                    &(VALUE, "CurrentValue", zbus::Variant::from(x))).await?;
                return Ok(self.prop::<f64>(&n, VALUE, "CurrentValue").await.is_some_and(|g| (g - x).abs() < 1e-6));
            }
            Ok(false)
        })
    }

    /// Pick a combo box choice through its selection interface.
    pub fn choose(&self, node: &Node, v: &str) -> Res<bool> {
        let Some((Some((group, i)), _)) = node.options.iter().find(|o| o.1.eq_ignore_ascii_case(v)) else {
            return Err(format!("no such option; choices are {:?}", node.options.iter().map(|o| &o.1).collect::<Vec<_>>()).into())
        };
        let me = self.find(node.id)?;
        zbus::block_on(async {
            for g in [group, &me] {
                let _: Res<bool> = self.call(g, "org.a11y.atspi.Selection", "SelectChild", &(*i,)).await;
                std::thread::sleep(Duration::from_millis(60));
                if self.node(&me).await?.0.text.is_some_and(|t| t.eq_ignore_ascii_case(v)) { return Ok(true) }
            }
            Ok(false)
        })
    }

    pub fn grab_focus(&self, id: u32) -> Res<bool> {
        let n = self.find(id)?;
        zbus::block_on(self.call(&n, COMPONENT, "GrabFocus", &()))
    }
    pub fn scroll_to(&self, id: u32) -> Res<()> {
        let n = self.find(id)?;
        let _: Res<bool> = zbus::block_on(self.call(&n, COMPONENT, "ScrollTo", &(6u32,))); // 6 = anywhere visible
        Ok(())
    }
}
