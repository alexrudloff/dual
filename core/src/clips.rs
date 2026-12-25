//! Copy and paste: everyone has a clipboard of their own, also in the same app.
use super::*;

impl State {
    /// Apps say what was copied, and fetch what they paste, a little after the key press. Only then does the next action make sense.
    pub fn pasted(&mut self) {
        let n = self.serial();
        for a in self.apps.values_mut() {
            let Some(t) = a.paste else { continue };
            let quiet = a.flying.load(Ordering::Relaxed) == 0 && a.asked.filter(|q| *q >= t).map_or(t.elapsed() > Duration::from_millis(150), |q| q.elapsed() > Duration::from_millis(25));
            if !quiet && t.elapsed() < Duration::from_secs(3) { continue }
            a.paste = None;
            if let Some(b) = &a.base { b.ping(n); a.waiting = Some((n, Instant::now())); }
        }
    }
    /// The app asks for what it pastes.
    pub fn fetch(&mut self, c: &ClientId, to: OwnedFd, b: Arc<OnceLock<Vec<u8>>>) {
        let Some(a) = self.apps.get_mut(c) else { return };
        a.asked = Some(Instant::now());
        a.flying.fetch_add(1, Ordering::Relaxed);
        let n = a.flying.clone();
        std::thread::spawn(move || { let _ = std::fs::File::from(to).write_all(b.wait()); n.fetch_sub(1, Ordering::Relaxed); });
    }
    /// An app says that something was copied in it. It is fetched at once, so that it outlives the app.
    pub fn copied(&mut self, c: &ClientId, s: WlDataSource) {
        let v = self.serial();
        let Some(a) = self.apps.get_mut(c) else { return };
        let mut mimes = s.data::<Mutex<Vec<String>>>().map_or(vec![], |m| m.lock().unwrap().clone());
        let mut seen = HashSet::new();
        // GTK_… and SAVE_TARGETS mean something only inside the app itself.
        mimes.retain(|m| (!m.starts_with("image/") || m == "image/png") && !m.starts_with("GTK_") && m != "SAVE_TARGETS" && seen.insert(m.clone()));
        let clip: Clip = mimes.into_iter().filter_map(|m| {
            let (r, w) = std::io::pipe().ok()?;
            s.send(m.clone(), w.as_fd());
            let b = Arc::new(OnceLock::new());
            let to = b.clone();
            std::thread::spawn(move || { let mut v = vec![]; let _ = r.take(1 << 28).read_to_end(&mut v); let _ = to.set(v); });
            Some((m, b))
        }).collect();
        // Apps may name the same one again with more forms.
        if let Some(o) = a.src.replace(s.clone()).filter(|o| o.is_alive() && *o != s) { o.cancelled(); }
        a.given = Some((a.by.clone(), v));
        a.asked = Some(Instant::now());
        self.clips.insert(a.by.clone(), (v, clip));
    }
    /// Before someone acts in an app, the app gets what they copied last: everyone has their own.
    pub fn hand(&mut self, c: &ClientId) {
        let Some(a) = self.apps.get_mut(c) else { return };
        let (v, clip) = self.clips.get(&a.by).cloned().unwrap_or_default();
        let now = Some((a.by.clone(), v));
        if a.given == now { return }
        a.given = now;
        if let Some(o) = a.src.take().filter(|o| o.is_alive()) { o.cancelled(); }
        for d in a.devices.iter().filter(|d| d.is_alive()) {
            if clip.is_empty() { d.selection(None); continue }
            let Some(dh) = d.handle().upgrade().map(DisplayHandle::from) else { continue };
            let Ok(o) = a.client.create_resource::<WlDataOffer, _, State>(&dh, d.version(), clip.clone()) else { continue };
            d.data_offer(&o);
            for (m, _) in &clip { o.offer(m.clone()); }
            d.selection(Some(&o));
        }
    }
}
