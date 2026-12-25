//! What the Settings pages show, and what they change. Everything here may take a while and runs off the main loop.
use crate::Res;
use serde_json::Value;
use std::{io::Write, process::{Command, Stdio}};

pub const PAGES: [&str; 8] = ["Wallpaper", "Screen", "Network", "People", "Date & Time", "Apps", "This Computer", "Language & Keyboard"];
/// Found by typing: words, name, about, what it does.
pub const FIND: [(&str, &str, &str, &str); 15] = [
    ("language keyboard layout english deutsch español français italiano português sprache tastatur", "Language & Keyboard", "Settings", "page\t7"),
    ("wallpaper background desktop picture settings preferences", "Wallpaper", "Settings", "page\t0"),
    ("screen display resolution monitor size", "Screen Size", "Settings", "page\t1"),
    ("network wifi internet ip address dns ethernet", "Network", "Settings", "page\t2"),
    ("people users accounts login password", "People and Passwords", "Settings", "page\t3"),
    ("date time clock timezone zone", "Date & Time", "Settings", "page\t4"),
    ("uninstall remove update upgrade software", "Update or Remove Apps", "Settings", "page\t5"),
    ("computer about storage disk memory version", "This Computer", "Settings", "page\t6"),
    ("lock", "Lock", "Agents keep working", "lock"), ("logout sign out switch user", "Log Out", "Closes your apps", "out"),
    ("screenshot picture of the screen", "Take a Screenshot", "The screen, a window or an area", "snap\tbar"),
    ("restart reboot", "Restart", "", "sure\tRestart Now\tpower\treboot"), ("shutdown shut down power off", "Shut Down", "", "sure\tShut Down Now\tpower\tpoweroff"),
    ("passwd change password", "Change My Password", "", "mypass"), ("settings preferences options", "Settings", "", "page\t0"),
];
/// `act` is what a click does; `button` what that is called.
#[derive(Clone, Default, Debug)]
pub struct Line { pub label: String, pub value: String, pub button: String, pub act: String }
pub type Facts = Vec<Vec<Line>>;

/// Keep this for this user only, from the first byte: it can hold keys. All of it or none.
pub fn keep(f: &str, v: &Value) -> Res<()> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::create_dir_all(std::path::Path::new(f).parent().ok_or("no home")?)?;
    let new = f.to_string() + ".new";
    let _ = std::fs::remove_file(&new);
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&new)?.write_all(serde_json::to_string_pretty(v)?.as_bytes())?;
    Ok(std::fs::rename(new, f)?)
}
fn sh(c: &str) -> String { String::from_utf8_lossy(&crate::agent::sh(c).stderr(Stdio::null()).output().map(|o| o.stdout).unwrap_or_default()).trim().to_string() }
/// Run as root, with values as $1, $2 and text on stdin, never as part of the command.
pub fn root(c: &str, args: &[&str], input: &str) -> Res<String> {
    let mut p = Command::new("sudo").args(["-n", "bash", "-c", c, "sh"]).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    p.stdin.take().ok_or("no stdin")?.write_all(input.as_bytes())?;
    let o = p.wait_with_output()?;
    let e = String::from_utf8_lossy(&o.stderr).trim().to_string();
    if e.contains("sudo") && (e.contains("password") || e.contains("authentication") || e.contains("not allowed") || e.contains("sorry")) { return Err("Only an administrator can change this.".into()) }
    if !o.status.success() { return Err(e.lines().last().filter(|l| !l.is_empty()).unwrap_or("It did not work.").into()) }
    Ok(String::from_utf8_lossy(&o.stdout).trim().into())
}
pub fn me() -> String { std::env::var("USER").unwrap_or_default() }
fn file() -> String { std::env::var("HOME").unwrap_or_default() + "/.config/dual/settings" }
/// A person's own settings: one "name value" per line.
pub fn get(k: &str) -> Option<String> { std::fs::read_to_string(file()).ok()?.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('\t').map(String::from)) }
pub fn put(k: &str, v: &str) -> Res<()> {
    let old = std::fs::read_to_string(file()).unwrap_or_default();
    let mut l: Vec<String> = old.lines().filter(|l| !l.is_empty() && l.split('\t').next() != Some(k)).map(String::from).collect();
    l.push(format!("{k}\t{v}"));
    std::fs::create_dir_all(std::path::Path::new(&file()).parent().ok_or("no home")?)?;
    Ok(std::fs::write(file(), l.join("\n") + "\n")?)
}
pub fn forget(k: &str) -> Res<()> { let old = std::fs::read_to_string(file())?; Ok(std::fs::write(file(), old.lines().filter(|l| l.split('\t').next() != Some(k)).map(|l| format!("{l}\n")).collect::<String>())?) }
/// (name, is an administrator)
pub fn people() -> Vec<(String, bool)> {
    let group = std::fs::read_to_string("/etc/group").unwrap_or_default();
    let sudo: Vec<&str> = group.lines().find_map(|l| l.strip_prefix("sudo:")).and_then(|l| l.rsplit(':').next()).unwrap_or("").split(',').collect();
    std::fs::read_to_string("/etc/passwd").unwrap_or_default().lines().filter_map(|l| { let f: Vec<&str> = l.split(':').collect(); (1000..60000).contains(&f.get(2)?.parse::<u32>().ok()?).then(|| (f[0].to_string(), sudo.contains(&f[0]))) }).collect()
}
/// The name somebody gave; None if there is no such login.
pub fn called(who: &str) -> Option<String> {
    let all = std::fs::read_to_string("/etc/passwd").ok()?;
    let name = all.lines().map(|l| l.split(':').collect::<Vec<_>>()).find(|f| f[0] == who)?.get(4)?.to_string();
    Some(if name.trim_matches(',').is_empty() { who.into() } else { name })
}
/// Has a password.
pub fn guarded(who: &str) -> bool { !check(who, "") }
/// Is this their password?
pub fn check(who: &str, pw: &str) -> bool {
    (|| -> Res<bool> {
        let mut p = Command::new("sudo").args(["-n", "/usr/bin/dual", "check"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
        let _ = p.stdin.take().ok_or("no stdin")?.write_all(format!("{who}\n{pw}\n").as_bytes());
        Ok(p.wait()?.success())
    })().unwrap_or(false)
}
/// A time zone by its main city, and the countries that have it.
pub struct Place { pub id: String, pub city: String, pub codes: String, pub lands: Vec<String> }
pub fn places() -> Vec<Place> {
    let names = std::fs::read_to_string("/usr/share/zoneinfo/iso3166.tab").unwrap_or_default();
    let land = |c: &str| names.lines().find_map(|l| l.strip_prefix(c)?.strip_prefix('\t')).unwrap_or(c).to_string();
    std::fs::read_to_string("/usr/share/zoneinfo/zone1970.tab").unwrap_or_default().lines().filter(|l| !l.starts_with('#')).filter_map(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        let id = f.get(2)?;
        Some(Place { id: id.to_string(), city: id.rsplit('/').next()?.replace('_', " "), codes: f[0].into(), lands: f[0].split(',').map(land).collect() })
    }).collect()
}
/// The one that was chosen.
pub fn zone() -> Option<String> { std::fs::read_to_string("/etc/dual/tz").ok().map(|z| z.trim().to_string()).filter(|z| !z.is_empty()) }

/// A Wi-Fi network: how strong, 1 to 4, and whether it asks for a password.
#[derive(Clone)]
pub struct Net { pub name: String, pub bars: i32, pub locked: bool }
/// How this computer is connected: by cable, the Wi-Fi it is on, whether it could be on one, and those in reach.
#[derive(Clone, Default)]
pub struct Nets { pub online: bool, pub wired: bool, pub on: String, pub card: bool, pub list: Vec<Net> }
fn online() -> bool { std::net::TcpStream::connect_timeout(&([1, 1, 1, 1], 443).into(), std::time::Duration::from_millis(1500)).is_ok() }
pub fn nets() -> Nets {
    let mut n = Nets { wired: !sh("for d in /sys/class/net/*; do [ -e $d/device ] && [ ! -e $d/phy80211 ] && [ \"$(cat $d/carrier)\" = 1 ] && echo y; done").is_empty(), card: !sh("ls -d /sys/class/net/*/phy80211").is_empty(), online: online(), ..Default::default() };
    if n.card {
        let o = root("/etc/dual/wifi scan", &[], "").unwrap_or_default();
        for l in o.lines() { if let Some(s) = l.strip_prefix("on ") { n.on = plain(s); } }
        n.list = heard(&o);
    }
    n
}
/// What wpa_cli heard: address, frequency, strength, how it is locked, name. Each name once, strongest first.
fn heard(o: &str) -> Vec<Net> {
    let mut v: Vec<(i32, Net)> = o.lines().filter_map(|l| {
        let f: Vec<&str> = l.splitn(5, '\t').collect();
        let (db, name) = (f.get(2)?.parse::<i32>().ok()?, plain(f.get(4)?));
        (!name.trim_matches('\0').is_empty()).then(|| (db, Net { name, bars: ((db + 95) / 11).clamp(1, 4), locked: ["WPA", "WEP", "RSN", "SAE"].iter().any(|k| f[3].contains(k)) }))
    }).collect();
    v.sort_by_key(|n| -n.0);
    let mut seen = std::collections::HashSet::new();
    v.into_iter().map(|n| n.1).filter(|n| seen.insert(n.name.clone())).collect()
}
/// A name as wpa_cli writes it: \xNN, \" and \\ stand for bytes.
fn plain(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        match (b[i], b.get(i + 1)) {
            (b'\\', Some(b'x')) if s.get(i + 2..i + 4).is_some_and(|h| u8::from_str_radix(h, 16).map(|c| out.push(c)).is_ok()) => i += 4,
            (b'\\', Some(c)) => { out.push(*c); i += 2 }
            (c, _) => { out.push(c); i += 1 }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
/// What wpa_supplicant is told to join it.
fn joining(name: &str, pw: &str) -> Res<String> {
    let id: String = name.bytes().map(|b| format!("{b:02x}")).collect();
    if name.is_empty() || name.len() > 32 { return Err("That is not the name of a network.".into()) }
    let how = if pw.is_empty() { "key_mgmt=NONE".into() } else if (8..=63).contains(&pw.len()) && pw.chars().all(|c| (' '..='~').contains(&c)) { format!("key_mgmt=WPA-PSK WPA-PSK-SHA256 SAE\nieee80211w=1\npsk=\"{pw}\"") } else { return Err("A Wi-Fi password has 8 to 63 letters, digits or signs.".into()) };
    Ok(format!("network={{\nssid={id}\n{how}\n}}\n"))
}
pub fn zones(q: &str) -> Vec<String> {
    let q = q.trim().to_lowercase().replace(' ', "_");
    let mut v: Vec<String> = std::fs::read_to_string("/usr/share/zoneinfo/zone1970.tab").unwrap_or_default().lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split('\t').nth(2).map(String::from)).chain(["UTC".into()]).filter(|z| z.to_lowercase().contains(&q)).collect();
    v.sort();
    v
}
/// Any picture in the person's files whose name fits, newest first.
pub fn pictures(q: &str) -> Vec<String> {
    let mut v: Vec<(std::time::SystemTime, String)> = vec![];
    fn go(d: &std::path::Path, q: &str, deep: usize, v: &mut Vec<(std::time::SystemTime, String)>) {
        for f in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let (p, n) = (f.path(), f.file_name().to_string_lossy().to_lowercase());
            if n.starts_with('.') || v.len() > 2000 { continue }
            let Ok(t) = f.file_type() else { continue };
            if t.is_dir() { if deep < 6 { go(&p, q, deep + 1, v); } }
            else if [".png", ".jpg", ".jpeg", ".webp"].iter().any(|e| n.ends_with(e)) && n.contains(q) { v.push((f.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), p.to_string_lossy().into_owned())); }
        }
    }
    go(std::path::Path::new(&std::env::var("HOME").unwrap_or_default()), &q.trim().to_lowercase(), 0, &mut v);
    v.sort_by(|a, b| b.cmp(a));
    v.into_iter().take(20).map(|p| p.1).collect()
}
/// Pictures to choose from: ours, and what is in Pictures and Downloads.
pub fn walls() -> Vec<String> {
    let home = std::env::var("HOME").unwrap_or_default();
    let mut v = vec!["/usr/share/dual/me.png".to_string(), "/usr/share/dual/agents.png".into()];
    for d in ["/usr/share/dual/walls".to_string(), home.clone() + "/Pictures", home + "/Downloads"] {
        let mut f: Vec<String> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|f| f.path().to_string_lossy().into_owned()).filter(|f| { let l = f.to_lowercase(); !l.contains("/screenshot ") && [".png", ".jpg", ".jpeg", ".webp"].iter().any(|e| l.ends_with(e)) }).collect();
        f.sort(); v.extend(f);
    }
    v.truncate(24);
    v
}

pub fn facts() -> Facts {
    let line = |label: &str, value: String| Line { label: label.into(), value, ..Default::default() };
    let act = |label: &str, value: &str, button: &str, act: String| Line { label: label.into(), value: value.into(), button: button.into(), act };
    let read = |p: &str| std::fs::read_to_string(p).unwrap_or_default().trim().to_string();

    let mode = get("mode");
    let mut screen = vec![act("Automatic", "As large as the window or monitor", if mode.is_none() { "✓" } else { "Use" }, "mode\t".into())];
    let mut seen = vec![];
    for m in sh("cat /sys/class/drm/card0-*/modes").lines().map(String::from) { if !seen.contains(&m) && m.split('x').nth(1).and_then(|h| h.parse::<i32>().ok()).is_some_and(|h| h >= 600) { seen.push(m); } }
    seen.sort_by_key(|m| std::cmp::Reverse(m.split('x').filter_map(|n| n.parse::<u64>().ok()).product::<u64>()));
    for m in seen { screen.push(act(&m.replace('x', " × "), "", if mode.as_ref() == Some(&m) { "✓" } else { "Use" }, format!("mode\t{m}"))); }

    let dev = sh("ls /sys/class/net | grep -vx lo | head -1");
    let net = read("/etc/dual/net");
    let auto = net.starts_with("auto");
    let addr = sh(&format!("ip -o -4 addr show dev {dev} | awk '{{print $4}}'"));
    let t = std::time::Instant::now();
    let out = online();
    let ms = t.elapsed().as_millis().max(1);
    let air = nets();
    let host = read("/etc/hostname");
    let mut network = vec![
        line("Internet", if out { format!("Connected, {} ms away", ms) } else if addr.is_empty() { "No connection".into() } else { "Connected to the network, but not the internet".into() }),
        line("Wired connection", if dev.is_empty() { "No network card".into() } else { format!("{dev}, {}", read(&format!("/sys/class/net/{dev}/address"))) }),
        act("Address", &format!("{}{}", if addr.is_empty() { "None" } else { &addr }, if auto { ", from the network" } else { ", set by hand" }), "Change…", format!("ask\tAddress/bits, gateway, name server\t\tnet\t{}", if auto { "" } else { &net })),
        act("Get the address automatically", "DHCP", if auto { "✓" } else { "Use" }, "net\tauto".into()),
        line("Gateway", sh("ip route | awk '/^default/{print $3; exit}'")),
        act("Name server", &sh("awk '/^nameserver/{print $2}' /etc/resolv.conf | paste -sd ' '"), "Change…", "ask\tName servers, or nothing for the network's own\t\tdns\t".into()),
        act("This computer's name", &host, "Change…", format!("ask\tThis computer's name\t\thost\t{host}")),
    ];
    for n in air.list { let on = n.name == air.on; network.push(act(&n.name, if n.locked { "Wi-Fi, with a password" } else { "Wi-Fi, open to all" }, if on { "✓" } else { "Join" }, if on { String::new() } else if n.locked { format!("ask\tIts password\thide\twifi\t{}", n.name) } else { format!("wifi\t{}\t", n.name) })); }

    let mine = me();
    let all = people();
    let boss = all.iter().any(|p| p.0 == mine && p.1);
    let mut folk: Vec<Line> = all.iter().map(|(n, a)| act(&called(n).unwrap_or(n.clone()), &format!("{}{}{}", if *a { "Administrator" } else { "Standard" }, if *n == mine { ", you" } else { "" }, if !guarded(n) { ", no password" } else { "" }), if boss || *n == mine { "Change…" } else { "" }, if boss || *n == mine { format!("person\t{n}\t{}", *a as u8) } else { String::new() })).collect();
    folk.push(act("Add a person", "They get their own apps, files and settings", "Add…", "ask\tThe new person's login name\t\tnew\t".into()));
    folk.push(act("Lock", "Super+L. Agents keep working", "Lock", "lock".into()));
    folk.push(act("Log out", "Closes your apps", "Log Out", "out".into()));

    let zone = zone().unwrap_or_else(|| "UTC".into());
    let half = get("clock").as_deref() == Some("12");
    let date = vec![
        act("Time zone", &zone.replace('_', " "), "Change…", "ask\tA city, such as Paris\t\ttz\t".into()),
        act("24-hour clock", "", if half { "Off" } else { "On" }, format!("clock\t{}", if half { "24" } else { "12" })),
    ];

    let mut apps = crate::apps::Apps::default();
    apps.scan();
    let files: Vec<(String, String)> = apps.here.iter().map(|a| (a.name.clone(), format!("/usr/share/applications/{}.desktop", a.id))).filter(|f| std::path::Path::new(&f.1).exists()).collect();
    let owners = crate::store::from(&files.iter().map(|f| f.1.clone()).collect::<Vec<_>>());
    let mut soft = vec![act("Everything", "Get the newest version of all apps and the system", "Update", "update".into())];
    for (n, f) in &files { if let Some(p) = owners.get(f) { soft.push(act(n, p, "Remove…", format!("sure\tRemove {n}\tdrop\t{p}"))); } }

    for a in apps.here.iter().filter(|a| crate::workshop::made(&a.id)) { soft.push(act(&a.name, "Made here", "Remove…", format!("sure\tRemove {}\tuninstall\t{}\t{}", a.name, a.id, a.name))); }
    soft[1..].sort_by_key(|l| l.label.to_lowercase());
    let mem = read("/proc/meminfo").lines().next().and_then(|l| l.split_whitespace().nth(1)?.parse::<f32>().ok()).unwrap_or(0.0) / 1048576.0;
    let up = read("/proc/uptime").split('.').next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    let machine = vec![
        line("Name", host), line("System", format!("Dual on {}, Linux {}", sh(". /etc/os-release; echo \"$PRETTY_NAME\""), read("/proc/sys/kernel/osrelease"))),
        line("Processor", format!("{} cores", std::thread::available_parallelism().map_or(1, |n| n.get()))), line("Memory", format!("{mem:.0} GB")),
        line("Storage", sh("df -h / | awk 'NR==2{print $4 \" free of \" $2}'")), line("Running for", if up >= 86400 { format!("{} days", up / 86400) } else if up >= 3600 { format!("{} h {} min", up / 3600, up / 60 % 60) } else { format!("{} min", up / 60) }),
        act("Take a screenshot", "Cmd or Ctrl + Shift + 3, 4 or 5. Saved in Pictures", "Take", "snap\tbar".into()),
        act("Restart", "", "Restart…", "sure\tRestart Now\tpower\treboot".into()), act("Shut down", "", "Shut Down…", "sure\tShut Down Now\tpower\tpoweroff".into()),
    ];
    let (l, k) = (get("lang").unwrap_or("en_US".into()), crate::keys::mine());
    let tongue = crate::words::ALL.iter().map(|w| act(w.1, "Language. Apps change when they are opened again", if w.0 == l { "✓" } else { "Use" }, format!("lang\t{}", w.0)))
        .chain(crate::keys::all().map(|w| act(w.1, "Keyboard", if w.0 == k { "✓" } else { "Use" }, format!("keys\t{}", w.0)))).collect();
    vec![vec![], screen, network, folk, date, soft, machine, tongue]
}

fn login(n: &str) -> Res<&str> {
    let ok = (1..=30).contains(&n.len()) && n.starts_with(|c: char| c.is_ascii_lowercase()) && n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_'));
    if ok { Ok(n) } else { Err("A login name has small letters, digits, - and _, and starts with a letter.".into()) }
}
/// The name servers that were set, or None for the network's own.
fn dns() -> Option<String> { let t = std::fs::read_to_string("/etc/dual/net").ok()?; let f: Vec<&str> = t.split_whitespace().collect(); f.get(if f.first() == Some(&"auto") { 1 } else { 2 }..).filter(|d| !d.is_empty()).map(|d| d.join(" ")) }
/// "ADDRESS/BITS GATEWAY DNS", with commas or spaces.
fn address(s: &str) -> Option<String> {
    let f: Vec<&str> = s.split([' ', ',']).filter(|p| !p.is_empty()).collect();
    let ip = |s: &str| s.parse::<std::net::Ipv4Addr>().is_ok();
    let (a, b) = f.first()?.split_once('/')?;
    (f.len() == 3 && ip(a) && b.parse::<u8>().is_ok_and(|b| (1..=30).contains(&b)) && ip(f[1]) && ip(f[2])).then(|| f.join(" "))
}

/// Make a change. What to tell the person, if anything.
pub fn apply(what: &str) -> Res<String> {
    let f: Vec<&str> = what.split('\t').collect();
    let (a, b) = (f.get(1).copied().unwrap_or(""), f.get(2).copied().unwrap_or(""));
    // What is told on stdin goes by lines.
    if b.contains(char::is_control) { return Err("That has signs in it that cannot be typed.".into()) }
    Ok(match f[0] {
        // A picture from the web is kept in Pictures.
        "fetch" => {
            let dir = std::env::var("HOME")? + "/Pictures";
            std::fs::create_dir_all(&dir)?;
            let name: String = a.split(['?', '#']).next().unwrap_or("").rsplit('/').next().unwrap_or("").chars().filter(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_')).collect();
            let to = format!("{dir}/{}", if name.is_empty() || name.starts_with('.') { "wallpaper".into() } else { name });
            let o = Command::new("curl").args(["-fsSL", "--proto", "=http,https", "--max-time", "60", "--max-filesize", "60000000", "-o", &to, "--", a]).output()?;
            if !o.status.success() { return Err(format!("It could not be downloaded: {}", String::from_utf8_lossy(&o.stderr).trim()).into()) }
            to
        }
        "tz" => { if !zones("").iter().any(|z| z == a) { return Err(format!("There is no time zone {a}.").into()) } root("echo \"$1\" > /etc/dual/tz", &[a], "")?; String::new() }
        "host" => {
            if a.is_empty() || a.len() > 60 || !a.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') || a.starts_with('-') { return Err("A name has letters, digits and -.".into()) }
            root("echo \"$1\" > /etc/hostname && hostname \"$1\" && echo \"127.0.0.1 localhost $1\" > /etc/hosts", &[a], "")?; format!("This computer is now called {a}.")
        }
        "net" => {
            let new = if a.trim() == "auto" { format!("auto {}", dns().unwrap_or_default()) } else { address(a).ok_or("Give an address, a gateway and a name server, such as 192.168.1.20/24 192.168.1.1 1.1.1.1")? };
            // A connection that does not work is put back.
            root("cp /etc/dual/net /tmp/net.was; echo \"$1\" > /etc/dual/net; dual net; gw=$(ip route | awk '/^default/{print $3; exit}'); [ -n \"$gw\" ] && ping -c 3 -w 4 \"$gw\" >/dev/null && exit 0; cp /tmp/net.was /etc/dual/net; dual net; echo 'The gateway did not answer, so the old connection is back.' >&2; exit 1", &[&new], "")?; "Connected.".into()
        }
        "wifi" => { root("/etc/dual/wifi join", &[], &joining(a, b)?).map_err(|_| "It did not connect. The password may be wrong, or the network too far away.")?; "Connected.".into() }
        "called" => {
            login(a)?;
            let n = b.trim();
            if n.is_empty() || n.chars().count() > 60 || n.contains(|c: char| c == ':' || c.is_control()) { return Err("A name has up to 60 letters, and no colon.".into()) }
            root("usermod -c \"$2\" \"$1\"", &[a, n], "")?; String::new()
        }
        "dns" => {
            let v: Vec<&str> = a.split([' ', ',']).filter(|p| !p.is_empty()).collect();
            if !v.iter().all(|s| s.parse::<std::net::IpAddr>().is_ok()) { return Err("Name servers are addresses, such as 1.1.1.1 1.0.0.1".into()) }
            let now = std::fs::read_to_string("/etc/dual/net")?;
            let f: Vec<&str> = now.split_whitespace().collect();
            let head = if f.first() == Some(&"auto") { "auto".into() } else if v.is_empty() { return Err("With an address set by hand, there has to be a name server.".into()) } else { f[..2.min(f.len())].join(" ") };
            root("echo \"$1\" > /etc/dual/net; dual net", &[&format!("{head} {}", v.join(" "))], "")?; String::new()
        }
        "adduser" => {
            login(a)?;
            root("id \"$1\" >/dev/null 2>&1 && { echo \"There is already a $1.\" >&2; exit 1; }; useradd -m -c \"$1\" -s /bin/bash \"$1\" && chmod 700 \"/home/$1\" && passwd -dq \"$1\"", &[a], "")?;
            if !b.is_empty() { root("chpasswd", &[], &format!("{a}:{b}\n"))?; }
            format!("{a} can log in now.")
        }
        "passwd" => { login(a)?; if b.is_empty() { root("passwd -dq \"$1\"", &[a], "")?; format!("{a} has no password now.") } else { root("chpasswd", &[], &format!("{a}:{b}\n"))?; "The password is changed.".into() } }
        "admin" => {
            login(a)?;
            if b == "0" && people().iter().filter(|p| p.1).count() < 2 { return Err("Somebody has to be the administrator.".into()) }
            root(if b == "1" { "gpasswd -a \"$1\" sudo" } else { "gpasswd -d \"$1\" sudo" }, &[a], "")?; String::new()
        }
        "deluser" => { login(a)?; if a == me() { return Err("You are logged in as this person.".into()) } root("userdel -r \"$1\" 2>/dev/null", &[a], "")?; format!("{a} is removed.") }
        "drop" => { crate::store::remove(a)?; "Removed.".into() }
        "update" => match crate::store::upgrade()? { 0 => "Everything is up to date.".into(), n => format!("{n} updated.") },
        "power" => { root(if a == "reboot" { "reboot" } else { "poweroff" }, &[], "")?; String::new() }
        w => return Err(format!("no setting {w}").into()),
    })
}

#[test]
fn input_is_checked() {
    assert_eq!(address("192.168.1.20/24, 192.168.1.1 1.1.1.1").as_deref(), Some("192.168.1.20/24 192.168.1.1 1.1.1.1"));
    assert!(address("192.168.1.20 192.168.1.1 1.1.1.1").is_none() && address("1.2.3.4/24 a b").is_none() && address("").is_none());
    assert!(login("ann-2").is_ok() && login("Ann").is_err() && login("a b").is_err() && login("").is_err() && login("a;b").is_err());
    let n = heard("bssid / frequency / signal level / flags / ssid\naa\t2412\t-80\t[WPA2-PSK-CCMP][ESS]\tCaf\\xc3\\xa9\nbb\t5180\t-40\t[WPA2-PSK-CCMP][ESS]\tCaf\\xc3\\xa9\ncc\t2412\t-70\t[ESS]\tOpen \\\"x\\\"\ndd\t2412\t-70\t[ESS]\t\n");
    assert_eq!(n.iter().map(|n| (n.name.as_str(), n.bars, n.locked)).collect::<Vec<_>>(), [("Café", 4, true), ("Open \"x\"", 2, false)]);
    assert!(joining("a", "short").is_err() && joining("a", "long enough\"\n}").is_err() && joining("é", "").unwrap().contains("ssid=c3a9\n"));
}
