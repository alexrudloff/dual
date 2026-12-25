//! Apps for the person: the ones installed, and the ones Ubuntu could.
use crate::paint::Canvas;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

#[derive(Clone, Default, Debug)]
pub struct App { pub id: String, pub name: String, pub about: String, pub exec: String, pub icon: String, pub words: String, pub pkg: String,
    /// For lines of the menu that are not apps: what they do.
    pub act: String }
#[derive(Default)]
pub struct Apps { pub here: Vec<App>, pub all: Vec<App>, icons: RefCell<HashMap<(String, i32), Option<Rc<Canvas>>>> }
/// Offered when nothing is typed.
pub const FEATURED: [&str; 17] = ["firefox", "libreoffice-writer", "libreoffice-calc", "gimp", "inkscape", "blender", "vlc", "krita", "audacity", "obs-studio", "evolution", "kdenlive", "darktable", "freecad", "retroarch", "supertuxkart", "lmms"];
const SHARE: &str = "/usr/share/dual";

impl Apps {
    pub fn scan(&mut self) {
        self.here.clear();
        self.icons.borrow_mut().clear();
        let home = std::env::var("HOME").unwrap_or_default();
        // The person's own entries replace the system's, also to hide them.
        let mut seen = std::collections::HashSet::new();
        for dir in [home + "/.local/share/applications", "/usr/share/applications".to_string()] {
            for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let id = f.file_name().to_string_lossy().trim_end_matches(".desktop").to_string();
                if !seen.insert(id.clone()) { continue }
                if let Some(a) = std::fs::read_to_string(f.path()).ok().and_then(|t| entry(&id, &t)) { self.here.push(a); }
            }
        }
        self.here.sort_by_key(|a| a.name.to_lowercase());
        if self.all.is_empty() {
            self.all = std::fs::read_to_string(format!("{SHARE}/catalog.tsv")).unwrap_or_default().lines().filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                (f.len() == 6).then(|| App { pkg: f[0].into(), id: f[1].trim_end_matches(".desktop").into(), name: f[2].into(), about: f[3].into(), icon: if f[4].is_empty() { String::new() } else { format!("{SHARE}/icons/{}", f[4]) }, words: f[5].to_lowercase(), exec: String::new(), act: String::new() })
            }).collect();
        }
    }
    /// The installed app a window belongs to, by what it calls itself.
    pub fn of(&self, id: &str) -> Option<&App> {
        let l = id.to_lowercase();
        let l = if l.starts_with("chrom") { "chromium" } else { &l };
        self.here.iter().find(|a| a.id.to_lowercase() == l).or_else(|| self.here.iter().find(|a| !a.exec.contains("/apps/") && a.id.to_lowercase().rsplit('.').next() == l.rsplit('.').next()))
            .or_else(|| self.here.iter().find(|a| a.exec.split([' ', '/']).any(|w| w == l)))
    }
    /// Best matches first; what is installed comes before what is not.
    pub fn find(&self, q: &str) -> Vec<App> {
        let q = q.trim().to_lowercase();
        let rank = |a: &App| { let n = a.name.to_lowercase();
            if n.starts_with(&q) || a.pkg == q { Some(0) } else if n.split([' ', '-']).any(|w| w.starts_with(&q)) || a.pkg.starts_with(&q) { Some(1) } else if n.contains(&q) { Some(2) }
            else if a.words.split([' ', ';']).any(|w| w.starts_with(&q)) { Some(3) } else if q.len() > 2 && a.about.to_lowercase().contains(&q) { Some(4) } else { None } };
        let mut v: Vec<(i32, App)> = self.here.iter().filter_map(|a| Some((rank(a)?, a.clone()))).collect();
        v.extend(self.all.iter().filter(|a| !self.here.iter().any(|h| h.id == a.id)).filter_map(|a| Some((rank(a)? * 2 + 1, a.clone()))));
        v.sort_by_key(|(r, _)| *r);
        v.into_iter().map(|(_, a)| a).collect()
    }
    pub fn featured(&self) -> Vec<App> { FEATURED.iter().filter_map(|p| self.all.iter().find(|a| a.pkg == *p && !self.here.iter().any(|h| h.id == a.id))).cloned().collect() }
    pub fn icon(&self, a: &App, size: i32) -> Option<Rc<Canvas>> {
        self.icons.borrow_mut().entry((a.icon.clone(), size)).or_insert_with(|| Some(Rc::new(picture(&a.icon)?.sized(size, size)))).clone()
    }
}

fn entry(id: &str, t: &str) -> Option<App> {
    let mut a = App { id: id.into(), ..Default::default() };
    let mut terminal = false;
    for l in t.lines().skip_while(|l| l.trim() != "[Desktop Entry]").skip(1).take_while(|l| !l.starts_with('[')) {
        let Some((k, v)) = l.split_once('=') else { continue };
        let v = v.trim();
        match k.trim() {
            "Name" => a.name = v.into(), "Comment" => a.about = v.into(), "Icon" => a.icon = v.into(),
            "GenericName" | "Keywords" | "Categories" => { a.words += &v.to_lowercase(); a.words.push(';'); }
            "Exec" => a.exec = v.split(' ').filter(|w| !(w.len() == 2 && w.starts_with('%'))).collect::<Vec<_>>().join(" "),
            "Terminal" => terminal = v == "true",
            "NoDisplay" | "Hidden" if v == "true" => return None,
            "Type" if v != "Application" => return None,
            _ => {}
        }
    }
    if terminal { a.exec = format!("xfce4-terminal --disable-server -x {}", a.exec); }
    (!a.name.is_empty() && !a.exec.is_empty()).then_some(a)
}

fn picture(name: &str) -> Option<Canvas> {
    if name.is_empty() { return None }
    let svg = |p: &str| -> Option<Canvas> {
        let out = format!("/tmp/icon-{}.png", std::process::id());
        std::process::Command::new("rsvg-convert").args(["-w", "128", "-h", "128", "-o", &out, p]).status().ok().filter(|s| s.success())?;
        Canvas::open(&out)
    };
    let open = |p: &str| if !std::path::Path::new(p).exists() { None } else if p.ends_with(".svg") { svg(p) } else { Canvas::open(p) };
    if name.starts_with('/') { return open(name) }
    let theme = |t: &str| ["128x128", "96x96", "256x256", "64x64", "scalable", "48x48", "512x512", "32x32"].iter().find_map(|s| open(&format!("/usr/share/icons/{t}/{s}/apps/{name}.{}", if *s == "scalable" { "svg" } else { "png" })));
    open(&format!("{SHARE}/icons/{name}.png")).or_else(|| theme("hicolor")).or_else(|| open(&format!("/usr/share/pixmaps/{name}.png"))).or_else(|| open(&format!("/usr/share/pixmaps/{name}.svg"))).or_else(|| theme("Adwaita"))
}

#[test]
fn entries() {
    let a = entry("x", "[Desktop Entry]\nType=Application\nName=X\nExec=x --new %U\nKeywords=Foo;\n[Desktop Action a]\nName=No\n").unwrap();
    assert_eq!((a.name.as_str(), a.exec.as_str()), ("X", "x --new"));
    assert!(entry("y", "[Desktop Entry]\nName=Y\nExec=y\nNoDisplay=true\n").is_none());
}
