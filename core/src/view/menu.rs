//! The line and its pages: apps, activity, settings.
use super::*;
use crate::paint::{lines as lines_of, wide};
use crate::words::tr;

impl State {
    pub fn open_menu(&mut self, q: &str) {
        // What was just asked for comes first.
        let fresh = self.hub.log.lock().unwrap().last().is_some_and(|e| e.is == Is::Working || (e.when + e.took).elapsed() < Duration::from_secs(120));
        self.view.menu = Some(Menu { q: q.into(), sel: 0, list: vec![], open: 0.0, tab: fresh as u8, scroll: 0, page: 0, ask: None });
        self.search();
        if let Some(id) = if self.desk == Desk::Me { self.mine } else { self.zoom } { self.human(id, crate::Op::Leave); }
    }
    pub fn search(&mut self) {
        let apps = &self.view.apps;
        let Some(m) = &mut self.view.menu else { return };
        let q = m.q.trim();
        let row = |act: &str, name: String, about: &str| App { act: act.into(), name, about: about.into(), ..Default::default() };
        m.list = if let Some(ask) = &m.ask {
            match ask.act.split('\t').next() {
                Some("tz") if !q.is_empty() => settings::zones(q).into_iter().map(|z| row(&format!("set:tz\t{z}"), z.replace('_', " "), "Time zone")).collect(),
                Some("wall") => settings::pictures(if q.contains('/') { "/" } else { q }).into_iter().map(|p| row(&format!("set:{}{p}", ask.act), p.rsplit('/').next().unwrap_or("").into(), &p)).map(|mut a| { a.icon = a.about.clone(); a }).collect(),
                _ => vec![],
            }
        } else if q.is_empty() { apps.here.iter().cloned().chain(apps.featured()).collect() } else {
            if q.starts_with("http://") || q.starts_with("https://") { vec![row("web", format!("Open {q}"), "In the browser"), row("server", format!("Add {q}"), "As a model server for agents")] } else {
                let found = apps.find(q);
                let mut words = q.split_whitespace();
                let first = words.next().unwrap_or("").to_string();
                let n = q.split_whitespace().count();
                let known = matches!(first.as_str(), "cd" | "export" | "alias" | "echo" | "pwd" | "test" | "for" | "while" | "if") || (first.contains('/') && std::path::Path::new(&first).is_file()) || (!first.is_empty() && !first.contains('/') && std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).any(|d| d.join(&first).exists()));
                // Plenty of commands are also how a sentence starts: "find my invoices", "sort these". A command has something no sentence has, or is short.
                let command = known && (n <= 2 || q.split_whitespace().skip(1).any(|w| w.starts_with('-') || w.contains(['/', '|', '>', '<', '*', '$', '=', '~', ';', '&'])));
                let tty = matches!(first.as_str(), "vi" | "vim" | "nvim" | "nano" | "less" | "more" | "top" | "htop" | "ssh" | "python3" | "sh" | "bash" | "man" | "tmux" | "claude" | "codex") && (n == 1 || !matches!(first.as_str(), "python3" | "sh" | "bash" | "claude" | "codex"));
                let mut asks = vec![];
                let last = self.hub.log.lock().unwrap().iter().rev().find(|e| !e.who.is_empty()).map(|e| (e.who.clone(), e.is == Is::Working, (e.when + e.took).elapsed() < Duration::from_secs(900)));
                let fresh = last.as_ref().is_some_and(|l| l.1 || l.2);
                if let Some((n, busy, _)) = &last { asks.push(row(&format!("ask:{n}"), format!("Tell {n}: {q}"), if *busy { "Still working; this reaches it right away" } else { "Carries on from where you left off" })); }
                asks.insert(if fresh { asks.len() } else { 0 }, row("new", format!("Ask: {q}"), "A new agent does it for you"));
                for s in self.hub.sources.lock().unwrap().iter().filter(|s| s.kind != "server" && s.ready()) { asks.push(row(&format!("lab:{}", s.kind), format!("Ask {}: {q}", s.name), "On your subscription")); }
                let run = known.then(|| if tty { row("term", format!("Run {q}"), "In a terminal") } else { row("run", format!("Run {q}"), "As a command") });
                let open = found.first().is_some_and(|a| !a.exec.is_empty() && a.name.to_lowercase().starts_with(&q.to_lowercase()));
                let l = q.to_lowercase();
                let knobs: Vec<App> = if q.len() < 3 { vec![] } else { settings::FIND.iter().filter(|f| f.1.to_lowercase().starts_with(&l) || tr(f.1).to_lowercase().starts_with(&l) || f.0.split(' ').any(|w| w.starts_with(&l))).map(|f| row(&format!("set:{}", f.3), f.1.into(), f.2)).collect() };
                if !knobs.is_empty() && !open { knobs.into_iter().chain(run).chain(found).chain(asks).collect() } else if open { found.into_iter().chain(run).chain(asks).collect() } else if command { run.into_iter().chain(asks).chain(found).collect() } else if n <= 2 && !found.is_empty() { found.into_iter().take(6).chain(run).chain(asks).collect() } else { asks.into_iter().chain(run).chain(found).collect() }
            }
        };
        m.sel = 0;
        self.dirty = true;
    }
    pub fn menu(&mut self, c: &mut Canvas, soft: &Canvas, k: f32) -> bool {
        let Some(mut m) = self.view.menu.take() else { return false };
        m.open += (1.0 - m.open) * k;
        let moving = m.open < 0.985;
        if !moving { m.open = 1.0; }
        let shade = 255 - (m.open * 115.0) as u32;
        c.each(|_, p| crate::paint::times(p, shade) | 0xff000000);
        let a = (m.open * 255.0) as u32;
        let (w, h) = (900, 680.min(c.h - TOP - 24));
        let (x, y) = ((c.w - w) / 2, (c.h - h) / 2 - 20 + ((1.0 - m.open) * 26.0) as i32);
        c.halo(x, y, w, h, 24, 150, &[]);
        c.glass(soft, x, y, w, h, 24, DARK, 168, a);
        c.rim(x, y, w, h, 24, WHITE, 52 * a / 255);
        self.view.ui.push(((x, y, w, h), Hit::Panel));
        // What is typed, large.
        let (tx, ty) = (x as f32 + 72.0, y + 60);
        c.rim(x + 34, y + 38, 20, 20, 10, WHITE, 220 * a / 255);
        c.line(x as f32 + 51.0, y as f32 + 55.0, x as f32 + 58.0, y as f32 + 62.0, 2.0, WHITE, 200 * a / 255);
        // Long requests get smaller letters and more lines; the rest of the panel moves down.
        let shown = if m.ask.as_ref().is_some_and(|k| k.hide) { "•".repeat(m.q.chars().count()) } else { m.q.clone() };
        let room = (w - 112) as f32;
        let long = wide(Face::Text, 28.0, &shown) > room;
        let mut lines = if long { lines_of(Face::Text, 18.0, &shown, room) } else { vec![shown] };
        lines.drain(..lines.len().saturating_sub(9));
        let more = (lines.len() as i32 - 2).max(0) * 25;
        let (mut end, mut by) = (tx, y + 36);
        if m.q.is_empty() { c.text(tx, ty, Face::Text, 28.0, SOFT, 150 * a / 255, if let Some(k) = &m.ask { &k.hint } else { ["Ask, run, open or install", "Ask or run something", "Add a model server by its address", "Find a setting"][m.tab as usize] }); }
        else if long { for (i, l) in lines.iter().enumerate() { by = y + 26 + i as i32 * 25; end = c.raw(tx, by + 19, Face::Text, 18.0, WHITE, a, l); } }
        else { end = c.raw(tx, ty, Face::Text, 28.0, WHITE, a, &lines[0]); }
        if m.q.is_empty() && m.ask.is_none() {
            let mut bx = x + w - 28;
            for (i, t) in ["Apps", "Activity", "Agents", "Settings"].iter().enumerate().rev() {
                let bw = width(Face::Medium, 13.0, t) as i32 + 24;
                bx -= bw;
                let r = (bx, y + 34, bw, 30);
                let on = m.tab == i as u8;
                if on || self.on(r) { c.round(r.0, r.1, r.2, r.3, 9, WHITE, if on { 44 } else { 18 } * a / 255); }
                c.text(bx as f32 + 12.0, y + 54, Face::Medium, 13.0, if on { WHITE } else { SOFT }, a, t);
                self.view.ui.push((r, Hit::Tab(i as u8)));
                bx -= 2;
            }
        }
        c.round(end as i32 + 2, by, 2, if long { 24 } else { 30 }, 0, 0x7aa2ff, a);
        c.round(x + 28, y + more + 88, w - 56, 1, 0, WHITE, 34 * a / 255);
        let typing = m.ask.is_some();
        if !typing && m.q.trim().is_empty() && m.tab == 1 { m.scroll = self.activity(c, (x, y + 96, w, h - 104), m.scroll, a); }
        else if !typing && m.q.trim().is_empty() && m.tab == 3 { m.scroll = self.settings(c, (x, y + 96, w, h - 104), &m, a); }
        else if !typing && m.q.trim().is_empty() {
            // Everything at hand, as pictures; then some things to get.
            let (cw, ch) = ((w - 56) / 7, 116);
            let here = self.view.apps.here.len();
            let mut top = y + 104;
            let mut at = 0;
            let mut rows = vec![];
            for i in 0..m.list.len() {
                if i == here && i > 0 { top += (at + 6) / 7 * ch + 10; at = 0; }
                let head = (at == 0 && (i == 0 || i == here)).then_some(top + 14);
                if head.is_some() { top += 24; }
                rows.push(((x + 28 + at % 7 * cw, top + at / 7 * ch, cw, ch - 4), head));
                at += 1;
            }
            // Scrolled so that the chosen one shows.
            let up: i32 = rows.get(m.sel).map_or(0, |r| (r.0.1 + ch + 8 - y - h).max(0));
            for (i, (e, (r, head))) in m.list.clone().iter().zip(rows).enumerate() {
                let r = (r.0, r.1 - up, r.2, r.3);
                if let Some(t) = head.filter(|t| t - up > y + 100) { c.text(x as f32 + 38.0, t - up, Face::Medium, 12.5, SOFT, 220 * a / 255, if i < here { "On this computer" } else { "Ready to install" }); }
                if r.1 < y + 92 || r.1 + r.3 > y + h - 8 { continue }
                if self.on(r) && self.moved { m.sel = i; }
                if m.sel == i { c.round(r.0 + 2, r.1, r.2 - 4, r.3, 14, WHITE, 28 * a / 255); }
                self.icon(c, e, r.0 + (cw - 52) / 2, r.1 + 14, 52);
                let t = if self.view.busy.contains(&e.pkg) { "Installing…".into() } else { fit(Face::Text, 12.5, &e.name, (cw - 12) as f32) };
                c.text(r.0 as f32 + (cw as f32 - width(Face::Text, 12.5, &t)) / 2.0, r.1 + 90, Face::Text, 12.5, WHITE, if i < here { a } else { 190 * a / 255 }, &t);
                self.view.ui.push((r, Hit::Row(i)));
            }
        } else {
            let (rh, fits) = (64, ((h - more - 108) / 64) as usize);
            let from = (m.sel + 1).saturating_sub(fits);
            for (j, e) in m.list.clone().iter().skip(from).take(fits).enumerate() {
                let i = from + j;
                let r = (x + 20, y + more + 102 + j as i32 * rh, w - 40, rh - 4);
                if self.on(r) && self.moved { m.sel = i; }
                if m.sel == i { c.round(r.0, r.1, r.2, r.3, 14, WHITE, 28 * a / 255); }
                self.icon(c, e, r.0 + 14, r.1 + 9, 42);
                let what = if self.view.busy.contains(&e.pkg) { "Installing…" } else if !e.act.is_empty() { if e.act == "run" || e.act == "term" { "Run" } else if e.act == "web" || e.act.starts_with("set:page") { "Open" } else if e.act.starts_with("set:") { if typing { "Use" } else { "Do It" } } else if e.act == "server" { "Add" } else { "Ask" } } else if e.exec.is_empty() { "Install" } else { "Open" };
                let bw = width(Face::Medium, 13.0, what) as i32 + 28;
                let bx = r.0 + r.2 - bw - 14;
                if what == "Install" && m.sel == i { c.round(bx, r.1 + 15, bw, 30, 15, 0x7aa2ff, a); c.text(bx as f32 + 14.0, r.1 + 35, Face::Medium, 13.0, 0x0b0c12, a, what); }
                else { if m.sel == i { c.round(bx, r.1 + 15, bw, 30, 15, WHITE, 36 * a / 255); } c.text(bx as f32 + 14.0, r.1 + 35, Face::Medium, 13.0, if m.sel == i { WHITE } else { SOFT }, a, what); }
                c.text(r.0 as f32 + 72.0, r.1 + 27, Face::Medium, 16.0, WHITE, a, &fit(Face::Medium, 16.0, &e.name, (bx - r.0 - 90) as f32));
                c.text(r.0 as f32 + 72.0, r.1 + 47, Face::Text, 13.0, SOFT, 220 * a / 255, &fit(Face::Text, 13.0, &e.about, (bx - r.0 - 90) as f32));
                self.view.ui.push((r, Hit::Row(i)));
            }
            if typing && m.list.is_empty() { c.text(x as f32 + 38.0, y + 136, Face::Text, 15.0, SOFT, a, "Enter to go on, Escape to leave it as it is"); }
            if m.list.is_empty() && !typing { c.text(x as f32 + 38.0, y + 136, Face::Text, 16.0, SOFT, a, "Nothing by that name"); }
        }
        self.moved = false;
        self.view.menu = Some(m);
        moving
    }
    /// What was asked and run, newest first. Returns how far it can be scrolled.
    pub fn activity(&mut self, c: &mut Canvas, (x, y, w, h): Rect, scroll: i32, a: u32) -> i32 {
        // Before the others are locked, as it looks at the agents too.
        let main = self.hub.main();
        let log = self.hub.log.lock().unwrap();
        let agents = self.hub.agents.lock().unwrap();
        let mut ty = y - scroll;
        let see = |t: i32| t > y + 4 && t < y + h - 4;
        // A long request: what fits beside the name and the time, then the rest below.
        let head = |ask: &str| -> (String, Vec<String>) {
            let mut l = wrap(Face::Medium, 14.0, ask, (w - 240) as f32);
            let first = if l.is_empty() { String::new() } else { l.remove(0) };
            (first, wrap(Face::Medium, 14.0, &l.concat(), (w - 104) as f32))
        };
        if log.is_empty() {
            c.text(x as f32 + 38.0, y + 40, Face::Text, 15.0, SOFT, a, &format!("{}Ask for anything in plain words, or run a command. For example:", main.map_or(String::new(), |n| format!("{n} is ready. "))));
            for (i, t) in ["I want a calculator", "Make me an app that tracks what I spend", "Every morning at 8, tell me the weather", "What can you do on this computer?"].iter().enumerate() {
                let r = (x + 28, y + 62 + i as i32 * 46, w - 56, 40);
                c.round(r.0, r.1, r.2, r.3, 11, WHITE, if self.on(r) { 40 } else { 16 } * a / 255);
                c.text(r.0 as f32 + 16.0, r.1 + 26, Face::Medium, 15.0, WHITE, a, t);
                self.view.ui.push((r, Hit::Set(format!("f-say\t{}", tr(t)))));
            }
        }
        for (i, e) in log.iter().enumerate().rev() {
            let busy = e.is == Is::Working;
            let color = if e.who.is_empty() { 0x7aa2ff } else { self.actors.get(&e.who).map_or(0x7aa2ff, |a| a.color) };
            ty += 26;
            if see(ty) {
                let pulse = if busy { 130 + (125.0 * ((e.when.elapsed().as_secs_f32() * 4.0).sin() * 0.5 + 0.5)) as u32 } else { 255 };
                c.round(x + 38, ty - 10, 9, 9, 4, if e.is == Is::Failed { 0xff5470 } else { color }, pulse * a / 255);
                let who = if e.who.is_empty() { String::new() } else { format!("{}  ", e.who) };
                let nx = c.text(x as f32 + 58.0, ty, Face::Bold, 14.0, color, a, &who);
                let secs = if busy { e.when.elapsed() } else { e.took }.as_secs_f32();
                let t = if secs >= 60.0 { format!("{}m {}s", secs as i32 / 60, secs as i32 % 60) } else { format!("{secs:.1}s") };
                let mut rx = x + w - 38 - width(Face::Mono, 12.0, &t) as i32;
                c.text(rx as f32, ty, Face::Mono, 12.0, SOFT, 200 * a / 255, &t);
                if busy { let r = (rx - 62, ty - 16, 50, 23); c.round(r.0, r.1, r.2, r.3, 8, 0xff5470, if self.on(r) { 255 } else { 150 } * a / 255); c.text(r.0 as f32 + 11.0, ty, Face::Medium, 12.5, WHITE, a, "Stop"); self.view.ui.push((r, Hit::Stop(i))); rx -= 62; }
                let face = if e.who.is_empty() { Face::Mono } else { Face::Medium };
                let (first, _) = head(&e.ask);
                c.text(nx, ty, face, 14.0, WHITE, a, &fit(face, 14.0, &first, rx as f32 - nx - 14.0));
            }
            for l in head(&e.ask).1 { ty += 20; if see(ty) { c.text(x as f32 + 58.0, ty, Face::Medium, 14.0, WHITE, a, &l); } }
            if busy && !e.who.is_empty() {
                ty += 24;
                let d = agents.get(&e.who).map_or("", |g| g.doing.as_str());
                if see(ty) { c.text(x as f32 + 58.0, ty, Face::Text, 14.0, SOFT, a, &fit(Face::Text, 14.0, d, (w - 110) as f32)); }
            }
            let (face, size, lh) = if e.who.is_empty() { (Face::Mono, 12.5, 18) } else { (Face::Text, 15.0, 23) };
            // ponytail: wraps again on every frame; keep the lines if long outputs ever show up in the frame time.
            let lines = wrap(face, size, e.out.trim_end(), (w - 104) as f32);
            let skip = if i + 1 == log.len() || !e.who.is_empty() { 0 } else { lines.len().saturating_sub(12) };
            ty += if lines.is_empty() { 0 } else { 6 };
            for l in &lines[skip..] {
                ty += lh;
                if see(ty) { c.text(x as f32 + 58.0, ty, face, size, if e.is == Is::Failed && !e.who.is_empty() { 0xff8fa3 } else { WHITE }, 225 * a / 255, l); }
            }
            ty += 20;
        }
        scroll.min((ty + scroll - y - h).max(0))
    }
    pub fn settings(&mut self, c: &mut Canvas, (x, y, w, h): Rect, m: &Menu, a: u32) -> i32 {
        let mut hits = vec![];
        for (i, p) in PAGES.iter().enumerate() {
            let r = (x + 20, y + 10 + i as i32 * 38, 176, 34);
            if m.page == i || self.on(r) { c.round(r.0, r.1, r.2, r.3, 10, WHITE, if m.page == i { 40 } else { 16 } * a / 255); }
            c.text(r.0 as f32 + 16.0, r.1 + 22, Face::Medium, 14.0, if m.page == i { WHITE } else { SOFT }, a, p);
            hits.push((r, Hit::Page(i)));
        }
        let (lx, lw) = (x + 212, w - 236);
        c.round(lx - 10, y + 10, 1, h - 26, 0, WHITE, 26 * a / 255);
        let mut ty = y + 10 - m.scroll;
        if m.page == 0 {
            // One set for each desktop.
            let walls = self.view.walls.lock().unwrap();
            for (d, title) in [("me", "Your desktop"), ("agents", "The agents' desktop")] {
                let now = settings::get(&format!("wall-{d}")).unwrap_or(format!("/usr/share/dual/{d}.png"));
                if ty > y - 4 { c.text(lx as f32 + 8.0, ty + 16, Face::Medium, 12.5, SOFT, a, title); }
                ty += 26;
                for i in 0..walls.len() + 1 {
                    let r = (lx + 6 + i as i32 % 4 * 164, ty + i as i32 / 4 * 100, 156, 92);
                    if r.1 < y - 2 || r.1 + r.3 > y + h { continue }
                    let Some((p, small)) = walls.get(i) else {
                        c.round(r.0, r.1, r.2, r.3, 12, WHITE, if self.on(r) { 44 } else { 22 } * a / 255);
                        let t = "Choose…"; c.text(r.0 as f32 + (156.0 - width(Face::Medium, 14.0, t)) / 2.0, r.1 + 51, Face::Medium, 14.0, WHITE, a, t);
                        hits.push((r, Hit::Set(format!("ask\tA picture: its name, path or web address\t\twall\t{d}\t")))); continue
                    };
                    match small { Some(k) => c.stamp(k, r.0, r.1, 12, true), None => c.round(r.0, r.1, r.2, r.3, 12, WHITE, 14 * a / 255) }
                    if *p == now { c.rim(r.0 - 3, r.1 - 3, r.2 + 6, r.3 + 6, 15, 0x7aa2ff, a); c.rim(r.0 - 2, r.1 - 2, r.2 + 4, r.3 + 4, 14, 0x7aa2ff, a); } else if self.on(r) { c.rim(r.0, r.1, r.2, r.3, 12, WHITE, 200 * a / 255); }
                    hits.push((r, Hit::Set(format!("wall\t{d}\t{p}"))));
                }
                ty += (walls.len() as i32 + 4) / 4 * 100 + 14;
            }
        } else {
            let facts = self.view.facts.lock().unwrap();
            let lines = facts.get(m.page).map_or(&[][..], |l| l);
            if lines.is_empty() { c.text(lx as f32 + 14.0, ty + 30, Face::Text, 14.0, SOFT, a, "Looking…"); }
            for l in lines {
                let r = (lx, ty, lw, 50);
                if r.1 > y - 2 && r.1 + r.3 <= y + h {
                    let live = !l.act.is_empty();
                    if live && self.on(r) { c.round(r.0, r.1, r.2, r.3, 12, WHITE, 20 * a / 255); }
                    let bw = if l.button.is_empty() { 0 } else { width(Face::Medium, 13.0, &l.button) as i32 + 26 };
                    if l.button == "✓" { let (fx, fy) = ((r.0 + r.2 - 34) as f32, r.1 as f32 + 26.0); c.line(fx, fy, fx + 5.0, fy + 5.0, 2.2, 0x9df35e, a); c.line(fx + 5.0, fy + 5.0, fx + 14.0, fy - 6.0, 2.2, 0x9df35e, a); }
                    else if bw > 0 { c.round(r.0 + r.2 - bw - 12, r.1 + 11, bw, 28, 14, WHITE, if self.on(r) { 60 } else { 28 } * a / 255); c.text((r.0 + r.2 - bw + 1) as f32, r.1 + 30, Face::Medium, 13.0, WHITE, a, &l.button); }
                    let room = (lw - bw - 44) as f32;
                    c.text(r.0 as f32 + 14.0, r.1 + if l.value.is_empty() { 31 } else { 22 }, Face::Medium, 14.5, WHITE, a, &fit(Face::Medium, 14.5, &l.label, room));
                    c.text(r.0 as f32 + 14.0, r.1 + 41, Face::Text, 12.5, SOFT, a, &fit(Face::Text, 12.5, &l.value, room));
                    if live { hits.push((r, Hit::Set(l.act.clone()))); }
                }
                ty += 54;
            }
        }
        self.view.ui.extend(hits);
        m.scroll.min((ty + m.scroll - y - h).max(0))
    }
}
