//! Programs from Ubuntu's store. What agents and people make here is in workshop.rs.
use crate::{settings::root, Res};
use std::{collections::HashMap, process::Command};

const APT: &str = "export DEBIAN_FRONTEND=noninteractive; exec 9>/run/apt.wait; flock 9; ";

/// Get it, with what it needs, from lists that are up to date.
pub fn add(pkg: &str) -> Res<()> { root(&format!("{APT} apt-get install -qq -y -U \"$1\" >/dev/null"), &[pkg], "").map(|_| ()) }
/// Take it away with what only it needed, but not what others need too.
pub fn remove(pkg: &str) -> Res<()> {
    root(&format!("{APT} n=$(apt-get -s remove \"$1\" | sed -n 's/^Remv \\([^ ]*\\).*/\\1/p' | grep -vx \"$1\" | head -3 | paste -sd ' '); [ -z \"$n\" ] || {{ echo \"$n needs it.\" >&2; exit 1; }}; apt-get purge -qq -y --autoremove \"$1\" >/dev/null"), &[pkg], "").map(|_| ())
}
/// Bring everything up to date. How many were not.
pub fn upgrade() -> Res<usize> {
    let o = root(&format!("{APT} apt-get dist-upgrade -y -U 9>&-; r=$?; sync; exit $r"), &[], "")?;
    Ok(o.lines().find_map(|l| l.split_once(" upgraded, ")?.0.trim_start_matches("Summary: ").trim().parse().ok()).or_else(|| Some(o.lines().find_map(|l| l.trim().strip_prefix("Upgrading: ")?.split(',').next()?.trim().parse().ok()).unwrap_or(0))).unwrap_or(0))
}
/// Which package brought each of these files, for those that came in one.
pub fn from(files: &[String]) -> HashMap<String, String> {
    let o = Command::new("dpkg-query").arg("-S").args(files).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    o.lines().filter_map(|l| { let (p, f) = l.rsplit_once(": ")?; Some((f.to_string(), p.split([',', ':']).next()?.to_string())) }).collect()
}
/// The first package this command installs that nobody named.
pub fn unasked<'a>(cmd: &'a str, said: &str) -> Option<&'a str> {
    cmd.split([';', '&', '|', '\n']).filter_map(|c| { let (a, b) = c.split_once("install ")?; a.split_whitespace().any(|w| matches!(w, "apt" | "apt-get" | "snap" | "flatpak")).then_some(b) }).flat_map(|b| b.split_whitespace())
        .find(|p| p.starts_with(|c: char| c.is_ascii_alphanumeric()) && !p.contains(['>', '<']) && !p.to_lowercase().split('-').all(|w| said.contains(w)))
}
#[test]
fn only_what_was_named() {
    assert_eq!(unasked("sudo apt-get install -U -y xcalc 2>&1 | tail -2", "open the calculator"), Some("xcalc"));
    assert_eq!(unasked("sudo apt -y install gnome-calculator", "open the calculator"), Some("gnome-calculator"));
    assert_eq!(unasked("sudo apt-get update && sudo apt-get install -y gnome-calculator && gnome-calculator", "install gnome calculator"), None);
    assert_eq!(unasked("apt search calc; install -m 755 a b; cargo install x", "x"), None);
}
