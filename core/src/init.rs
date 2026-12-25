//! What the kernel starts, and the few things here that need root. `/sbin/init`, `reboot` and `poweroff` are this program under those names.
use crate::Res;
use std::{ffi::CString, fs, io::{BufRead, Read}, net::Ipv4Addr, os::unix::process::CommandExt, path::Path, process::Command, time::{Duration, Instant}};

fn c(s: &str) -> CString { CString::new(s).unwrap_or_default() }
fn read(p: impl AsRef<Path>) -> String { fs::read_to_string(p).unwrap_or_default().trim().to_string() }
fn ok(r: i32) -> std::io::Result<i32> { if r < 0 { Err(std::io::Error::last_os_error()) } else { Ok(r) } }
fn mount(what: &str, to: &str, kind: &str, flags: libc::c_ulong, how: &str) -> std::io::Result<i32> { unsafe { ok(libc::mount(c(what).as_ptr(), c(to).as_ptr(), c(kind).as_ptr(), flags, c(how).as_ptr().cast())) } }
fn me(arg: &str) -> Command { let mut p = Command::new("/proc/self/exe"); p.arg0("dual").arg(arg); p }
fn ls(p: &str) -> Vec<String> { let mut v: Vec<String> = fs::read_dir(p).into_iter().flatten().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect(); v.sort(); v }

/// Under another name, or with a first word that is for root. None: it is the desktop.
pub fn as_told(a: &[String]) -> Option<Res<()>> {
    match a.first().and_then(|n| n.rsplit('/').next()).unwrap_or("") {
        "init" if std::process::id() == 1 => first(),
        n @ ("reboot" | "poweroff" | "halt" | "shutdown") => return Some(power(n == "reboot" || a.iter().any(|x| x == "-r"))),
        _ => {}
    }
    Some(match a.get(1)?.as_str() {
        "net" => net(),
        "rest" => rest(),
        // Is this their password? Name and password come on stdin.
        "check" => {
            let mut l = std::io::stdin().lock().lines().map_while(Result::ok); let (who, pw) = (l.next().unwrap_or_default(), l.next().unwrap_or_default());
            if right(&who, &pw) { return Some(Ok(())) }
            if !pw.is_empty() { std::thread::sleep(Duration::from_secs(1)); }
            std::process::exit(1)
        }
        _ => return None,
    })
}

// ---- the first process ----

/// The C library would take 2 MB at a time for every thread; without that a program holds less than half as much memory.
const LEAN: (&str, &str) = ("GLIBC_TUNABLES", "glibc.malloc.hugetlb=0");
/// Only what the desktop needs comes first; the rest goes on beside it.
fn first() -> ! {
    std::env::set_var("PATH", "/usr/sbin:/usr/bin"); std::env::set_var(LEAN.0, LEAN.1);
    for (what, to, kind, how) in [("proc", "/proc", "proc", ""), ("sys", "/sys", "sysfs", ""), ("devpts", "/dev/pts", "devpts", "gid=5,mode=620,ptmxmode=666"), ("shm", "/dev/shm", "tmpfs", "mode=1777"), ("tmp", "/tmp", "tmpfs", "mode=1777"), ("run", "/run", "tmpfs", "mode=755")] {
        let _ = fs::create_dir(to);
        if let Err(e) = mount(what, to, kind, libc::MS_NOSUID, how) { eprintln!("{to}: {e}"); }
    }
    for (to, at) in [("/proc/self/fd", "/dev/fd"), ("/proc/self/fd/0", "/dev/stdin"), ("/proc/self/fd/1", "/dev/stdout"), ("/proc/self/fd/2", "/dev/stderr")] { let _ = std::os::unix::fs::symlink(to, at); }
    let name = read("/etc/hostname");
    unsafe {
        libc::sethostname(name.as_ptr().cast(), name.len());
        // Ctrl+Alt+Del would pull the plug.
        libc::reboot(libc::RB_DISABLE_CAD);
        libc::setrlimit(libc::RLIMIT_NOFILE, &libc::rlimit { rlim_cur: 1024, rlim_max: 524288 });
    }
    let _ = up("lo", true);
    // Anybody may ping.
    let _ = fs::write("/proc/sys/net/ipv4/ping_group_range", "0 2147483647");
    // The event numbers depend on the order things were found in.
    for e in ls("/sys/class/input").iter().filter(|e| e.starts_with("event")) {
        let n = read(format!("/sys/class/input/{e}/device/name"));
        let to = if n.contains("Tablet") || n.contains("Mouse") { "pointer" } else if n.contains("Keyboard") || n.contains("keyboard") { "keyboard" } else { continue };
        let _ = std::os::unix::fs::symlink(e, format!("/dev/input/human-{to}"));
    }
    if let Err(e) = me("rest").spawn() { eprintln!("the rest: {e}"); }
    loop {
        let went = session().unwrap_or_else(|e| { eprintln!("no session: {e}"); 0 });
        while Path::new("/run/down").exists() { bury(0); std::thread::sleep(Duration::from_millis(20)); }
        // Whatever it left behind.
        for how in [libc::SIGTERM, libc::SIGKILL] {
            for p in ls("/proc") { if let Ok(n) = p.parse::<i32>() { if fs::metadata(format!("/proc/{p}")).is_ok_and(|m| went != 0 && std::os::unix::fs::MetadataExt::uid(&m) == went) { unsafe { libc::kill(n, how); } } } }
            let t = Instant::now();
            while t.elapsed() < Duration::from_millis(300) { bury(0); std::thread::sleep(Duration::from_millis(10)); }
        }
    }
}
/// Everybody's orphans end up here. With a process to wait for, until that one is gone.
fn bury(until: i32) { loop { let p = unsafe { libc::waitpid(-1, std::ptr::null_mut(), if until == 0 { libc::WNOHANG } else { 0 }) }; if p == until || p <= 0 { return } } }

/// Somebody who can log in.
pub struct Person { pub uid: u32, pub gid: u32, pub home: String }
fn person(n: &str) -> Option<Person> { read("/etc/passwd").lines().map(|l| l.split(':').collect::<Vec<_>>()).find(|f| f.len() > 6 && f[0] == n).and_then(|f| Some(Person { uid: f[2].parse().ok()?, gid: f[3].parse().ok()?, home: f[5].into() })) }
fn secret(who: &str) -> Option<String> { read("/etc/shadow").lines().find_map(|l| Some(l.strip_prefix(who)?.strip_prefix(':')?.split(':').next()?.to_string())) }

#[link(name = "crypt")]
extern "C" { fn crypt(key: *const libc::c_char, how: *const libc::c_char) -> *const libc::c_char; }
/// Is this the password? Someone without one gets in with anything.
fn right(who: &str, pw: &str) -> bool {
    let Some(s) = secret(who) else { return false };
    if s.is_empty() { return true }
    let h = unsafe { let h = crypt(c(pw).as_ptr(), c(&s).as_ptr()); if h.is_null() { return false } std::ffi::CStr::from_ptr(h) };
    s.len() > 12 && h.to_bytes() == s.as_bytes()
}
/// One program owns the screen, the input and every app. Runs it as whoever was here last, unless /run/dual/next (name, password) says somebody
/// else and the password is right; until it ends. Whose it was.
fn session() -> Res<u32> {
    const LAST: &str = "/etc/dual/user";
    let (mut lock, mut let_in) = (Path::new("/run/dual/out").exists(), false);
    if let Ok(t) = fs::read_to_string("/run/dual/next") {
        let mut l = t.lines(); let (who, pw) = (l.next().unwrap_or(""), l.next().unwrap_or(""));
        if person(who).is_some_and(|p| p.uid >= 1000) && right(who, pw) { fs::write(LAST, format!("{who}\n"))?; (let_in, lock) = (true, false); } else { lock = true; }
    }
    let _ = fs::remove_dir_all("/run/dual");
    let who = Some(read(LAST)).filter(|w| person(w).is_some()).unwrap_or("dual".into());
    let p = person(&who).ok_or("nobody can log in")?;
    // Someone with a password starts at the lock, unless they just gave it.
    lock |= !let_in && secret(&who).is_some_and(|s| !s.is_empty());
    let own = |f: &str| std::os::unix::fs::chown(f, Some(p.uid), None);
    fs::create_dir("/run/dual")?; own("/run/dual")?; fs::set_permissions("/run/dual", std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    own("/dev/dri/card0")?;
    for e in ls("/dev/input") { if e.starts_with("event") { own(&format!("/dev/input/{e}"))?; } }
    let zone = read("/etc/dual/tz");
    let mut s = Command::new("/usr/bin/dual");
    s.env_clear().envs([("PATH", format!("{}/.local/bin:/usr/local/bin:/usr/local/sbin:/usr/bin:/usr/sbin", p.home)), ("HOME", p.home.clone()), ("USER", who.clone()), ("LOGNAME", who.clone()), ("SHELL", "/bin/bash".into()), ("TZ", if zone.is_empty() { "UTC".into() } else { zone }), ("DUAL_LOCK", if lock { "1" } else { "" }.into()),
        ("LANG", "en_US.UTF-8".into()), ("XDG_RUNTIME_DIR", "/run/dual".into()), ("GDK_BACKEND", "wayland".into()), ("ADW_DEBUG_COLOR_SCHEME", "prefer-dark".into()), ("QT_QPA_PLATFORM", "wayland".into()), ("RUST_BACKTRACE", "1".into()), (LEAN.0, LEAN.1.into())]);
    let (name, uid, gid, home) = (c(&who), p.uid, p.gid, c(&p.home));
    unsafe { s.pre_exec(move || { ok(libc::setsid())?; ok(libc::initgroups(name.as_ptr(), gid as _))?; ok(libc::setgid(gid))?; ok(libc::setuid(uid))?; libc::chdir(home.as_ptr()); Ok(()) }); }
    bury(s.spawn()?.id() as i32);
    Ok(p.uid)
}

/// Everything running gets a moment to end; then the disk is left clean.
fn power(again: bool) -> Res<()> {
    if unsafe { libc::getuid() } != 0 { return Err(Command::new("sudo").args(["-n", if again { "reboot" } else { "poweroff" }]).exec().into()) }
    fs::write("/run/down", "")?;
    unsafe {
        // Whoever asked is not kept waiting, and so can end too.
        if ok(libc::fork())? != 0 { return Ok(()) }
        libc::setsid(); libc::signal(libc::SIGHUP, libc::SIG_IGN); libc::signal(libc::SIGPIPE, libc::SIG_IGN);
        // The first process and this one are left.
        let alone = |ms| { let t = Instant::now(); while t.elapsed() < Duration::from_millis(ms) && ls("/proc").iter().any(|p| p.parse::<u32>().is_ok_and(|n| n > 1 && n != std::process::id() && fs::read(format!("/proc/{p}/cmdline")).is_ok_and(|c| !c.is_empty()))) { std::thread::sleep(Duration::from_millis(5)); } };
        libc::kill(-1, libc::SIGTERM); alone(2000); libc::kill(-1, libc::SIGKILL); alone(500);
        libc::sync();
        for l in read("/proc/mounts").lines().rev() { let f: Vec<&str> = l.split(' ').collect(); if f[0].starts_with("/dev/") { if f[1] != "/" { libc::umount2(c(f[1]).as_ptr(), 0); } else { let _ = mount("", "/", "", libc::MS_REMOUNT | libc::MS_RDONLY, ""); } } }
        libc::reboot(if again { libc::RB_AUTOBOOT } else { libc::RB_POWER_OFF });
    }
    Err(std::io::Error::last_os_error().into())
}

/// What can come a little later than the screen.
fn rest() -> Res<()> {
    let net = std::thread::spawn(|| { let _ = me("net").status(); });
    // Who this computer is, for programs that ask.
    if read("/etc/machine-id").len() != 32 { let mut b = [0u8; 16]; fs::File::open("/dev/urandom")?.read_exact(&mut b)?; fs::write("/etc/machine-id", b.map(|b| format!("{b:02x}")).concat() + "\n")?; }
    // Skills live on their own disk, so that resetting the system keeps what was learned.
    const SKILLS: &str = "/home/dual/skills";
    if Path::new("/dev/vdb").exists() {
        let on = || mount("/dev/vdb", SKILLS, "ext4", libc::MS_NOSUID, "").is_ok();
        // That feature is read whole every time the disk is mounted.
        if !on() { let _ = Command::new("mkfs.ext4").args(["-q", "-O", "^orphan_file", "-L", "skills", "/dev/vdb"]).status(); on(); }
        if let Some(p) = person("dual") { let _ = std::os::unix::fs::chown(SKILLS, Some(p.uid), Some(p.gid)); }
    }
    // A graphics card for models, where this system was built for one.
    if Path::new("/usr/bin/nvidia-modprobe").exists() && ls("/sys/bus/pci/devices").iter().any(|d| read(format!("/sys/bus/pci/devices/{d}/vendor")) == "0x10de") {
        let _ = Command::new("modprobe").args(["nvidia-drm", "modeset=1"]).status();
        let _ = Command::new("nvidia-modprobe").args(["-c0", "-m", "-u"]).status();
    }
    let _ = net.join();
    // When nothing goes on, what was read from the disk is forgotten and free memory is put together, so that it goes back to the computer around a VM.
    loop {
        std::thread::sleep(Duration::from_secs(120));
        let cached = read("/proc/meminfo").lines().find_map(|l| l.strip_prefix("Cached:")?.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0);
        if read("/proc/loadavg").split(' ').next().and_then(|l| l.parse::<f32>().ok()).is_some_and(|l| l < 0.2) && cached > 400_000 { let _ = fs::write("/proc/sys/vm/drop_caches", "3"); let _ = fs::write("/proc/sys/vm/compact_memory", "1"); }
    }
}

// ---- the network ----

/// One question to the kernel about a network card.
fn card(dev: &str, what: libc::Ioctl, f: impl FnOnce(&mut libc::ifreq)) -> std::io::Result<libc::ifreq> {
    unsafe {
        let mut r: libc::ifreq = std::mem::zeroed();
        for (a, b) in r.ifr_name.iter_mut().zip(dev.bytes().take(15)) { *a = b as _; }
        f(&mut r);
        let s = ok(libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0))?;
        let e = ok(libc::ioctl(s, what, &mut r)); libc::close(s); e.map(|_| r)
    }
}
fn sock(a: Ipv4Addr) -> libc::sockaddr { unsafe { let mut s: libc::sockaddr_in = std::mem::zeroed(); s.sin_family = libc::AF_INET as _; s.sin_addr.s_addr = u32::from(a).to_be(); std::mem::transmute(s) } }
fn up(dev: &str, on: bool) -> std::io::Result<()> {
    let now = card(dev, libc::SIOCGIFFLAGS as _, |_| {})?;
    card(dev, libc::SIOCSIFFLAGS as _, |r| unsafe { let f = now.ifr_ifru.ifru_flags; r.ifr_ifru.ifru_flags = if on { f | libc::IFF_UP as i16 } else { f & !(libc::IFF_UP as i16) }; }).map(|_| ())
}
/// Give the card this address, and with it the way out. The address 0.0.0.0 takes it all away.
fn give(dev: &str, a: Ipv4Addr, bits: u32, gate: Option<Ipv4Addr>) -> std::io::Result<()> {
    card(dev, libc::SIOCSIFADDR as _, |r| r.ifr_ifru.ifru_addr = sock(a))?;
    if a.is_unspecified() { return Ok(()) }
    card(dev, libc::SIOCSIFNETMASK as _, |r| r.ifr_ifru.ifru_netmask = sock(Ipv4Addr::from(u32::MAX.checked_shl(32 - bits).unwrap_or(0))))?;
    let Some(g) = gate else { return Ok(()) };
    unsafe {
        let mut r: libc::rtentry = std::mem::zeroed();
        let name = c(dev);
        (r.rt_dst, r.rt_genmask, r.rt_gateway, r.rt_flags, r.rt_dev) = (sock(Ipv4Addr::UNSPECIFIED), sock(Ipv4Addr::UNSPECIFIED), sock(g), libc::RTF_UP | libc::RTF_GATEWAY, name.as_ptr() as _);
        let s = ok(libc::socket(libc::AF_INET, libc::SOCK_DGRAM, 0))?; let e = ok(libc::ioctl(s, libc::SIOCADDRT as _, &r)); libc::close(s); e.map(|_| ())
    }
}
fn names(dns: &str) { if !dns.is_empty() { let _ = fs::write("/etc/resolv.conf", dns.split_whitespace().map(|d| format!("nameserver {d}\n")).collect::<String>()); } }

/// What a network lends.
#[derive(Clone, Debug, PartialEq)]
struct Lease { ip: Ipv4Addr, bits: u32, gate: Option<Ipv4Addr>, dns: String, server: [u8; 4], secs: u64 }
/// A DHCP message: 1 asks who is there, 3 takes what was offered.
fn letter(kind: u8, id: u32, mac: &[u8; 6], want: Option<&Lease>) -> Vec<u8> {
    let mut b = vec![0u8; 240];
    (b[0], b[1], b[2]) = (1, 1, 6);
    b[4..8].copy_from_slice(&id.to_be_bytes());
    b[10] = 0x80; // Answer to everybody: there is no address here yet.
    b[28..34].copy_from_slice(mac); b[236..240].copy_from_slice(&[99, 130, 83, 99]);
    b.extend([53, 1, kind, 55, 3, 1, 3, 6]);
    if let Some(l) = want { b.extend([50, 4]); b.extend(l.ip.octets()); if kind == 3 { b.extend([54, 4]); b.extend(l.server); } }
    let name = read("/etc/hostname"); if !name.is_empty() && name.len() < 60 { b.extend([12, name.len() as u8]); b.extend(name.bytes()); }
    b.push(255); b.resize(b.len().max(300), 0); b
}
/// What kind of answer this is, and what is in it.
fn heard(b: &[u8], id: u32) -> Option<(u8, Lease)> {
    if b.len() < 241 || b[0] != 2 || b[4..8] != id.to_be_bytes() || b[236..240] != [99, 130, 83, 99] { return None }
    let four = |o: &[u8]| Some(Ipv4Addr::from(<[u8; 4]>::try_from(o.get(..4)?).ok()?));
    let (mut kind, mut l, mut i) = (0, Lease { ip: four(&b[16..])?, bits: 24, gate: None, dns: String::new(), server: [0; 4], secs: 86400 }, 240);
    while i + 1 < b.len() && b[i] != 255 {
        if b[i] == 0 { i += 1; continue }
        let o = b.get(i + 2..i + 2 + b[i + 1] as usize)?;
        match b[i] {
            53 => kind = *o.first()?, 1 => l.bits = u32::from(four(o)?).leading_ones(), 3 => l.gate = four(o), 54 => l.server = four(o)?.octets(), 51 => l.secs = u32::from(four(o)?) as u64,
            6 => l.dns = o.chunks_exact(4).filter_map(four).map(|a| a.to_string()).collect::<Vec<_>>().join(" "),
            _ => {}
        }
        i += 2 + o.len();
    }
    Some((kind, l))
}
/// Ask the network for an address, for this long.
fn lease(dev: &str, was: Option<&Lease>, secs: u64) -> Res<Lease> {
    use std::os::fd::{AsRawFd, FromRawFd};
    let mac = unsafe { card(dev, libc::SIOCGIFHWADDR as _, |_| {})?.ifr_ifru.ifru_hwaddr.sa_data };
    let mac: [u8; 6] = std::array::from_fn(|i| mac[i] as u8);
    let s = unsafe {
        let s = std::net::UdpSocket::from_raw_fd(ok(libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0))?);
        let one = 1i32; let (f, n) = (s.as_raw_fd(), c(dev));
        for o in [libc::SO_REUSEADDR, libc::SO_BROADCAST] { ok(libc::setsockopt(f, libc::SOL_SOCKET, o, (&raw const one).cast(), 4))?; }
        ok(libc::setsockopt(f, libc::SOL_SOCKET, libc::SO_BINDTODEVICE, n.as_ptr().cast(), n.as_bytes().len() as _))?;
        let mut a: libc::sockaddr_in = std::mem::zeroed(); a.sin_family = libc::AF_INET as _; a.sin_port = 68u16.to_be();
        ok(libc::bind(f, (&raw const a).cast(), std::mem::size_of_val(&a) as _))?; s
    };
    let id = { let mut b = [0u8; 4]; fs::File::open("/dev/urandom")?.read_exact(&mut b)?; u32::from_ne_bytes(b) };
    let end = Instant::now() + Duration::from_secs(secs);
    let (mut pick, mut b): (Option<Lease>, _) = (None, [0u8; 1500]);
    let mut wait = 250;
    while Instant::now() < end {
        let _ = s.send_to(&letter(if pick.is_some() { 3 } else { 1 }, id, &mac, pick.as_ref().or(was)), (Ipv4Addr::BROADCAST, 67));
        let t = Instant::now() + Duration::from_millis(wait); wait = (wait * 2).min(4000);
        while let Some(left) = t.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) {
            s.set_read_timeout(Some(left))?;
            let Ok(n) = s.recv(&mut b) else { break };
            match (heard(&b[..n], id), &pick) { (Some((2, l)), None) => { pick = Some(l); wait = 250; break } (Some((5, l)), Some(_)) => return Ok(l), (Some((6, _)), _) => { pick = None; break } _ => {} }
        }
    }
    Err("the network gave no address".into())
}

/// Bring up the network as /etc/dual/net says: "auto DNS", or "ADDRESS/BITS GATEWAY DNS". A cable goes before Wi-Fi.
/// DNS is one server or more; without any, "auto" takes the network's own.
/// Then a copy of this stays: it keeps the address, and starts over when a cable comes in or goes.
fn net() -> Res<()> {
    const PID: &str = "/run/net.pid";
    if let Some(p) = read(PID).parse::<u32>().ok().filter(|p| *p != std::process::id()) { if read(format!("/proc/{p}/cmdline")).contains("net") { unsafe { libc::kill(p as i32, libc::SIGKILL); } } }
    let all: Vec<String> = ls("/sys/class/net").into_iter().filter(|d| Path::new(&format!("/sys/class/net/{d}/device")).exists()).collect();
    let (air, wire): (Vec<_>, Vec<_>) = all.iter().cloned().partition(|d| Path::new(&format!("/sys/class/net/{d}/phy80211")).exists());
    for d in &wire { let _ = up(d, true); }
    let cable = || wire.iter().find(|d| read(format!("/sys/class/net/{d}/carrier")) == "1").cloned();
    // A card needs a moment to see its cable.
    let t = Instant::now();
    while cable().is_none() && !wire.is_empty() && t.elapsed() < Duration::from_secs(3) { std::thread::sleep(Duration::from_millis(2)); }
    let plugged = cable();
    let mut dev = plugged.clone();
    if dev.is_none() && !air.is_empty() && Command::new("/etc/dual/wifi").arg("up").status()?.success() { dev = air.first().cloned(); }
    let how = read("/etc/dual/net"); let mut how = how.split_whitespace();
    let addr = how.next().unwrap_or("auto").to_string();
    let gate = if addr == "auto" { None } else { how.next().and_then(|g| g.parse().ok()) };
    let dns = how.collect::<Vec<_>>().join(" ");
    names(&dns);
    for d in &all { let _ = give(d, Ipv4Addr::UNSPECIFIED, 0, None); }
    let take = |dev: &str, l: &Lease, was: Option<&Lease>| -> Res<()> { if was.is_none_or(|w| (w.ip, w.bits, w.gate) != (l.ip, l.bits, l.gate)) { give(dev, l.ip, l.bits, l.gate)?; } if dns.is_empty() { names(&l.dns); } Ok(()) };
    let mut has = None;
    let went = match &dev {
        None => Err("no cable, and no Wi-Fi known".into()),
        Some(d) if addr != "auto" => (|| { let (a, bits) = addr.split_once('/').ok_or("that is not an address")?; Ok(give(d, a.parse()?, bits.parse()?, gate)?) })(),
        // Without an answer now, one may come later.
        Some(d) => { has = lease(d, None, 5).ok(); has.as_ref().map_or(Ok(()), |l| take(d, l, None)) }
    };
    unsafe {
        if ok(libc::fork())? != 0 { return went }
        libc::setsid(); let n = libc::open(c"/dev/null".as_ptr(), libc::O_RDWR); for f in 0..3 { libc::dup2(n, f); }
    }
    fs::write(PID, std::process::id().to_string())?;
    let after = |l: &Option<Lease>| Instant::now() + Duration::from_secs(l.as_ref().map_or(5, |l| (l.secs / 2).clamp(30, 1 << 30)));
    let (mut ends, mut ask) = (Instant::now() + Duration::from_secs(has.as_ref().map_or(0, |l| l.secs)), after(&has));
    loop {
        std::thread::sleep(Duration::from_secs(2));
        if cable() != plugged { return Err(me("net").exec().into()) }
        let Some(dev) = dev.as_ref().filter(|_| addr == "auto" && Instant::now() > ask) else { continue };
        match lease(dev, has.as_ref(), 5) {
            Ok(l) => { let _ = take(dev, &l, has.as_ref()); ends = Instant::now() + Duration::from_secs(l.secs); has = Some(l); }
            Err(_) if has.is_some() && Instant::now() > ends => { let _ = give(dev, Ipv4Addr::UNSPECIFIED, 0, None); has = None; }
            Err(_) => if let Some(l) = &mut has { l.secs = (l.secs / 2).max(60); }
        }
        ask = after(&has);
    }
}

#[test]
fn letters_are_read() {
    let mut b = letter(1, 7, &[1, 2, 3, 4, 5, 6], None);
    assert!(heard(&b, 7).is_none(), "a question is not an answer");
    b.truncate(240); b[0] = 2; b[16..20].copy_from_slice(&[10, 0, 2, 15]);
    b.extend([53, 1, 5, 0, 1, 4, 255, 255, 240, 0, 3, 4, 10, 0, 2, 2, 6, 8, 1, 1, 1, 1, 1, 0, 0, 1, 51, 4, 0, 0, 14, 16, 54, 4, 10, 0, 2, 2, 255]);
    let (k, l) = heard(&b, 7).unwrap();
    assert_eq!((k, l), (5, Lease { ip: [10, 0, 2, 15].into(), bits: 20, gate: Some([10, 0, 2, 2].into()), dns: "1.1.1.1 1.0.0.1".into(), server: [10, 0, 2, 2], secs: 3600 }));
    assert!(heard(&b, 8).is_none() && heard(&b[..262], 7).is_none(), "somebody else's, or cut off");
}
