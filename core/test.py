#!/usr/bin/env python3
"""Check a running core: agents flood shared windows and apps while a person works on their own desktop.
Needs only the command port (DUAL_PORT, default 7779). The person's mouse and keyboard are played through the real devices."""
import json, os, random, socket, threading, time

PORT = int(os.environ.get("DUAL_PORT", 7779))


class Core:
    def __init__(self):
        self.s = socket.create_connection(("127.0.0.1", PORT), 120); self.s.setsockopt(6, 1, 1); self.f = self.s.makefile("rw")

    again = __init__

    def __call__(self, cmd, **a):
        self.f.write(json.dumps(dict(cmd=cmd, **a)) + "\n"); self.f.flush()
        r = json.loads(self.f.readline())
        if isinstance(r, dict) and "error" in r: raise RuntimeError(r["error"])
        return r

    def sh(self, c): return self("run", command=c)["out"]


c = Core()
AGENTS = ["alice", "bob", "carol", "dave"]


def together(f):
    bad = []
    def go(i):
        try: f(Core(), i)
        except Exception as e: bad.append(e)
    ts = [threading.Thread(target=go, args=(i,)) for i in range(4)]
    t = time.time(); [x.start() for x in ts]; [x.join() for x in ts]
    if bad: raise bad[0]
    return time.time() - t


# The other kind of processor is only imitated: more patience.
SLOW = 1 if c.sh("uname -m")[0] == os.uname().machine[0] else 6  # aarch64 and arm64 are one, x86_64 is another


def until(f, what, t=8):
    t *= SLOW
    end = time.time() + t
    while time.time() < end:
        if f(): return
        time.sleep(.03)
    raise AssertionError(f"timed out: {what}")


# Plays the person: "m X Y", "d", "u", "r", "k CODE [MODCODE]", "s SECONDS", one per line.
HAND = r"""
import struct,sys,time
W,H=SIZE
P,K=open('/dev/input/human-pointer','wb',0),open('/dev/input/human-keyboard','wb',0)
def e(f,*l):
    f.write(b''.join(struct.pack('qqHHi',0,0,*x) for x in l)+struct.pack('qqHHi',0,0,0,0,0)); time.sleep(.004)
for l in sys.stdin:
    k,*a=l.split()
    if k=='m': e(P,(3,0,(int(a[0])*32767+W-2)//(W-1)),(3,1,(int(a[1])*32767+H-2)//(H-1)))
    if k in 'du': e(P,(1,0x110,k=='d'))
    if k=='r': e(P,(1,0x111,1)); e(P,(1,0x111,0))
    if k=='s': time.sleep(float(a[0])*SLOW)
    if k=='k':
        for m in a[1:]: e(K,(1,int(m),1))
        e(K,(1,int(a[0]),1)); e(K,(1,int(a[0]),0))
        for m in a[1:]: e(K,(1,int(m),0))
if SLOW>1: time.sleep(.5)
"""
LETTERS = {" ": "57", "\n": "28"}
for k, a, b in ((2, "1234567890-=", "!@#$%^&*()_+"), (16, "qwertyuiop[]", "QWERTYUIOP{}"), (30, "asdfghjkl;'`", 'ASDFGHJKL:"~'), (43, "\\zxcvbnm,./", "|ZXCVBNM<>?")):
    for i, (x, y) in enumerate(zip(a, b)): LETTERS[x], LETTERS[y] = f"{k + i}", f"{k + i} 42"
def write(text): return [f"k {LETTERS[x]}" for x in text]


def person(who, *steps):
    who.sh("cat > /tmp/hand.py <<'X'" + HAND.replace("SIZE", str(tuple(who("stats")["size"]))).replace("SLOW", str(SLOW)) + "X\npython3 /tmp/hand.py <<'X'\n" + "\n".join(steps) + "\nX")


PAGE = """import http.server, json
SAID = {}
PAGE = b'''<title>form</title><body style="margin:0"><script>
for(let i=0;i<20;i++)document.write(`<input style="position:absolute;left:${20+(i%4)*240}px;top:${20+(i>>2)*60}px;width:200px;height:30px">`);
setInterval(()=>fetch('/say'+location.pathname,{method:'POST',body:JSON.stringify([innerHeight,[...document.querySelectorAll('input')].map(e=>e.value)])}),60)</script>'''
class H(http.server.BaseHTTPRequestHandler):
    def out(s, b): s.send_response(200); s.send_header('content-length', str(len(b))); s.send_header('content-type', 'text/html'); s.end_headers(); s.wfile.write(b)
    def do_GET(s):
        if s.path != '/said': SAID.pop(s.path[-1], 0)
        s.out(json.dumps(dict(SAID)).encode() if s.path == '/said' else PAGE)
    def do_POST(s): SAID[s.path[-1]] = json.loads(s.rfile.read(int(s.headers['content-length']))); s.out(b'ok')
    def log_message(*a): pass
http.server.ThreadingHTTPServer(('127.0.0.1', 9098), H).serve_forever()
"""


def forms():
    """Four agents fill in one page of one window, then four windows of the same browser, all at once."""
    c.sh("cat > /tmp/forms.py <<'X'\n" + PAGE + "X\nsetsid python3 /tmp/forms.py >/dev/null 2>&1 &")
    time.sleep(.6)
    said = lambda: json.loads(c.sh("curl -s http://127.0.0.1:9098/said"))
    wins = [c("launch", command=f"chromium --app=http://127.0.0.1:9098/{i}", actor=AGENTS[i])["window"] for i in range(4)]
    until(lambda: len(said()) == 4 and all(len(v[1]) == 20 for v in said().values()), "four pages", 15); time.sleep(.5)
    h = {k: v[0] for k, v in said().items()}
    for shared in (True, False):
        want, took = {}, 0
        for r in range(4):
            def work(q, a):
                for f in range(20):
                    if shared and f % 4 != a: continue
                    k = 0 if shared else a
                    want[str(k), f] = v = f"{AGENTS[a]} {r} é{random.randrange(10**6)}"
                    q("do", actor=AGENTS[a], window=wins[k], ops=[{"put": [100 + f % 4 * 240, 800 - h[str(k)] + 35 + f // 4 * 60, v]}])
            took += together(work)
            right = lambda s: sum(s[k][1][f] == v for (k, f), v in want.items())
            try: until(lambda: right(said()) == len(want), "fields", 4)
            except AssertionError: raise AssertionError(f"{right(said())} of {len(want)} fields right")
        print(f"ok forms: 4 agents, {'one window' if shared else 'a window each in one browser'}: {len(want)} of {len(want)} fields right, 4 rounds in {took:.2f}s")
    return wins


def flood():
    """Four agents pour text into four windows of one editor, in tiny pieces, while a person types and drags on their own desktop."""
    c.sh("rm -f /tmp/f? /tmp/mine; touch /tmp/f0 /tmp/f1 /tmp/f2 /tmp/f3")
    wins = [c("launch", command=f"mousepad --opening-mode=window /tmp/f{i}", actor=AGENTS[i])["window"] for i in range(4)]
    c("view", desk="me")
    pad = c("launch", command="mousepad", desk="me")["window"]
    term = c("launch", command="xfce4-terminal --disable-server -x sh -c 'cat > /tmp/mine'", desk="me")["window"]
    time.sleep(.6)
    r = {w["window"]: w["rect"] for w in c("windows") if w["desk"] == "me"}
    mine = "the person types calmly while everyone else goes wild\n" * 3
    me = Core()
    t = threading.Thread(target=person, args=(me, f"m {r[term][0] + 5} {r[term][1] + 300}", "d", "u", *write(mine),
        f"m {r[term][0] + 300} {r[term][1] - 17}", "d", *[f"m {r[term][0] + 300 + i * 30} {r[term][1] - 17 + i * 20}" for i in range(1, 11)], "u"))
    t.start()
    want = ["".join(f"{AGENTS[a]} {n} wrote this ✓\n" for n in range(150)) for a in range(4)]
    def work(q, a):
        for n in range(150): q("do", actor=AGENTS[a], window=wins[a], ops=[{"type": f"{AGENTS[a]} {n} "}, {"type": "wrote this ✓\n"}])
        q("do", actor=AGENTS[a], window=wins[a], ops=[{"key": "ctrl+s"}])
    took = together(work); t.join()
    got = lambda: [c.sh(f"cat /tmp/f{a}") for a in range(4)]
    try: until(lambda: got() == want, "files")
    except AssertionError: raise AssertionError(f"files {[g == w for g, w in zip(got(), want)]}, windows {len(c('windows'))}")
    until(lambda: c.sh("cat /tmp/mine") == mine, f"what the person typed, got {c.sh('cat /tmp/mine')!r}")
    now = next(w["rect"] for w in c("windows") if w["window"] == term)
    assert (now[0] - r[term][0], now[1] - r[term][1]) == (300, 200), (r[term], now)
    print(f"ok flood: {sum(map(len, want))} letters into 4 windows of one editor in {took:.2f}s; the person's typing and dragging came through whole")
    return wins, term, pad


def views(wins):
    """The hotkey, the wall, stepping into an agent's window and typing there while its agent carries on."""
    view = lambda: (lambda s: (s["desk"], s["zoom"]))(c("stats"))
    c("set", act="pane\t1"); c("view", desk="me"); person(c, "k 41 29"); until(lambda: view() == ("agents", None), "the agents desktop")
    spot = next(p for p in c("stats")["spots"] if p[0] == wins[0])
    person(c, f"m {spot[1] + 200} {spot[2] + 200}", "d", "u"); until(lambda: view() == ("agents", wins[0]), "stepped into the window")
    c("do", actor="alice", window=wins[0], ops=[{"key": "ctrl+a"}, {"key": "delete"}])
    t = threading.Thread(target=lambda: person(Core(), *write("person\n" * 10))); t.start()
    for _ in range(60): c("do", actor="alice", window=wins[0], ops=[{"type": "alice"}, {"type": " here\n"}]); time.sleep(.01)
    t.join(); c("do", actor="alice", window=wins[0], ops=[{"key": "ctrl+s"}])
    # Letters of the person may fall between two actions, never inside one.
    s = lambda: c.sh("cat /tmp/f0")
    until(lambda: s().count("alice here\n") == 60 and s().replace("alice here\n", "") == "person\n" * 10, "both whole")
    person(c, "k 41 29"); until(lambda: view()[0] == "me", "back on my desktop")
    print("ok views: wall, zoom and hotkey; a person and an agent typed in the same file without breaking each other's words")


def desktop():
    """Type a name and press Enter to start an app; then minimize, bring back from the dock, maximize, restore, resize and close it."""
    for w in c("windows"):
        if w["desk"] == "me": c("close", window=w["window"])
    until(lambda: not [w for w in c("windows") if w["desk"] == "me"], "an empty desktop")
    person(c, *write("mousepad"), "s .1", "k 28")
    until(lambda: [w for w in c("windows") if w["desk"] == "me"], "the app started from the menu"); time.sleep(.4)
    win = lambda: next(w for w in c("windows") if w["desk"] == "me")
    button = lambda i: (lambda r: f"m {r[0] + r[2] - 27 - 34 * i} {r[1] - 17}")(win()["rect"])
    seen = lambda: [p[0] for p in c("stats")["spots"]]
    r = win()["rect"]
    person(c, button(2), "d", "u"); assert seen() == [], "minimized"
    x, y, w, h, _ = next(u for u in c("stats")["ui"] if "mousepad" in u[4])
    person(c, f"m {x + w // 2} {y + h // 2}", "d", "u"); assert seen() == [win()["window"]], "back from the dock"
    person(c, button(1), "d", "u"); until(lambda: win()["size"][0] == c("stats")["size"][0] - 20, "maximized")
    person(c, button(1), "d", "u"); until(lambda: win()["size"] == r[2:], "restored")
    x, y = r[0] + r[2] + 4, r[1] + r[3] + 4
    person(c, f"m {x} {y}", "d", f"m {x - 60} {y - 50}", f"m {x - 120} {y - 100}", "u"); until(lambda: win()["size"] == [r[2] - 120, r[3] - 100], f"resized, {win()}")
    person(c, button(0), "d", "u"); until(lambda: not [w for w in c("windows") if w["desk"] == "me"], "closed")
    print("ok desktop: started by typing its name, minimized, docked, maximized, resized, closed")


def dock():
    """Right-click an app in the dock to remove it, right-click it in the app menu to keep it, drag it off, and drag it back in."""
    ui = lambda what: next((u for u in c("stats")["ui"] if what in u[4]), None)
    order = lambda: [u[4] for u in sorted(c("stats")["ui"]) if u[4].startswith("App(")]
    at = lambda u: f"m {u[0] + u[2] // 2} {u[1] + u[3] // 2}"
    pick = lambda i: person(c, "s .1", at(ui(f"Item({i})")), "d", "u", "s .1")
    pad, before = "org.xfce.mousepad", order()
    was = ui(pad)
    person(c, at(was), "r"); pick(1); assert not ui(pad), "removed by right click"
    person(c, "k 57 29", *write("mousepad"), "s .1", at(ui("Row(0)") or [960, 330, 0, 0]), "s .1"); person(c, at(ui("Row(0)")), "r"); pick(1); person(c, "k 1", "s .1")
    assert order()[-1] == f'App("{pad}")', "kept by right click in the menu"
    x, y = at(ui(pad)).split()[1:]
    person(c, f"m {x} {y}", "d", f"m {x} {int(y) - 60}", "s .05", f"m {x} {int(y) - 300}", "s .05", "u", "s .1"); assert not ui(pad), "dragged off"
    person(c, "k 57 29", *write("mousepad"), "s .2"); person(c, at(ui("Row(0)")), "d", f"m 960 {was[1] - 200}", "s .05", at(was), "s .1", "u", "k 1", "s .1")
    assert order() == before, ("dragged back to its place", before, order())
    print("ok dock: removed and kept by right click, dragged off and back into place")


class Mcp:
    """An agent from outside: MCP over the same port."""
    def __init__(self, name):
        self.s = socket.create_connection(("127.0.0.1", PORT), 60); self.f = self.s.makefile("rw"); self.n = 0
        self.ask("initialize", protocolVersion="2025-06-18", clientInfo={"name": name})

    def ask(self, method, **p):
        self.n += 1; self.f.write(json.dumps({"jsonrpc": "2.0", "id": self.n, "method": method, "params": p}) + "\n"); self.f.flush()
        return json.loads(self.f.readline())["result"]

    def __call__(self, tool, **a):
        r = self.ask("tools/call", name=tool, arguments=a); t = r["content"][0]["text"]
        if r["isError"]: raise RuntimeError(t)
        return t


FORM = """<title>order</title><script>const q=new URLSearchParams(location.search)</script><h1 id=h></h1><script>h.textContent='Order '+q.get('n')</script>
<label>Name <input id=n></label><label><input type=checkbox id=g> Gift</label><label>Size <select id=s><option>Small<option>Large</select></label>
<label>Notes <textarea id=t></textarea></label><button onclick="o.textContent=['Thanks',n.value,g.checked,s.value,t.value.length].join('|')">Send</button><p id=o></p>"""


def tools():
    """Four outside agents over MCP work four windows of one browser that all have the same title, by the names of things; one writes and saves in an editor through its menus."""
    c.sh(f"cat > /tmp/order.html <<'X'\n{FORM}\nX\nrm -f /tmp/letter.txt; touch /tmp/letter.txt")
    outs, wins = [None] * 4, [None] * 4
    def order(_, i):
        m = Mcp(AGENTS[i]); r = m("launch", command=f"chromium --app='file:///tmp/order.html?n={i}'"); wins[i] = w = int(r.split()[1])
        assert f"Order {i}" in m("look", window=w), (i, m("look", window=w))
        outs[i] = m("act", window=w, steps=[{"set": {"Name": f"{AGENTS[i]} é", "Gift": True, "Size": "Large", "Notes": "one\ntwo"}}, {"press": "Send"}, {"wait": "Thanks"}])
    took = together(order)
    for i in range(4): assert f"Thanks|{AGENTS[i]} é|true|Large|7" in outs[i], (i, outs[i])
    m = Mcp("erin"); r = m("launch", command="mousepad /tmp/letter.txt"); w = int(r.split()[1])
    m("act", window=w, steps=[{"type": "Dear all,"}, {"press": "File"}, {"press": "Save"}])
    until(lambda: c.sh("cat /tmp/letter.txt") == "Dear all,", f"saved through the menu, {c.sh('cat /tmp/letter.txt')!r}")
    try: m("act", window=w, steps=[{"press": "Nonsense"}]); raise AssertionError("pressed what is not there")
    except RuntimeError as e: assert "nothing called" in str(e)
    c.sh("""printf '<title>keys</title><p id=o>none</p>' > /tmp/keys.html; for i in 1 2 3 4 5 6 7 8 9; do printf '<button onclick="o.textContent+=this.textContent">%s</button>' $i; done >> /tmp/keys.html""")
    k = int(m("launch", command="chromium --app=file:///tmp/keys.html").split()[1])
    r = m("act", window=k, steps=[{"press": x} for x in "7189"] + [{"wait": "none7189"}]); assert "none7189" in r, r
    for x in [*wins, w, k]: m("close", window=x)
    print(f"ok tools: 4 MCP agents filled 4 same-titled forms by name in {took:.1f}s; menus work; a missing button is an error")


MODEL = """import http.server, json, time
class H(http.server.BaseHTTPRequestHandler):
    def log_message(s, *a): pass
    def out(s, v): b = json.dumps(v).encode(); s.send_response(200); s.send_header("content-length", str(len(b))); s.end_headers(); s.wfile.write(b)
    def do_GET(s): s.out({"data": [{"id": "small"}, {"id": "large"}]})
    def do_POST(s):
        q = json.loads(s.rfile.read(int(s.headers["content-length"]))); said = [m for m in q["messages"] if m["role"] == "tool"]; ask = [m for m in q["messages"] if m["role"] == "user"][-1]["content"]
        if "slow" in ask: time.sleep(20)
        tool = lambda n, a: {"content": "", "tool_calls": [{"id": "1", "type": "function", "function": {"name": n, "arguments": json.dumps(a)}}]}
        if "lead" in ask and not said: m = tool("team", {"tasks": ["Answer with the word ok. Use no tools.", "Answer with the word yes. Use no tools."]})
        elif "hire" in ask and not said: m = tool("agent", {"do": "keep", "name": "Hand", "text": "helps"}) if "agent" in [t["function"]["name"] for t in q["tools"]] else {"content": "cannot"}
        elif not said: m = tool("shell", {"command": "echo $((6*7))"})
        else: m = {"content": f"{q['model']} {s.headers['authorization']} got {said[-1]['content'].strip()}"}
        s.out({"choices": [{"message": m}]})
http.server.ThreadingHTTPServer(("127.0.0.1", 9191), H).serve_forever()
"""


def manage():
    """A program outside runs the computer's agents: adds a model server, starts, follows and stops agents and teams."""
    c.sh(f"cat > /tmp/model.py <<'X'\n{MODEL}\nX\n(setsid python3 /tmp/model.py >/dev/null 2>&1 & echo $! >/tmp/model.pid); sleep .5")
    m = Mcp("boss"); url = "http://127.0.0.1:9191"; was = next((x["url"] for x in json.loads(m("agents"))["models"] if x["first"] and url not in x["url"]), None)
    try:
        assert "using small" in m("model", do="add", server=url, value="k3y")
        m("model", do="use", server=url, value="large"); m("model", do="first", server=url)
        r = m("agent", do="start", text="count", wait=True); assert "large Bearer k3y got 42" in r, r
        name = r.split()[0]; assert "echo $((6*7))" in m("agents", name=name)
        m("agent", do="tell", name=name, text="again"); assert "got 42" in m("agent", do="wait", name=name)
        r = m("agent", do="start", text="lead", wait=True); assert r.count("Done") >= 2, r
        m("agent", do="start", text="hire", wait=True); assert next(a for a in json.loads(m("agents"))["agents"] if a["name"] == "Hand")["kept"], "agents make agents"; m("agent", do="dismiss", name="hand")
        name = m("agent", do="start", text="slow").split()[0]; m("agent", do="stop", name=name); t = time.time()
        assert "Stopped" in m("agent", do="wait", name=name) and time.time() - t < 2, "stops at once"
        m("model", do="off", server=url)
        try: m("agent", do="start", text="x", model=url); raise AssertionError("used a model that is off")
        except RuntimeError as e: assert "turned off" in str(e)
    finally:
        m("model", do="remove", server=url); c.sh("kill $(cat /tmp/model.pid)")
        if was: m("model", do="first", server=was)
    assert url not in m("agents")
    print("ok manage: models and agents run over MCP")


def away():
    """An agent that stays, its schedules, and the phone: a pretend model, Telegram and ntfy. Nothing here reaches anybody."""
    import http.server
    asked, sent, texts, new = [], [], [], threading.Condition()
    class Pretend(http.server.BaseHTTPRequestHandler):
        def log_message(self, *a): pass
        def do_GET(self): self.out({"data": [{"id": "pretend"}]})
        def out(self, v): b = json.dumps(v).encode(); self.send_response(200); self.send_header("content-length", str(len(b))); self.end_headers(); self.wfile.write(b)
        def do_POST(self):
            b = self.rfile.read(int(self.headers.get("content-length") or 0)); what = self.path.split("/")[-1]
            if what == "topic": sent.append(b.decode()); return self.out({})
            q = json.loads(b)
            if what == "completions":
                u = q["messages"][-1]["content"]; asked.append((q["messages"][0]["content"], u))
                if "zebra" in u: return self.out({"choices": [{"message": {"content": "", "tool_calls": [{"id": "1", "type": "function", "function": {"name": "tell", "arguments": "{\"text\": \"by hand\"}"}}]}}], "usage": {}})
                return self.out({"choices": [{"message": {"content": "Nothing." if "quiet" in u else "Rain, 4 degrees"}}], "usage": {}})
            if what == "sendMessage": sent.append((q["chat_id"], q["text"]))
            if what == "getUpdates":
                with new:
                    new.wait_for(lambda: len(texts) > q["offset"], 2); return self.out({"ok": True, "result": [{"update_id": i, "message": {"chat": {"id": t[0]}, "text": t[1]}} for i, t in enumerate(texts) if i >= q["offset"]]})
            self.out({"ok": True, "result": {"username": "pretend_bot"}})
    def text(chat, t):
        with new: texts.append((chat, t)); new.notify_all()
    h = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Pretend); threading.Thread(target=h.serve_forever, daemon=True).start()
    m = Mcp("boss"); u = f"http://10.0.2.2:{h.server_port}"; mine = json.loads(c.sh("cat ~/.config/dual/agents.json 2>/dev/null || echo '{}'")).get("phone", {}); plan = lambda **a: int(m("schedule", **a).split(".")[0])
    if any(mine.get(k) for k in ("telegram", "ntfy")): return print("ok away: left out, a real phone is connected")
    try:
        m("model", do="add", server=u + "/v1"); m("phone", do="ntfy", value=u + "/topic")
        # Made by hand, on the screen.
        c("set", act="f-new\tagent"); person(c, *write("zed"), "k 15", *write("rain")); c("set", act=f"f-pick\tmodel\t{u}/v1"); person(c, "k 28"); until(lambda: any(a["name"] == "zed" and a["kept"] for a in json.loads(m("agents"))["agents"]), "made")
        # By itself, and it knows what it said last.
        a = plan(do="add", what="weather", when="every 3s", who="zed"); until(lambda: len(sent) > 1, "two answers on the phone", 12); m("schedule", do="off", id=a)
        assert set(sent) == {"Rain, 4 degrees"}, sent
        assert "What you are for: rain" in asked[0][0] and "first time" in asked[0][1] and 'answered: "Rain, 4 degrees"' in asked[1][1], asked[:2]
        # Nothing new is not told.
        time.sleep(.5); n, k = len(sent), len(asked); b = plan(do="add", what="quiet", when="daily 08:00", who="zed", tell="news"); m("schedule", do="run", id=b); until(lambda: len(asked) > k, "looked"); m("agent", do="wait", name="zed"); time.sleep(.5); assert len(sent) == n, sent
        b = plan(do="add", what="zebra", when="daily 08:00", who="zed"); m("schedule", do="run", id=b); m("agent", do="wait", name="zed"); time.sleep(.5); assert sent[n:] == ["by hand"], f"told once: {sent[n:]}"
        # Texting back: only for whoever had the code.
        code = m("phone", do="telegram", value=u + "/bot1").split()[1]; text(6, "hello"); text(7, "/start " + code); until(lambda: any(x[0] == 7 for x in sent), "connected")
        text(6, "zed secrets"); text(7, "zed how is it"); until(lambda: (7, "zed: Rain, 4 degrees") in sent, "an answer"); assert not any(x[0] == 6 for x in sent) and not any("secrets" in q[1] for q in asked)
        for bad in ("someday", "daily 25:00", "once 2020-01-01 08:00"):
            try: m("schedule", do="add", what="x", when=bad); raise AssertionError(bad)
            except RuntimeError: pass
    finally:
        for f in (dict(tool="phone", do="telegram", value=""), dict(tool="phone", do="ntfy", value=""), dict(tool="agent", do="dismiss", name="zed"), dict(tool="model", do="remove", server=u + "/v1")):
            try: m(**f)
            except RuntimeError as e: print("cleaning up:", e)
        c.sh("rm -rf ~/agents/zed; rmdir ~/agents 2>/dev/null; true"); c("set", act="f-shut"); h.shutdown()
    print("ok away: an agent made by hand, on schedule, remembers, quiet without news, texts both ways with one person only")


def making():
    """The first start, and an app from source to window: errors come back, fast clicks all count, going back works."""
    was = json.loads(c.sh("cat ~/.config/dual/agents.json")); m = Mcp("boss")
    if not was["agents"]:
        c("set", act="f-hello"); until(lambda: c("stats")["form"]["kind"] == "hello", "hello"); person(c, "k 14", "k 14", "k 14", "k 28"); time.sleep(.3); assert c("stats")["form"]["why"], "a name is needed"
        c("set", act="f-shut"); assert c("stats")["form"] is None
    code = 'use dual::*;\nstruct A(u32, String);\nimpl App for A { fn can(&mut self, can: &mut Can) { if let Some(x) = can.on("more", "by: number, why?: Fun/Work", "Count up") { self.0 += x.number("by") as u32; save("n", &self.0); can.answer(self.0); } } fn ui(&mut self, ui: &mut Ui) { if ui.button("More").clicked() { self.0 += 1; } field(ui, &mut self.1, "Note"); soft(ui, &format!("n%d={} {}", self.0, self.1)); } }\nfn main() { run("Try It", (300, 200), A(0, String::new())) }\n'
    put = lambda s: c.sh(f"cat > ~/apps/try-it/src/main.rs <<'X'\n{s}\nX")
    try: m("app", do="new", name="Bad Name!"); raise AssertionError("took a bad name")
    except RuntimeError: pass
    try:
        assert "pub trait App" not in m("app", do="new", name="try-it", title="Try It")
        put(code.replace("ui.button", "ui.nothing"))
        try: m("app", do="build", name="try-it"); raise AssertionError("built nonsense")
        except RuntimeError as e: assert "nothing" in str(e), e
        put(code % 1); r = m("app", do="build", name="try-it", desk="agents"); w = int(r.split("window ")[1].split()[0]); more = next(l for l in r.splitlines() if '"More"' in l); x, y = map(int, more.split("@")[1].split(","))
        r = m("act", window=w, steps=[{"click": [x, y]}] * 7 + [{"set": {"Note": "hey"}}, {"wait": "n1=7 hey"}]); m("close", window=w)
        # What it can do is done in its open window or without one, and what does not fit is refused, saying why.
        use = lambda a="more", **k: m("app", do="use", name="try-it", action=a, args=k); assert use(by=2) == "2", "without a window"
        r = m("app", do="build", name="try-it", desk="agents"); assert "more(by: number" in r, r; w = int(r.split("window ")[1].split()[0])
        assert use(by="3") == "3" and "n1=3" in m("look", window=w) and m("app_try-it", action="more", args={"by": 1}) == "4" and c.sh("app try-it more by=1").strip() == "5"
        for bad in dict(by="x"), dict(), dict(by=1, why="Rage"), dict(by=1, colour=2):
            try: use(**bad); raise AssertionError(f"took {bad}")
            except RuntimeError as e: assert "more(by: number" in str(e), e
        assert "app_try-it" in [t["name"] for t in m.ask("tools/list")["tools"]]; m("close", window=w)
        edit = lambda a, b: m("app", do="build", name="try-it", desk="agents", edits=[{"old": a, "new": b}])
        try: edit("no such text", ""); raise AssertionError("edited nothing")
        except RuntimeError as e: assert "0 times" in str(e), e
        assert "n2=0" in edit("n1=", "n2="); assert "n1=0" in m("app", do="undo", name="try-it", desk="agents")
        # The person's: a new build takes the place of the one they have open, where they put it.
        m("app", do="build", name="try-it"); mine = lambda: [w for w in c("windows") if w["title"] == "Try It" and w["desk"] == "me"]
        old = mine()[0]; r = old["rect"]; person(c, f"m {r[0] + 60} {r[1] - 16}", "d", f"m {r[0] - 140} {r[1] - 96}", "u", "s .2"); r = mine()[0]["rect"]; assert r != old["rect"]
        m("app", do="build", name="try-it"); until(lambda: len(mine()) == 1, "one of them"); new = mine()[0]; assert new["window"] != old["window"] and new["rect"] == r and new["front"], (new, r)
        # A right click calls an agent to that part, and goes back a version and forth again.
        items = lambda: [u for u in c("stats")["ui"] if "Item(" in u[4]]; at = lambda u: f"m {u[0] + 30} {u[1] + u[3] // 2}"
        r = new["rect"]; spot = f"m {r[0] + 45} {r[1] + 35}"; person(c, spot, "r", "s .4"); assert len(items()) == 3, items()
        person(c, at(items()[0]), "d", "u", "s .3"); assert c("stats")["menu"], "asks what"; person(c, "k 1", "s .2")
        for n in "n2=0", "n1=0":
            person(c, spot, "r", "s .4"); w = mine()[0]["window"]; person(c, at(items()[2]), "d", "u"); until(lambda: len(mine()) == 1 and mine()[0]["window"] != w, "the other version", 30); until(lambda: n in m("look", window=mine()[0]["window"]), n)
        # What an app schedules is its own: it goes with the app.
        jobs = lambda: [j for j in json.loads(c.sh("cat ~/.config/dual/agents.json"))["jobs"] if j["by"].startswith("try-it")]
        i = m("schedule", do="add", what="x", when="daily 08:00", **{"as": "try-it"}).split(".")[0]; m("schedule", do="remove", id=int(i), **{"as": "try-it.try"}); m("schedule", do="add", what="y", when="daily 08:00", **{"as": "try-it.try"}); assert [j["by"] for j in jobs()] == ["try-it", "try-it.try"]
        m("app", do="build", name="try-it", desk="agents"); assert [j["by"] for j in jobs()] == ["try-it"], "what was only tried is gone"
        # What apps are built with keeps working for those that are there.
        m("app", do="new", name="try-all", title="Try All"); assert "Spent: " in m("app", do="build", name="try-all", desk="agents", code=open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "kit/examples/all.rs")).read())
        assert "Try It" in m("app", do="list") and "Try It" in c("apps")[0], "agents hear of it"
        t = time.time()
        try: m("launch", command="no-such-program"); raise AssertionError("opened nothing")
        except RuntimeError as e: assert "no such program" in str(e) and time.time() - t < 6
    finally:
        for x in c("windows"):
            if x["app"] in ("try-it", "try-all"): c("close", window=x["window"])
        for n in "try-it", "try-all":
            if n in m("app", do="list"): m("app", do="remove", name=n)
        c.sh("rm -rf ~/apps/.removed/try-* ~/.local/share/apps/try-*")
    assert not jobs(), "its schedules went with it"
    print("ok making: first start, an app built, used, changed back and removed")


def copying():
    """Everyone copies and pastes at once in one app, each their own; what a person copied outlives the app it came from."""
    c.sh("cd /tmp; pkill -x mousepad; rm -f c? d?; for i in 0 1 2 3; do echo -n text of $i >c$i; >d$i; done; echo -n the persons >c4; >d4"); time.sleep(.5)
    w = [[c("launch", command=f"mousepad --opening-mode=window /tmp/{x}{i}", actor=AGENTS[i])["window"] for x in "cd"] for i in range(4)]
    c("view", desk="me"); mine = c("launch", command="mousepad --opening-mode=window /tmp/c4", desk="me")["window"]; time.sleep(.5)
    person(c, "k 30 29", "k 46 29", "s .3")
    def work(q, a):
        for _ in range(5):
            q("do", actor=AGENTS[a], window=w[a][0], ops=[{"key": "ctrl+a"}, {"key": "ctrl+c"}])
            q("do", actor=AGENTS[a], window=w[a][1], ops=[{"key": "ctrl+a"}, {"key": "ctrl+v"}, {"key": "ctrl+s"}])
    together(work); until(lambda: [c.sh(f"cat /tmp/d{i}") for i in range(4)] == [f"text of {i}" for i in range(4)], "each agent pasted its own")
    c("close", window=mine); until(lambda: mine not in [x["window"] for x in c("windows")], "closed")
    got = c("launch", command="xfce4-terminal --disable-server -x sh -c 'cat >/tmp/d4'", desk="me")["window"]; time.sleep(.7)
    person(c, "k 47 29 42", "s .3", "k 28", "s .2"); until(lambda: c.sh("cat /tmp/d4").strip() == "the persons", f"the person pasted after the app was gone, {c.sh('cat /tmp/d4')!r}")
    for x in [got, *sum(w, [])]: c("close", window=x)
    print("ok copying: 4 agents and a person, each their own, also when the app is gone")


def shots():
    """Screenshots as on a Mac: everything, an area, a window with Space, Escape, and copied instead of saved."""
    files = lambda: set(c.sh("ls -1 ~/Pictures/Screenshot* 2>/dev/null").split("\n")) - {""}
    size = lambda f: tuple(int(x) for x in c.sh(f"python3 -c \"import struct,sys; print(*struct.unpack('>II', open(sys.argv[1],'rb').read()[16:24]))\" '{f}'").split())
    c("view", desk="me"); person(c, "k 1"); was, mine = files(), set()
    def took(*steps):
        have = files(); person(c, *steps); until(lambda: files() - have and size(next(iter(files() - have))), "a file"); f, = files() - have; mine.add(f); return size(f)
    try:
        W, H = c("stats")["size"]; pad = c("launch", command="mousepad", desk="me")["window"]; time.sleep(.6)
        x, y, w, h = next(z["rect"] for z in c("windows") if z["window"] == pad)
        assert took("k 4 125 42") == (W, H), "everything"
        got = took("k 5 125 42", "m 100 120", "d", "m 250 200", "m 400 320", "u"); assert abs(got[0] - 300) < 3 and abs(got[1] - 200) < 3, got
        got = took("k 5 29 42", "k 57", f"m {x + 60} {y + 60}", "s .1", "d", "u"); assert got == (w, h + 34), (got, w, h)
        now = files(); person(c, "k 5 125 42", "m 100 120", "d", "m 300 300", "k 1", "u", "k 4 125 29 42", "s .3"); assert files() == now and "Copied" in c("stats")["note"]
        c("close", window=pad)
    finally:
        for f in mine: c.sh(f"rm -f '{f}'")
    assert files() == was; print("ok shots: everything, area, window, Escape, copied")


def skills():
    """A skill is tried before it is kept, runs for many items at once, and goes back a version when a new one keeps failing."""
    m = Mcp("sam")
    def skill(**a):
        r = m.ask("tools/call", name="skill", arguments=a); return r["isError"], r["content"][0]["text"]
    good = "def run(name: str, n: int = 2):\n    w = launch('mousepad')\n    w.type(name * n)\n    w.expect(name * n)\n    return name * n"
    bad, t = skill(do="save", name="suite_word", about="type a word", code=good.replace("return name", "return nome"), **{"with": {"name": "ab"}})
    assert bad and "not saved" in t and "line 5" in t, t
    bad, t = skill(do="save", name="suite_word", about="type a word", code=good, **{"with": {"name": "ab"}}); assert not bad and '"abab"' in t, t
    assert "suite_word(name: str, n: int = 2): type a word" in m.ask("initialize", clientInfo={"name": "sam"})["instructions"]
    t = time.time(); bad, r = skill(do="run", name="suite_word", **{"with": [{"name": x, "n": "3"} for x in "pqrs"]}); t = time.time() - t
    assert not bad and [x in r for x in ('"ppp"', '"qqq"', '"rrr"', '"sss"')] == [True] * 4, r
    assert not skill(do="save", name="suite_word", about="fails later", code="def run(name: str):\n    assert name == 'ab'\n    return 'new'", **{"with": {"name": "ab"}})[0]
    skill(do="run", name="suite_word", **{"with": {"name": "x"}}); bad, r = skill(do="run", name="suite_word", **{"with": {"name": "x"}}); assert "version before it is back" in r, r
    bad, r = skill(do="run", name="suite_word", **{"with": {"name": "x"}}); assert not bad and '"xx"' in r, r
    skill(do="remove", name="suite_word"); c.sh("rm -f ~/skills/.before/suite_word.py")
    p = m.ask("tools/call", name="see", arguments={})["content"][0]; assert p["type"] == "image" and p["data"].startswith("iVBOR") and len(p["data"]) > 10000
    w = c("launch", command="mousepad")["window"]; time.sleep(1); c("shot", window=w, path="/tmp/w.ppm"); assert int(c.sh("tail -c +20 /tmp/w.ppm | tr -d '\\000' | wc -c")) > 100000, "the picture of a window is black"; c("close", window=w)
    print(f"ok skills: tried first, 4 at once in {t:.1f}s, back to the old one; pictures over MCP")


def pieces():
    """Only what changes is drawn again: the result must be what drawing everything gives."""
    c("view", desk="me"); wins = [c("launch", command="mousepad", desk="me")["window"] for _ in range(2)]; time.sleep(1)
    x, y, w, h = next(o["rect"] for o in c("windows") if o["window"] == wins[1])
    at = f"m {x + w // 2} {y + h // 2}"
    person(c, at, "d", "u"); c("poke"); time.sleep(.2)
    def same():
        c("poke"); time.sleep(.1)
        person(c, *write("drawn in pieces\nand whole\n"), *[f"m {x + w // 2 + i * 5} {y + h // 2 - i * 3}\ns .016" for i in range(25)], *write("again"), at)
        return c.sh("cat > /tmp/same.py <<'X'\nimport json,socket,time\ns=socket.create_connection(('127.0.0.1',7778)); f=s.makefile('rw')\ndef q(**a): f.write(json.dumps(a)+'\\n'); f.flush(); return json.loads(f.readline())\n"
                    "q(cmd='shot',path='/tmp/a.ppm'); q(cmd='poke'); time.sleep(.06); q(cmd='shot',path='/tmp/b.ppm')\nprint(open('/tmp/a.ppm','rb').read()==open('/tmp/b.ppm','rb').read())\nX\npython3 /tmp/same.py").strip() == "True"
    until(same, "the screen drawn in pieces to match a whole one", 20)  # again from the start each time: the caret blinks
    c.sh("pkill mousepad; rm -rf ~/.local/share/Mousepad"); until(lambda: not any(o["window"] in wins for o in c("windows")), "the editors gone")
    # Shrunken, on the agents' desktop: text that came bit by bit is as sharp as when the window is drawn anew. Only the carets blink.
    c("set", act="pane\t1"); c("view", desk="agents"); wins = [c("launch", command="mousepad --disable-server", desk="agents")["window"] for _ in range(4)]; time.sleep(SLOW)
    for i in range(40): c("do", actor="alice", window=wins[i % 4], ops=[{"type": f"word{i} " + "\n" * (i % 7 == 0)}])
    time.sleep(5); c("shot", path="/tmp/a.ppm"); c("view", desk="me"); time.sleep(SLOW); c("view", desk="agents"); time.sleep(2 * SLOW); c("shot", path="/tmp/b.ppm")
    w, h = c("stats")["size"]; n = int(c.sh(f"""python3 -c "a,b=(open(f'/tmp/{{x}}.ppm','rb').read()[-{w * h * 3}:] for x in 'ab'); print(len({{i//3 for i in range({w * 100 * 3},len(a)) if a[i]!=b[i]}}))" """))
    assert n < 200, f"{n} points differ"
    # Each asks whether to save: windows so small that they fit as they are.
    for w in wins: c("close", window=w)
    until(lambda: sum(w["size"][0] < 900 for w in c("windows")) == 4, "four questions"); time.sleep(SLOW); assert all(p[3] <= 1 for p in c("stats")["spots"])
    c.sh("pkill mousepad; rm -rf ~/.local/share/Mousepad"); c("view", desk="me")
    print("ok pieces: what is drawn in pieces is what a whole drawing gives")


def panes():
    """The agents' desktop: tabs by key and click; whatever is done is on record, found by typing, and still there for programs outside; no keys in it."""
    m = Mcp("tracer"); word = f"w{random.randrange(10**9)}"
    m("shell", command=f"echo {word}"); m("model", do="add", server="http://127.0.0.1:9/v1", value="sk-secret-" + word); m("model", do="remove", server="http://127.0.0.1:9/v1")
    c("set", act="pane\t0"); person(c, "k 15", "k 15"); until(lambda: c("stats")["pane"] == 2, "two tabs on"); person(c, "k 1", *write(word)); until(lambda: c("stats")["found"] == 1, f"one trace, {c('stats')['found']}")
    person(c, "k 1"); t = next(u for u in c("stats")["ui"] if u[4].startswith('Set("pane') and "1" in u[4]); person(c, f"m {t[0] + 20} {t[1] + 9}", "d", "u", "s .1"); assert c("stats")["pane"] == 1
    assert word in m("traces", find=word) and "sk-secret" not in m("traces", find="model add", full=True, limit=5) + c.sh(f"grep sk-secret-{word} ~/.local/share/dual/traces.jsonl")
    c("set", act="pane\t0"); rates = []
    for _ in range(25):  # a hand on the mouse redraws too, so one quiet second is enough
        w = c("stats")["frames"]; time.sleep(1); rates.append(c("stats")["frames"] - w)
        if rates[-1] < 5: break
    assert rates[-1] < 5, f"it never rests: {rates}"
    c("view", desk="me"); print("ok panes: tabs, traces found and kept, keys left out, at rest when nobody works")


def settings():
    """Settings change what they say: own wallpaper, screen size, time zone, name; a connection that fails is undone; people log in with their password only."""
    act = lambda a: c("set", act=a)
    say = lambda: c("stats")["note"] or ""
    c.sh("mkdir -p ~/Pictures; rm -f /tmp/hand.py; cat > /tmp/pic.py <<'X'\nimport zlib,struct\nk=lambda t,d: struct.pack('>I',len(d))+t+d+struct.pack('>I',zlib.crc32(t+d))\nopen('/home/dual/Pictures/own-test.png','wb').write(b'\\x89PNG\\r\\n\\x1a\\n'+k(b'IHDR',struct.pack('>IIBBBBB',300,300,8,2,0,0,0))+k(b'IDAT',zlib.compress((b'\\0'+bytes([9,200,30])*300)*300))+k(b'IEND',b''))\nX\npython3 /tmp/pic.py")
    dot = lambda: c.sh("tail -c 3 /tmp/s.ppm | od -An -tu1").split()  # the lower right corner
    was = c.sh("cat ~/.config/dual/settings 2>/dev/null")
    c("view", desk="me"); person(c, "k 1")
    try:
        act("page\t0"); person(c, "k 1"); act("ask\tpicture\t\twall\tme\t"); person(c, *write("own-test"), "s .2", "k 28", "s .6", "k 1", "s .3")
        until(lambda: c("shot", path="/tmp/s.ppm") and all(abs(int(a) - b) < 3 for a, b in zip(dot(), (9, 200, 30))), "the chosen picture on the desktop")
        act("mode\t1024x768"); until(lambda: c("stats")["size"] == [1024, 768], "the screen's new size")
        act("mode\t"); until(lambda: c("stats")["size"] != [1024, 768], "the old size")
    finally: c.sh("cat > ~/.config/dual/settings <<'X'\n" + was + "\nX\nrm -f ~/Pictures/own-test.png"); act("wall\tme\t" + next((l.split("\t")[1] for l in was.splitlines() if l.startswith("wall-me\t")), "/usr/share/dual/me.png"))
    old = c.sh("cat /etc/dual/net"); act("net\t10.0.2.15/24 10.0.2.77 10.0.2.3"); until(lambda: "did not answer" in say(), f"a warning, {say()!r}", 15)
    assert c.sh("cat /etc/dual/net") == old and "10.0.2.2 " in c.sh("ip route"), "the old connection is back"
    act("net\tnonsense"); until(lambda: "Give an address" in say(), "nonsense is refused")
    act("new\tzoe"); person(c, *write("s3cret Pass\n")); until(lambda: "zoe can log in" in say(), f"a new person, {say()!r}")
    try:
        act("lock"); act("who\tzoe"); person(c, *write("wrong\n"), "s 1.6"); assert c("stats")["lock"] == "zoe" and c("stats")["user"] == "dual"
        person(c, *write("open")); assert not c("stats")["menu"], "the lock keeps the keys"
        def leave(*steps):
            try: person(c, *steps)
            except (OSError, ValueError): pass  # the session it ran in is over
        leave("k 1", *write("s3cret Pass\n"))
        def user(n):
            try: c.again(); return c("stats")["user"] == n and c("stats")["lock"]  in (None, "dual")
            except (OSError, ValueError): return False
        until(lambda: user("zoe"), "zoe is in", 15); assert c.sh("whoami; ls -A ~").split()[0] == "zoe" and "root" not in c.sh("sudo -n id")
        c.sh("rm -f /tmp/hand.py"); act("lock"); act("who\tdual"); leave("k 28"); until(lambda: user("dual"), "dual is back", 15)
    finally: c.sh("rm -f /tmp/hand.py"); act("deluser\tzoe"); until(lambda: "zoe:x" not in c.sh("cat /etc/passwd") and "zoe" not in c.sh("ls /home"), "zoe is gone")
    print("ok settings: own wallpaper, screen size, network undone, people log in and out")


def line():
    """The line tells commands, apps and requests apart, keeps its folder, stops what hangs, and gets real work out of a model if there is one."""
    top = lambda q: (person(c, "k 1", "k 57 29", *write(q), "s .1"), c("stats")["menu"][4])[1]
    c("view", desk="me")
    for q, want in {"ls -la /": "run", "cd /etc": "run", "git status": "new", "find all invoices from may": "new", "sort these by date": "new", "chromium": "", "top": "term", "http://x.y/v1": "web"}.items():
        got = top(q); assert (got or "").replace("ask", "new")[:3] == want[:3], (q, got, want)
    person(c, "k 1", "k 57 29", *write("cd /etc && pwd\n"), "s .3", *write("cat hostname; exit 3\n"), "s .3", *write("sleep 60 && echo no\n"), "s .3", "k 46 29", "s .4", "k 1")
    a, b, d = c("log")[-3:]
    assert a["out"] == "/etc\n" and b["out"] == "dual\n[exit 3]" and b["is"] == "Failed" and d["is"] == "Stopped", (a, b, d)
    # What was asked for arrives: the line makes room, but not under somebody's typing.
    for typed in "", "and":
        person(c, "k 57 29", *write("cd\n"), "s .2", *write(typed), "s .1")
        w = c("launch", command="mousepad", desk="me", actor="zoe")["window"]
        assert bool(c("stats")["menu"]) == bool(typed), ("the line stays only while typing", typed)
        person(c, "k 1"); c("close", window=w); until(lambda: all(x["window"] != w for x in c("windows")), "closed")
    c("bye", actor="zoe")
    if not any(m["up"] and m["kind"] == "server" for m in c("models")): return print("ok line (no model to ask)")
    c.sh("rm -rf /tmp/shop; mkdir /tmp/shop; echo 'pens 12' > /tmp/shop/a.txt; echo 'ink 30' > /tmp/shop/b.txt")
    person(c, "k 57 29", *write("add up the numbers in /tmp/shop/*.txt and write only the total to /tmp/shop/total"), "s .1", *(["k 108"] if c("log") and any(e["who"] for e in c("log")) else []), "k 28", "s .2", "k 1")
    until(lambda: c("log")[-1]["is"] != "Working", "the agent", 60); e = c("log")[-1]
    assert c.sh("cat /tmp/shop/total").strip() == "42", e
    # From Activity: just typing starts a new agent each time, side by side; the arrows choose one to tell more.
    n = len(c("log")); c("set", act="pane\t0"); person(c, "k 1", "k 1")
    for w in "red", "blue": person(c, *write(f"write the word {w} to /tmp/shop/{w}"), "k 28", "s .3")
    until(lambda: len(c("log")) == n + 2, "both are on it"); who = [x["who"] for x in c("log")[-2:]]; assert len(set(who)) == 2, who
    until(lambda: all(x["is"] != "Working" for x in c("log")), "both are done", 60); assert c.sh("cat /tmp/shop/red; echo; cat /tmp/shop/blue").split() == ["red", "blue"], c("log")[-2:]
    for _ in range(20):
        if c("stats")["tell"][0] == who[0]: break
        person(c, "k 106", "s .05")
    person(c, *write("now write the word green to /tmp/shop/green"), "k 28"); until(lambda: len(c("log")) == n + 3 and c("log")[-1]["is"] != "Working", "it was told more", 60)
    assert c("log")[-1]["who"] == who[0] and c.sh("cat /tmp/shop/green").strip() == "green" and c("stats")["tell"][1] == "", c("log")[-1]
    # Its red button ends even a long command at once.
    person(c, "k 1", *write("run the command: sleep 77"), "k 28"); until(lambda: c.sh("pgrep -fc '[s]leep 77'; true") != "0\n", "it sleeps")
    who = c("log")[-1]["who"]; c("set", act=f"to\t{who}"); person(c, "s .2")
    x, y, w, h = next(u for u in c("stats")["ui"] if u[4] == f'Set("halt\\t{who}")')[:4]; person(c, f"m {x + w // 2} {y + h // 2}", "d", "u")
    until(lambda: c("log")[-1]["is"] == "Stopped" and c.sh("pgrep -fc '[s]leep 77'; true") == "0\n", "it stopped", 3)
    c("view", desk="me")
    print(f"ok line: told apart, folder kept, stopped; {e['who']} did a sum in files in {e['took']:.1f}s; two started and one told more on Activity")


if __name__ == "__main__":
    for w in c("windows"): c("close", window=w["window"])
    c.sh("sleep .3; pkill mousepad; pkill xfce4-terminal; pkill chromium; sleep .5; rm -rf ~/.local/share/Mousepad")
    c("set", act="f-shut"); t = time.time(); began = float(c.sh("date +%s"))
    # The machine knows of no model by itself; as a person would, give it one.
    if not any(x["ready"] and x["kind"] == "server" for x in json.loads(Mcp("boss")("agents"))["models"]): Mcp("boss")("model", do="add", server=os.environ.get("DUAL_LLM", "http://10.0.2.2:8000/v1"))
    # The person here types on a US keyboard, whatever theirs is.
    keys = c.sh("sed -n 's/^keys.//p' ~/.config/dual/settings").strip() or "us"; c("set", act="keys\tus")
    try:
        forms(); wins, *_ = flood(); views(wins)
        for f in desktop, dock, tools, manage, line, copying, shots, pieces, skills, panes, away, making, settings: f()
    finally: c.again(); c("set", act=f"f-forget\t{began}"); c("set", act="keys\t" + keys)
    print(f"all in {time.time() - t:.0f}s")
