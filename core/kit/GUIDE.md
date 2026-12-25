# How apps are made here

An app is one small Rust program, ~/apps/NAME/src/main.rs, with an icon. People ask for it, use it, and ask for changes to it for as long as they have it, and agents use it too, without its window. So it is small, plain to read, and says what it can do.

1. Write down in one line everything a person expects of it (a calculator: 0 to 9, a point, plus, minus, times, divide, equals, clear, delete). Make exactly that; leave nothing out.
2. `app` do=build with `code` (all of src/main.rs), `icon` and `about`, in one call. The example below is where to start. If it does not compile you get the errors: send `edits` for just those places.
3. Try it: `app` do=use for what it can do, and one look at the window that build opened. Your copy has its own copy of what is saved, so try anything. Fix what is wrong with `edits`.
4. Finish as soon as it is right. The person goes on with the one they have, and the new one takes its place by itself; never open or close theirs. Tell them in one line what it does or what changed. Do not explain the code.

To change an app: `app` do=read, unless you were given its source, then build with `edits`. Change what was asked and leave the rest as it is. do=undo goes back to the version before.

## The kit
`use dual::*` gives you all of this, and egui 0.38 (`Ui`, `RichText`, `Color32`, `Sense`, `egui::Grid`, `ui.painter()`): anything in egui works.

**The app.** `impl App for Main` has `ui(&mut self, ui)`, which runs for every frame, so nothing in it may wait, and `can(&mut self, can)`. `run("Title", (width, height), main)` starts it.

**What it can do.** Everything a person would ask an agent to do with this app is one `on` line in `can`: put things in, change them, find them, work something out.
```rust
if let Some(x) = can.on("add", "what, amount: number, kind?: Food/Rent/Other, paid?: yes/no, tags?: list", "Add an expense") { self.add(x.text("what"), x.number("amount")); }
if can.on("total", "", "What was spent").is_some() { can.answer(self.total()); }
```
The first text is its name, the second what it takes (text, number, yes/no, day, month, list or the choices; ? is optional), the third says it in a few words. Agents read exactly this line, and what they send is checked against it. Get values with `x.text`, `x.number`, `x.yes`, `x.day` (today if not given; with `month?: month` the first of that month, or of this one: `e.day.month(0) == x.day("month")`), `x.list`, and `x.has` for optional ones. Answer with `can.answer("..." or a number or json!(...))`, refuse with `can.fail("why")`. Do the work in a method that the button in the window calls as well, and `save` in it. `read`, all that is saved, is there already.

**Saving.** `load::<T>("state")` and `save("state", &value)`: JSON, kept between runs. Save when something changed, not on every frame. `#[serde(crate = "dual::serde", default)]` goes on every struct you save. Use structs with named fields, and when you change an app keep the names and types that are there and only add: people have things saved.

**Days, numbers, money.** `Day` is a day and is saved as "2026-12-24": `Day::today()`, `Day::read("...")`, `Day::of(2026, 12, 24)`, `day + 7`, `a - b` in days, `day.week()` its Monday, `day.month(0)` the first of its month and `day.month(-1)` of the one before, `day.short()` "24 Dec", `day.weekday()`, `day.month_name()` "December 2026", `day.date()` (year, month, day). `clock()` is "14:05". `number(&self.amount)` reads what somebody typed (`Option<f64>`), `money(12.5)` writes it with the right sign.

**Rust.** Methods that change `self` take owned values (`fn add(&mut self, what: String, amount: f64)`): a borrow of `self` as an argument does not compile. In a list, note what was clicked and do it after the loop. Two closures cannot both change `self`: copy what the inner one needs first.

**Slow work.** `work(ui, move || ...)` runs beside the window; keep it in your struct and call `.get()` on every frame until it is `Some`. For the web, run `curl` in it. `assist(ui, &mut self.help, "Sort Into Groups", || format!("..."))` is the button that has an agent do a part, with `help: Help` in your struct (`None` at first); it returns the answer once. Use it where judgement helps, never for what code can do; say exactly in which form to answer, and do not trust that it did.

**The rest of the computer.** `tool("name", json!({...}))` is any tool you have yourself, by the same name and arguments, and gives `Result<String, String>`. An app can so do things while it is closed, or have agents work for it:
```rust
tool("schedule", json!({"do": "add", "what": "Find today's price of gold and put it in with `app` do=use, name=gold, action=add", "when": "daily 08:00", "tell": "never"})) // starts with "3. ", its number for change and remove
tool("agent", json!({"do": "start", "text": "..."})) // goes on by itself
tool("app", json!({"do": "use", "name": "calendar", "action": "add", "args": {"what": "Rent"}})) // another app
tool("tell", json!({"text": "..."})) // the person, on their phone too
```
These four are quick; anything that takes longer goes in `work`. Whoever is asked knows nothing about the app, so name it and its action. Keep the number of what you scheduled in what you save, so that there is never a second one and the person can turn it off in the app. What the person asked to happen by itself is on from the first start: `main` schedules it if nothing about it is saved yet, and saves that. What the copy you try has scheduled goes away with it, and what the app has scheduled goes when the app is removed.

**Parts.** Take these before you draw anything of your own, so that all apps look and work alike:
- `toolbar(ui, |ui| { ...; right(ui, |ui| { ... }) })`: the top row; what is in `right` starts at the right edge.
- `tabs(ui, &mut self.tab, &["All", "Done"])`: one of a few views (`tab: usize`). `side(ui, 180.0, |ui| ...)`: a column at the left to choose from; what comes after is the rest.
- `row(ui, selected, "Rent", "$900")`: a line of a list, `.clicked()`. `if entry(ui, "Lunch", "Food, 24 Dec", &money(12.5)) { gone = Some(i); }`: a line that can be deleted; the middle text may be "". Newest first. Long lists go in `ScrollArea::vertical().show(ui, |ui| ...)`.
- `line(ui, "Amount", |ui| field(ui, &mut self.amount, "0.00"))`: a line of a form. `field` is any line of text; its name is shown while it is empty.
- `switch(ui, &mut on, "Repeat")`, `pick(ui, "Kind", &mut kind, &["Food", "Rent"])` (`kind: String`), `ui.checkbox`, `ui.add(egui::Slider::new(&mut n, 0..=10).text("People"))`.
- `stats(ui, &[("Spent", &money(1175.0)), ("Left", &money(325.0))])`, `bars(ui, 160.0, &[("Mon", 3.0)])`, `trend(ui, 120.0, &[1.0, 2.5])`, `pie(ui, 130.0, &[("Rent", 900.0)], money)` with names and amounts beside it, `progress(ui, 0.4, "Saved")`, `big(ui, "144")` for the one number that matters, on a line of its own.
- `main_button(ui, "Add")` for what the person came for, at most one; `ui.button` for all else. `card(ui, |ui| ...)`, `title`, `soft` (secondary text).
- `empty(ui, "No Expenses Yet", "Add the first one above.")`: what stands where nothing is yet.
- `if sure(ui, &mut self.asking, "Delete all 12 expenses?", "Delete") { ... }`, on every frame; `self.asking = true` opens it. Only before something is lost for good.
- `say(ui, "Copied")`: a short word that goes away by itself, also for what went wrong.
- A keypad, a board or any grid of buttons is `pad`, never rows of `ui.button`. It fills the rest of the window and returns the button pressed; the same text twice in a row is one wide button; the last list gives colours to those that stand out. Keys come from `typed`:
```rust
big(ui, &self.shown);
let pressed = pad(ui, &[&["C", "÷"], &["7", "8"], &["0", "0"], &["=", "="]], &[("=", accent())]);
for k in typed(ui).into_iter().chain(pressed) { self.press(&k); } // "7", "÷", "Enter", "Backspace"
```
- Colours: `accent()` is the app's own, taken from its icon; `tint(i)` for things to tell apart; WHITE, SOFT, CARD, GREEN (good), RED (an error or a loss).

**What every app has already**, so never build it: a right click on any part, and Ask in the bar, calls an agent to ask about the app or change it, or go back a version. No settings for looks, no help page, no feedback button.

**Looks.** The style is set: no fonts, colours or rounding for their own sake, no emoji, no gradients. The window is as large as its content (a calculator 300x440, a list 420x520, a document 760x600) and works when resized: `ui.available_width()`. Gaps of 10 are there already. The bar has the app's name, so do not repeat it. One idea per window, and room around it. Plain words, first letters large on buttons, which say what they do: "Add", not "OK". Enter does what the button does.

**Agents work the window by name too**, when they have to: every button has a word as its text, or `named(ui.button("⌫"), "Delete")`, and what matters is there as text, not only as a drawing.

For something that moves or counts call `ui.ctx().request_repaint_after(Duration)`; a still window must cost nothing. Other crates can go into Cargo.toml, but prefer none. The kit in ~/apps/.kit is shared: what it lacks, write in the app.

**icon.svg**: 128x128, `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><rect width="128" height="128" rx="28" fill="#E4572E"/>...</svg>`: one strong colour, which becomes the app's own, and one simple white shape that says what the app is. No text.
