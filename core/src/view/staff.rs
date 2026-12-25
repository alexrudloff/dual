//! Settings on the agents' desktop: who there is, what they do when, what they think with, and how they reach the person.
use super::{form::{Form, IDEAS}, parts::*, *};
use crate::jobs::{away, soon, watched, words};

pub const PARTS: [&str; 6] = ["Agents", "Scheduled Tasks", "Models", "Your Phone", "Skills", "MCP Server"];
impl State {
    pub(super) fn staff(&mut self, c: &mut Canvas, soft: &Canvas, area: Rect) {
        let r = self.sheet(c, soft, area);
        let hub = self.hub.clone();
        let mut hits: Hits = vec![];
        let part = self.view.part;
        let counts = { let b = hub.book.lock().unwrap(); let s = hub.sources.lock().unwrap(); [b.agents.len(), b.jobs.len(), s.iter().filter(|s| s.ready()).count(), 0, crate::skills::list().len(), 0] };
        for (i, p) in PARTS.iter().enumerate() {
            let q = (r.0 + 16, r.1 + 18 + i as i32 * 40, 186, 36);
            if part == i || self.on(q) { c.round(q.0, q.1, q.2, q.3, 10, WHITE, if part == i { 40 } else { 16 }); }
            c.text(q.0 as f32 + 14.0, q.1 + 23, Face::Medium, 14.0, if part == i { WHITE } else { SOFT }, 255, p);
            if counts[i] > 0 { let t = counts[i].to_string(); c.text((q.0 + q.2 - 14) as f32 - width(Face::Mono, 12.0, &t), q.1 + 23, Face::Mono, 12.0, SOFT, 220, &t); }
            hits.push((q, hit(format!("f-part\t{i}"))));
        }
        c.round(r.0 + 216, r.1 + 18, 1, r.3 - 36, 0, WHITE, 28);
        let (x, y, h) = (r.0 + 240, r.1 + 18, r.3 - 36);
        let full = r.2 - 264;
        // What is filled in stands beside the list, or in its place if there is no room.
        let form = self.view.form.take();
        let fw = if form.is_some() { if full > 860 { (full * 2 / 5).clamp(420, 560) } else { full } } else { 0 };
        let w = if fw > 0 { full - fw - 28 } else { full };
        if w > 200 {
            c.text(x as f32, y + 22, Face::Bold, 20.0, WHITE, 255, PARTS[part]);
            let sub = ["They stay, remember what they learn, and work when you ask or on a schedule.", "What runs by itself. Each run knows what the last one found.", "What agents think with: your first choice, then your own servers, then subscriptions.", "Where agents reach you when you are away.", "What agents learned here. They run it again in seconds, without thinking it through.", "Other AI programs can work here too, next to your agents."][part];
            c.text(x as f32, y + 44, Face::Text, 13.0, SOFT, 245, &fit(Face::Text, 13.0, sub, (w - 170) as f32));
            let r = (x, y + 62, w, h - 62);
            match part { 0 => self.people(c, &mut hits, r, form.as_ref()), 1 => self.plans(c, &mut hits, r, form.is_none()), 2 => self.brains(c, &mut hits, r), 3 => self.phone(c, &mut hits, r), 4 => self.learned(c, &mut hits, r), _ => self.outside(c, r) }
        }
        if let Some(f) = &form { if w > 200 { c.round(x + w + 14, y, 1, h, 0, WHITE, 28); } self.fill(c, &mut hits, (r.0 + r.2 - fw - 24, y, fw, h), f); }
        self.view.form = form;
        self.view.ui.extend(hits);
    }
    /// The button at the top right of a list.
    fn add(&self, c: &mut Canvas, hits: &mut Hits, (x, y, w, _): Rect, t: &str, act: &str) { self.button(c, hits, x + w - width(Face::Medium, 13.0, t) as i32 - 30, y - 60, t, act.into(), 1); }

    fn people(&mut self, c: &mut Canvas, hits: &mut Hits, r: Rect, form: Option<&Form>) {
        let hub = self.hub.clone();
        let (book, agents) = (hub.book.lock().unwrap(), hub.agents.lock().unwrap());
        let (x, y, w, h) = r;
        if book.agents.is_empty() {
            if form.is_none() {
                let my = y + h / 2 - 90;
                let mid = |c: &mut Canvas, y: i32, f: Face, s: f32, k: u32, t: &str| { c.text(x as f32 + (w as f32 - width(f, s, t)) / 2.0, y, f, s, k, 245, t); };
                mid(c, my, Face::Medium, 18.0, WHITE, "No agents yet");
                for (i, l) in wrap(Face::Text, 14.0, "Give one a name and say what it is for, such as looking after your website. You can still ask for anything without one: a helper does it and leaves.", 460.0f32.min(w as f32)).iter().enumerate() { mid(c, my + 30 + i as i32 * 21, Face::Text, 14.0, SOFT, l); }
                self.button(c, hits, x + w / 2 - 62, my + 104, "Create an Agent", "f-new\tagent".into(), 1);
            }
            return;
        }
        self.add(c, hits, r, "New Agent", "f-new\tagent");
        let cols = ((w + 14) / 300).max(1);
        let cw = (w + 14) / cols - 14;
        const CH: i32 = 140;
        self.view.roll = self.view.roll.min((((book.agents.len() as i32 + cols - 1) / cols) * (CH + 14) - h).max(0));
        for (i, k) in book.agents.iter().enumerate() {
            let q = (x + i as i32 % cols * (cw + 14), y + i as i32 / cols * (CH + 14) - self.view.roll, cw, CH);
            if q.1 < y - 2 || q.1 + CH > y + h + 6 { continue }
            let open = form.is_some_and(|f| f.kind == "agent" && f.old == k.name);
            self.slab(c, q, open);
            let color = self.actors.get(&k.name).map_or(0x7aa2ff, |a| a.color);
            let g = agents.get(&k.name);
            let works = g.is_some_and(|g| g.is == Is::Working);
            c.round(q.0 + 18, q.1 + 20, 12, 12, 6, color, 255);
            let e = c.text((q.0 + 40) as f32, q.1 + 32, Face::Bold, 16.0, WHITE, 255, &k.name);
            let m = if k.model.is_empty() { "Any model" } else { &k.model };
            let room = (q.0 + cw - 18) as f32 - e - 16.0;
            let m = fit(Face::Text, 12.0, m, room);
            c.text((q.0 + cw - 18) as f32 - width(Face::Text, 12.0, &m), q.1 + 31, Face::Text, 12.0, SOFT, 220, &m);
            for (i, l) in wrap(Face::Text, 13.0, if k.about.is_empty() { "For whatever you ask." } else { &k.about }, (cw - 36) as f32).iter().take(3).enumerate() { c.text((q.0 + 18) as f32, q.1 + 56 + i as i32 * 18, Face::Text, 13.0, 0xc8cee4, 245, l); }
            let first = book.jobs.iter().filter(|j| j.who == k.name && !j.off).min_by_key(|j| j.next);
            let foot = if works { g.unwrap().doing.clone() } else if let Some(j) = first { if watched(&j.when).is_some() { words(&j.when) } else { format!("Next {}", away(j.next)) } } else { "Nothing scheduled".into() };
            c.text((q.0 + 18) as f32, q.1 + CH - 15, Face::Medium, 12.0, if works { color } else { SOFT }, 235, &fit(Face::Medium, 12.0, &foot, (cw - 36) as f32));
            hits.push((q, hit(format!("f-edit\tagent\t{}", k.name))));
        }
    }

    fn plans(&mut self, c: &mut Canvas, hits: &mut Hits, r: Rect, typing: bool) {
        let (x, mut y, w, h) = r;
        let end = y + h;
        self.add(c, hits, r, "New Task", "f-new\tjob");
        let hub = self.hub.clone();
        let q = self.view.quick.clone();
        let busy = self.view.wait.is_some_and(|t| t.elapsed() < Duration::from_secs(90));
        y += self.field(c, hits, (x, y, w), &q, typing && !busy, if busy { "Setting it up…" } else { "Say it in your own words, then Return: every morning at 8, get the weather and text me" }, 1, "f-shut".into()) + 16;
        if !hub.reachable() && !hub.book.lock().unwrap().jobs.is_empty() {
            c.round(x + 18, y + 6, 9, 9, 4, 0xffc247, 255);
            let e = c.text((x + 40) as f32, y + 16, Face::Text, 13.0, 0xd3d7e6, 245, "No phone is connected, so answers only show on this screen.") as i32 + 10;
            let q = (e - 4, y, width(Face::Medium, 13.0, "Connect one") as i32 + 8, 22);
            c.text(e as f32, y + 16, Face::Medium, 13.0, if self.on(q) { WHITE } else { 0x7aa2ff }, 255, "Connect one");
            hits.push((q, hit("f-part\t3".into()))); y += 34;
        }
        let book = hub.book.lock().unwrap();
        if book.jobs.is_empty() {
            c.text(x as f32, y + 22, Face::Medium, 13.0, SOFT, 235, "Or start from one of these");
            y += 36;
            let cols = if w > 640 { 3 } else { 1 };
            let cw = (w + 14) / cols - 14;
            for (i, (t, when, what, _)) in IDEAS.iter().enumerate() {
                let q = (x + i as i32 % cols * (cw + 14), y + i as i32 / cols * 134, cw, 122);
                if q.1 + q.3 > end { continue }
                self.slab(c, q, false);
                c.text((q.0 + 18) as f32, q.1 + 30, Face::Bold, 15.0, WHITE, 255, t);
                c.text((q.0 + 18) as f32, q.1 + 50, Face::Medium, 12.0, 0x7aa2ff, 245, &words(when));
                for (i, l) in wrap(Face::Text, 12.5, what, (cw - 36) as f32).iter().take(3).enumerate() { c.text((q.0 + 18) as f32, q.1 + 71 + i as i32 * 17, Face::Text, 12.5, SOFT, 245, l); }
                hits.push((q, hit(format!("f-new\tidea\t{i}"))));
            }
            return;
        }
        let agents = hub.agents.lock().unwrap();
        for (i, q) in self.rows((x, y, w, end - y), book.jobs.len()) {
            let j = &book.jobs[i];
            self.slab(c, q, false);
            let a = if j.off { 130 } else { 255 };
            let run = agents.values().any(|g| g.is == Is::Working && g.job == j.id);
            // Which way the last run went.
            self.lamp(c, q, if run { 0x7aa2ff } else if j.last == 0 { SOFT } else if j.ok { GOOD } else { BAD }, if j.off { 90 } else { 255 });
            hits.push((q, hit(format!("f-edit\tjob\t{}", j.id))));
            let right = x + w - 58;
            self.toggle(c, hits, right, q.1 + 21, !j.off, format!("f-flip\t{}", j.id));
            let bw = width(Face::Medium, 13.0, "Run Now") as i32 + 30;
            if run { c.text((right - 26 - bw) as f32 + 15.0, q.1 + 37, Face::Medium, 13.0, 0x7aa2ff, 255, "Running…"); } else { self.button(c, hits, right - 26 - bw, q.1 + 17, "Run Now", format!("f-run\t{}", j.id), 0); }
            let room = (right - 50 - bw - x - 40) as f32;
            c.text((x + 40) as f32, q.1 + 26, Face::Medium, 15.0, WHITE, a, &fit(Face::Medium, 15.0, j.what.lines().next().unwrap_or(""), room));
            let mut s = words(&j.when);
            if !j.who.is_empty() { s += &format!("  ·  {}", j.who); }
            s += &if j.off { "  ·  off".into() } else { format!("  ·  {}", soon(j)) };
            let e = c.text((x + 40) as f32, q.1 + 48, Face::Text, 12.5, 0x9fb4ff, a, &fit(Face::Text, 12.5, &s, room));
            if j.last > 0 { let t = format!("  ·  {}", if j.result.trim().eq_ignore_ascii_case("nothing") { "last time nothing new" } else { j.result.lines().next().unwrap_or("") }); let left = (x + 40) as f32 + room - e; if left > 60.0 { c.text(e, q.1 + 48, Face::Text, 12.5, SOFT, a, &fit(Face::Text, 12.5, &t, left)); } }
        }
    }

    fn brains(&mut self, c: &mut Canvas, hits: &mut Hits, r: Rect) {
        let (x, y, w, _) = r;
        self.add(c, hits, r, "Add a Model Server", "f-new\tserver");
        let hub = self.hub.clone();
        let (sources, agents) = (hub.sources.lock().unwrap(), hub.agents.lock().unwrap());
        if sources.is_empty() { c.text(x as f32, y + 26, Face::Text, 14.0, SOFT, 240, "Looking for models…"); }
        for (i, q) in self.rows(r, sources.len()) {
            let s = &sources[i];
            self.slab(c, q, false);
            self.lamp(c, q, if s.ready() { GOOD } else if s.off { 0x5b6380 } else { 0xffc247 }, 255);
            hits.push((q, Hit::Source(s.kind.clone(), s.url.clone())));
            let right = x + w - 58;
            if s.up { self.toggle(c, hits, right, q.1 + 21, !s.off, format!("f-source\t{}\t{}", s.kind, s.url)); }
            let n = agents.values().filter(|g| g.is == Is::Working && g.src.kind == s.kind && g.src.url == s.url).count();
            let tag = if n > 0 { format!("{n} working") } else if s.main { "First choice".into() } else if s.kind != "server" && !s.up { "Click to connect".into() } else if s.local() { "Nearby".into() } else { String::new() };
            let tw = width(Face::Medium, 12.5, &tag);
            c.text((right - 22) as f32 - tw, q.1 + 37, Face::Medium, 12.5, if n > 0 { GOOD } else { 0x9fb4ff }, 250, &tag);
            let room = (right - 50 - x - 40) as f32 - tw;
            c.text((x + 40) as f32, q.1 + 26, Face::Medium, 15.0, WHITE, if s.off { 140 } else { 255 }, &fit(Face::Medium, 15.0, &s.name, room));
            let sub = if s.off { "Off".into() } else if !s.up { s.why.clone() } else if s.kind == "server" { s.model.clone() } else { "Your subscription; used when chosen, or when nothing else is there".into() };
            c.text((x + 40) as f32, q.1 + 48, Face::Text, 12.5, SOFT, 245, &fit(Face::Text, 12.5, &sub, room));
        }
    }

    fn phone(&mut self, c: &mut Canvas, hits: &mut Hits, r: Rect) {
        let (x, mut y, w, _) = r;
        let p = self.hub.book.lock().unwrap().phone.clone();
        if p.chat != 0 || !p.ntfy.is_empty() { self.add(c, hits, r, "Send a Test", "f-test"); }
        let tg = if p.telegram.is_empty() { ("Recommended. Text with your agents both ways. Takes two minutes.".to_string(), false) } else if !p.why.is_empty() { (p.why.clone(), false) } else if p.chat == 0 { (format!("One step left: in Telegram, send {} to @{}", p.code, p.bot), false) } else { (format!("Connected through @{}. Write to it to reach an agent.", p.bot), true) };
        let ntfy = if p.ntfy.is_empty() { ("One way, through the free ntfy app. No account needed.".to_string(), false) } else { (format!("Sent to {}", p.ntfy), true) };
        for (t, (sub, on), act, b) in [("Telegram", tg, if p.telegram.is_empty() { "f-new\ttelegram" } else { "sure\tDisconnect Telegram\tf-bot\t" }, if p.telegram.is_empty() { "Connect" } else { "Disconnect" }), ("Notifications", ntfy, "f-new\tntfy", if p.ntfy.is_empty() { "Set Up" } else { "Change" })] {
            self.slab(c, (x, y, w, 72), false);
            self.lamp(c, (x, y, w, 72), if on { GOOD } else if b == "Disconnect" { 0xffc247 } else { 0x5b6380 }, 255);
            let bw = width(Face::Medium, 13.0, b) as i32 + 30;
            self.button(c, hits, x + w - bw - 18, y + 20, b, act.into(), 0);
            c.text((x + 40) as f32, y + 29, Face::Medium, 15.0, WHITE, 255, t);
            c.text((x + 40) as f32, y + 51, Face::Text, 12.5, SOFT, 245, &fit(Face::Text, 12.5, &sub, (w - bw - 80) as f32));
            y += 80;
        }
    }

    fn learned(&mut self, c: &mut Canvas, hits: &mut Hits, (x, y, w, h): Rect) {
        // ponytail: read from the disk each time it is drawn; there are few and they are small.
        let all = crate::skills::list();
        if all.is_empty() { for (i, l) in wrap(Face::Text, 14.0, "Nothing yet. When a job took an agent many steps, it is made into a skill afterwards, and the next one like it takes seconds. You can also say: learn how to do this.", 560.0f32.min(w as f32)).iter().enumerate() { c.text(x as f32, y + 24 + i as i32 * 21, Face::Text, 14.0, SOFT, 245, l); } }
        for (i, q) in self.rows((x, y, w, h), all.len()) {
            let l = &all[i];
            let (what, about) = l.split_once("): ").unwrap_or((l, ""));
            let (name, takes) = what.split_once('(').unwrap_or((what, "")); let name = name.trim();
            self.slab(c, q, false);
            hits.push((q, hit(format!("f-skill\t{name}"))));
            let bw = width(Face::Medium, 13.0, "Remove…") as i32 + 30;
            self.button(c, hits, x + w - bw - 18, q.1 + 17, "Remove…", format!("sure\tRemove {name}\tf-unlearn\t{name}"), 0);
            let room = (w - bw - 76) as f32;
            let mut shown = name.replace(['_', '-'], " "); if let Some(f) = shown.get_mut(..1) { f.make_ascii_uppercase(); }
            let e = c.text((x + 18) as f32, q.1 + 26, Face::Medium, 15.0, WHITE, 255, &fit(Face::Medium, 15.0, &shown, room));
            let left = (x + 18) as f32 + room - e - 14.0; if left > 60.0 { c.text(e + 14.0, q.1 + 26, Face::Mono, 11.5, SOFT, 210, &fit(Face::Mono, 11.5, takes, left)); }
            c.text((x + 18) as f32, q.1 + 48, Face::Text, 12.5, SOFT, 245, &fit(Face::Text, 12.5, about, room));
        }
    }

    fn outside(&mut self, c: &mut Canvas, (x, mut y, w, _): Rect) {
        for (t, v) in [("Claude Code, in the dual folder", "claude mcp add dual -- \"$PWD/dual\" mcp"), ("Codex", "codex mcp add dual -- \"$PWD/dual\" mcp"), ("Anything else that speaks MCP: start this program", "./dual mcp")] {
            c.text(x as f32, y + 14, Face::Medium, 13.0, SOFT, 245, t);
            c.round(x, y + 24, w, 36, 10, 0x000000, 80);
            c.text((x + 14) as f32, y + 46, Face::Mono, 13.0, WHITE, 245, &fit(Face::Mono, 13.0, v, (w - 28) as f32));
            y += 82;
        }
        let own = self.hub.agents.lock().unwrap();
        let who: Vec<&str> = self.actors.iter().filter(|(n, a)| !own.contains_key(*n) && a.when.elapsed().as_secs() < 600).map(|(n, _)| n.as_str()).collect();
        c.text(x as f32, y + 14, Face::Text, 13.0, SOFT, 245, &if who.is_empty() { "Nobody from outside has been here in the last ten minutes.".into() } else { format!("Here in the last ten minutes: {}", who.join(", ")) });
    }
}
