//! Everything the kit has, once. It has to go on compiling: apps people made and shared use all of this.
use dual::*;
#[derive(Default, Serialize, Deserialize)]
#[serde(crate = "dual::serde", default)]
struct State { items: Vec<(String, f64)>, kind: String, on: bool }
struct All { s: State, tab: usize, sel: usize, name: String, amount: String, ask: bool, help: Help, slow: Option<Work<u32>>, shown: String }
impl App for All {
    fn can(&mut self, can: &mut Can) {
        if let Some(x) = can.on("add", "what, amount: number, kind?: Food/Rent, on?: yes/no, day?: day, tags?: list", "Add an expense") {
            let _ = x.day("day");
            if x.has("kind") { self.s.kind = x.text("kind"); }
            self.s.on = x.yes("on");
            self.s.items.push((x.text("what") + &x.list("tags").concat(), x.number("amount"))); save("state", &self.s);
        }
        if can.on("total", "", "What was spent").is_some() { can.answer(self.s.items.iter().map(|i| i.1).sum::<f64>()); }
        if can.on("refuse", "", "Says no").is_some() { can.fail("no"); }
    }
    fn ui(&mut self, ui: &mut Ui) {
        toolbar(ui, |ui| { tabs(ui, &mut self.tab, &["Spending", "Charts", "Form", "Keys", "Empty"]); right(ui, |ui| { if main_button(ui, "New").clicked() { self.tab = 2; } if ui.button("Clear").clicked() { self.ask = true; } }); });
        if sure(ui, &mut self.ask, "Delete all expenses?", "Delete") { self.s.items.clear(); say(ui, "Deleted"); }
        match self.tab {
            0 => {
                stats(ui, &[("Spent", "€ 1,175.30"), ("Left", "€ 324.70"), ("Bills", "4")]);
                for (i, (a, b)) in self.s.items.iter().enumerate() { if row(ui, self.sel == i, a, &format!("€ {b:.2}")).clicked() { self.sel = i; } }
                progress(ui, 0.72, "Spent");
                if entry(ui, "Lunch", &Day::today().short(), &money(12.5)) { say(ui, &clock()); }
                if let Some(t) = assist(ui, &mut self.help, "Find Savings", || "Answer with the word plum only".into()) { say(ui, &t); }
            }
            1 => { soft(ui, "By day"); bars(ui, 150.0, &[("Mon", 12.0), ("Tue", 40.5), ("Wed", 8.0), ("Thu", 63.0), ("Fri", 31.0), ("Sat", 90.0), ("Sun", 22.0)]); pie(ui, 110.0, &[("Rent", 900.0), ("Food", 214.3), ("Fun", 80.0)], money); soft(ui, "Over the year"); trend(ui, 120.0, &[3.0, 5.0, 4.0, 8.0, 7.0, 11.0, 9.5, 14.0]); }
            2 => {
                line(ui, "What", |ui| field(ui, &mut self.name, "Rent"));
                line(ui, "Amount", |ui| field(ui, &mut self.amount, "0.00"));
                line(ui, "Kind", |ui| pick(ui, "Kind", &mut self.s.kind, &["Food", "Rent", "Other"]));
                line(ui, "Every month", |ui| switch(ui, &mut self.s.on, "Repeat"));
                if ui.button("Work").clicked() { self.slow = Some(work(ui, || 42)); }
                if let Some(n) = self.slow.as_mut().and_then(|w| w.get()) { ui.colored_label(GREEN, n.to_string()); }
            }
            3 => { big(ui, &self.shown); let p = pad(ui, &[&["C", "÷"], &["7", "8"], &["0", "0"], &["=", "="]], &[("=", accent())]); for k in typed(ui).into_iter().chain(p) { self.shown = k; } }
            _ => { side(ui, 150.0, |ui| { row(ui, true, "Inbox", "3"); row(ui, false, "Later", ""); }); card(ui, |ui| { title(ui, "A Card"); soft(ui, "with soft text"); let _ = named(ui.button("⌫"), "Delete"); let _ = button_of(ui, "7", 60.0, 40.0, CARD); }); empty(ui, "No Expenses Yet", "Add the first one with New."); }
        }
        let _ = (BACK, CARD, WHITE, SOFT, BLUE, GREEN, RED, AGENT, on(BLUE));
        if false { let _ = (ask(ui, "x"), tool("windows", json!({})), number("1,5"), tint(1), Day::of(2026, 12, 24).month(1).week() + 7 - Day::today(), Day::read("today").map(|d| (d.date(), d.weekday(), d.month_name()))); }
    }
}
fn main() {
    let mut s: State = load("state");
    if s.items.is_empty() { s.items = vec![("Rent".into(), 900.0), ("Groceries".into(), 214.3), ("Train".into(), 49.0)]; }
    run("All", (560, 460), All { s, tab: 0, sel: 1, name: String::new(), amount: String::new(), ask: false, help: None, slow: None, shown: "144".into() })
}
