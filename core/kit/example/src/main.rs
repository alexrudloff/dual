use dual::*;

/// Everything the app remembers. It is saved as it is.
#[derive(Default, Serialize, Deserialize)]
#[serde(crate = "dual::serde", default)]
struct State { items: Vec<Item> }
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(crate = "dual::serde", default)]
struct Item { text: String, done: bool }

struct Main { state: State, new: String, help: Help }

/// What can be done, once: the window and agents both come here.
impl Main {
    fn add(&mut self, text: &str) { if !text.trim().is_empty() { self.state.items.push(Item { text: text.trim().into(), done: false }); save("state", &self.state); } }
}

impl App for Main {
    fn can(&mut self, can: &mut Can) {
        if let Some(x) = can.on("add", "text", "Add a line") { self.add(&x.text("text")); }
        if let Some(x) = can.on("done", "text, done?: yes/no", "Tick a line off, or not") {
            match self.state.items.iter_mut().find(|i| i.text.eq_ignore_ascii_case(&x.text("text"))) {
                Some(i) => { i.done = !x.has("done") || x.yes("done"); save("state", &self.state); }
                None => can.fail("there is no such line"),
            }
        }
        if can.on("list", "", "All lines").is_some() { can.answer(json!(self.state.items)); }
    }

    fn ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let e = field(ui, &mut self.new, "Add something");
            let enter = e.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if main_button(ui, "Add").clicked() || enter { let t = std::mem::take(&mut self.new); self.add(&t); e.request_focus(); }
        });
        if self.state.items.is_empty() { return empty(ui, "Nothing Here Yet", "Type something above and press Enter.") }
        ScrollArea::vertical().show(ui, |ui| {
            let mut changed = false;
            for i in &mut self.state.items { changed |= ui.checkbox(&mut i.done, i.text.as_str()).changed(); }
            if changed { save("state", &self.state); }
        });
        // An agent can do part of the work, with the whole computer at hand.
        let text = || format!("Suggest one more line for this list, and answer with that line only: {}", json!(self.state.items));
        if let Some(t) = assist(ui, &mut self.help, "Suggest One More", text) { self.add(&t); }
    }
}

fn main() { run("TITLE", (420, 520), Main { state: load("state"), new: String::new(), help: None }) }
