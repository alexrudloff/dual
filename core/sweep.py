"""Everything test.py leaves out, because it changes the machine: people, passwords, the store, updates, sign-in pages, a restart.
For a throwaway VM: DUAL_PORT=7999 DUAL_RUN=/tmp/try ./dual start --headless; DUAL_PORT=7999 python3 core/sweep.py. Needs the network, and a model server on this Mac's port 8000."""
import json, os, random, subprocess, sys, time
import test as T
if T.PORT == 7779: sys.exit("not on the machine in use: set DUAL_PORT to a throwaway one")
c = T.c; until = T.until; m = T.Mcp("sweep")
P = lambda *a: T.person(c, *a)
act = lambda *a: c("set", act="\t".join(a))
note = lambda: str(c("stats")["note"])
sh = lambda x: c.sh(x).strip()
ui = lambda s: [u for u in c("stats")["ui"] if s in u[4]]
form = lambda: c("stats")["form"]
def click(u, b="d", e="u"): P(f"m {u[0] + u[2] // 2} {u[1] + u[3] // 2}", b, e, "s .3")
def right(u): P(f"m {u[0] + u[2] // 2} {u[1] + u[3] // 2}", "r", "s .4")
def closed():
    for w in c("windows"): c("close", window=w["window"])
    until(lambda: not c("windows"), "all windows closed")
bad = []
def check(f):
    try: r = f(); print("ok  ", f.__name__, "" if r is None else r)
    except Exception as e: bad.append(f.__name__); print("FAIL", f.__name__, repr(e)[:400])
    if f.__name__ not in ("reboot", "shut_down"): act("nothing"); act("f-shut"); P("k 1", "s .1")


act("f-shut"); time.sleep(.5)
@check
def clock(): act("clock","12"); until(lambda: "12" in sh("cat ~/.config/dual/settings"),"12"); act("clock","24"); return sh("cat ~/.config/dual/settings")
@check
def tz(): act("tz","Asia/Tokyo"); until(lambda: sh("cat /etc/dual/tz")=="Asia/Tokyo","zone"); act("tz","Nowhere/No"); until(lambda: "no time zone" in note(),note()); act("tz","America/New_York")
@check
def host(): act("host","thinbox"); until(lambda: sh("hostname")=="thinbox","name"); act("host","bad name"); until(lambda: "letters" in note(),note()); return sh("ping -c1 thinbox >/dev/null && echo resolves")
@check
def people():
    act("adduser","ann","pw1"); until(lambda: "ann" in sh("cat /etc/passwd"),"made"); time.sleep(1); assert sh("printf 'ann\\npw1\\n' | sudo dual check && echo y")=="y"
    act("passwd","ann","pw2"); time.sleep(1.5); assert sh("printf 'ann\\npw2\\n' | sudo dual check && echo y")=="y"; assert sh("printf 'ann\\npw1\\n' | sudo dual check && echo y")!="y"
    act("admin","ann","1"); until(lambda: "ann" in sh("grep ^sudo /etc/group"),"admin"); act("admin","ann","0"); until(lambda: "ann" not in sh("grep ^sudo /etc/group"),"standard")
    act("admin","dual","0"); until(lambda: "administrator" in note(),"kept one: "+note()); act("deluser","dual"); until(lambda: "logged in as" in note(),note())
    act("person","ann","0"); time.sleep(.3); assert ui("Item("),"menu"; act("nothing"); act("deluser","ann"); until(lambda: "ann" not in sh("cat /etc/passwd; ls /home"),"gone")
    act("adduser","Bad Name",""); until(lambda: note()!="None" and "removed" not in note(),note()); return note()[:80]
@check
def password_by_typing():
    act("mypass"); P("s .3",*T.write("s3cret"),"k 28","s 1.5"); assert sh("printf 'dual\\ns3cret\\n' | sudo dual check && echo y")=="y"
    P("k 1"); act("lock"); time.sleep(.3); assert c("stats")["lock"] is not None; P(*T.write("wrong"),"k 28","s 1.5"); assert c("stats")["lock"] is not None; P(*T.write("s3cret"),"k 28"); until(lambda: c("stats")["lock"] is None,"unlocked"); act("passwd","dual",""); time.sleep(1)
@check
def wallpaper_from_web():
    import http.server,threading,functools
    class H(http.server.SimpleHTTPRequestHandler):
        def log_message(s,*a): pass
    h=http.server.ThreadingHTTPServer(("127.0.0.1",0),functools.partial(H,directory=os.path.join(os.path.dirname(os.path.abspath(__file__)),"share/walls"))); threading.Thread(target=h.serve_forever,daemon=True).start()
    act("wall","me",f"http://10.0.2.2:{h.server_port}/ink.png"); until(lambda: "Pictures/ink.png" in sh("cat ~/.config/dual/settings"),"set: "+note()); act("wall","me","/etc/passwd"); until(lambda: "not a picture" in note(),note()); act("wall","me",f"http://10.0.2.2:{h.server_port}/none.png"); until(lambda: "could not be downloaded" in note(),note()); h.shutdown(); act("wall","me","/usr/share/dual/me.png")
@check
def screenshots():
    sh("rm -f ~/Pictures/*"); act("snap","all"); until(lambda: sh("ls ~/Pictures | wc -l")=="1","saved"); time.sleep(.5); f=sh("ls -d ~/Pictures/*"); assert "PNG" in sh(f"file '{f}'") or sh(f"head -c4 '{f}' | tail -c3")=="PNG"
    act("copy",f); assert "Copied" in note(); act("open",f); until(lambda: any("Screenshot" in w["title"] for w in c("windows")),"shown",15); act("files",f); until(lambda: any(w["app"]=="pcmanfm" for w in c("windows")),"folder",10); act("trash",f); until(lambda: sh("ls ~/Pictures | wc -l")=="0","trashed")
    act("snap","bar"); time.sleep(.3); act("snap","kind","1"); act("snap","copy"); act("snap","none")
    for w in c("windows"): c("close",window=w["window"])
@check
def store():
    c("view",desk="me"); P(*T.write("galculator"),"s .6","k 28"); until(lambda: sh("command -v galculator")!="","installed",60); time.sleep(2); r=note()
    act("uninstall","galculator","Galculator"); until(lambda: sh("command -v galculator")=="","removed",30); return r
@check
def store_no(): act("uninstall","nosuch","Nosuch"); until(lambda: "did not come from" in note(),note())
@check
def update(): act("update"); until(lambda: any(x in note() for x in ("up to date","pdated","did not","rror")),"answer: "+note(),120); return note()
@check
def change(): act("change","x"); time.sleep(.3); assert c("stats")["menu"],"line open"; P(*T.write("bigger"),"s .2"); return str(c("stats")["menu"])[:80]
@check
def traces():
    N=str(random.random())[2:]
    m("shell",command="echo needle"+N+""); act("seek","needle"+N+""); time.sleep(.4); s=c("stats"); assert s["pane"]==2 and s["found"]==1,s["found"]; act("sift","1"); time.sleep(.2); n=c("stats")["found"]; act("sift","0"); time.sleep(.4); t=ui("trace"); assert t; act(*eval(t[0][4][4:-1]).split("\t")); time.sleep(.2); c("view",desk="me"); return f"sift {n}"
@check
def move_and_show():
    w=c("launch",command="mousepad",desk="agents")["window"]; m("show",window=w); assert next(x for x in c("windows") if x["window"]==w)["desk"]=="me"; c("move",window=w,desk="agents"); assert next(x for x in c("windows") if x["window"]==w)["desk"]=="agents"; m("close",window=w)
@check
def drag_and_scroll():
    sh("seq 500 > /tmp/n.txt"); w=int(m("launch",command="mousepad /tmp/n.txt").split()[1]); a=m("see",window=w) if 0 else None
    c("shot",window=w,path="/tmp/1.ppm"); print("     ",m("act",window=w,steps=[{"scroll":[300,300,0,10]}])[:90] if "scroll" in json.dumps(m.ask("tools/list")) else "no scroll step"); time.sleep(.5); c("shot",window=w,path="/tmp/2.ppm"); assert sh("cmp -s /tmp/1.ppm /tmp/2.ppm || echo moved")=="moved"
    print("     ",m("act",window=w,steps=[{"drag":[60,100,60,220]},{"key":"ctrl+c"}])[:90]); m("act",window=w,steps=[{"key":"ctrl+a"}]); m("close",window=w)
for who,key in (("claude","claude"),("codex","openai")):
    def signin(who=who):
        act("f-hello"); time.sleep(.5); b=ui(f"f-login\\t{who}"); assert b,"a button on the first screen"; click(b[0])
        until(lambda: c("windows"),"a window",10); t=time.time()
        def seen():
            for w in c("windows"):
                try: l=m("look",window=w["window"])
                except Exception: continue
                if w["app"].startswith("chrom") and time.time()-t>4 or "http" in l: return w["title"],l
        until(seen,"a sign-in page",150); time.sleep(4); ws=[(w["title"],w["app"]) for w in c("windows")]
        for w in c("windows"): c("close",window=w["window"])
        sh(f"pkill -f '{who}.*login'; pkill xfce4-terminal; pkill chromium; true"); return ws
    signin.__name__="sign_in_"+who; check(signin)
@check
def setting_up():
    act("f-hello"); [act("f-back") for _ in range(6)]; assert form()["kind"] == "lang"; time.sleep(.3); click(ui("fr_FR")[0]); P("k 28", "s .3")
    assert form()["kind"] == "keys" and "\nkeys\tfr" in sh("cat ~/.config/dual/settings"), "the keyboard of that language"; P("k 32", "k 18", "k 22", "k 20", "k 31", "k 46", "k 35", "s .2"); act("f-pick", "v", "de"); P("k 28", "s .3")
    assert form()["kind"] == "you"; [P("k 14") for _ in range(20)]; P(*T.write("yoe Quint"), "k 15", *T.write("abc"), "k 15", *T.write("abd"), "k 28", "s .4"); assert "not the same" in form()["why"]
    P("k 14", *T.write("c"), "k 28", "s 1"); assert form()["kind"] == "net" and ":zoe Quint:" in sh("cat /etc/passwd"), sh("cat /etc/passwd | tail -3"); assert sh("printf 'dual\\nabc\\n' | sudo dual check && echo y") == "y"
    until(lambda: ui("f-save") and c("stats")["form"]["kind"] == "net", "net"); P("k 28", "s .3"); assert form()["kind"] == "zone"; P(*T.write("nowhereville"), "s .2"); assert not ui("f-pick\\tv"); P(*["k 14"] * 12, *T.write("tokzo"), "s .2", "k 28")
    until(lambda: form()["kind"] == "hello" and sh("cat /etc/dual/tz") == "Asia/Tokyo", str(form())); act("f-shut"); act("lang", "en_US"); act("passwd", "dual", "")
@check
def keyboards():
    closed(); act("keys", "de"); c("view", desk="me"); sh("rm -f /tmp/kb.txt; touch /tmp/kb.txt"); m("launch", command="mousepad /tmp/kb.txt", desk="me"); until(lambda: c("windows"), "open"); w = c("windows")[0]["window"]; time.sleep(T.SLOW)
    ours = ["k 21", "k 44", "k 39", "k 16 100", "k 13", "k 18", "k 28"]; P(*ours, "s .3"); m("act", window=w, steps=[{"type": "yz;@ż\n"}]); P(*ours, "s .3", "k 31 29", "s .3")
    try: until(lambda: sh("cat /tmp/kb.txt").split() == ["zyö@é", "yz;@ż", "zyö@é"], "typed on both")
    finally: act("keys", "us"); closed()
@check
def name_servers(): act("dns", ""); until(lambda: "1.1.1.1" not in sh("cat /etc/resolv.conf"), "the network's own", 15); act("dns", "1.1.1.1, 1.0.0.1"); until(lambda: sh("grep -c 1.0.0.1 /etc/resolv.conf") == "1", "ours again", 15); act("dns", "x"); until(lambda: "are addresses" in note(), note()); return sh("nslookup -type=a example.com | tail -2")
@check
def somebody_new():
    for x in json.loads(m("agents"))["models"]:
        if x["kind"] == "server": m("model", do="remove", server=x["url"])
    for a in json.loads(m("agents"))["agents"]:
        if a["kept"]: m("agent", do="dismiss", name=a["name"])
    sh("mkdir -p ~/.local/bin; mv ~/.local/bin/claude /tmp/claude.real 2>/dev/null; rm -f /tmp/in; printf '#!/bin/sh\\ncase \"$*\" in *login) sleep 3; touch /tmp/in;; *) test -f /tmp/in;; esac\\n' > ~/.local/bin/claude; chmod +x ~/.local/bin/claude")
    time.sleep(6); assert all(x["kind"] != "server" and not x["ready"] for x in json.loads(m("agents"))["models"]), "it knows something"
    c("view", desk="me"); P("k 57 29", "s .3", *T.write("i want a calculator"), "s .2", "k 28", "s .5"); assert form() and form()["kind"] == "hello", "asking with nothing set up starts here"
    P("k 28", "s .2"); assert "First sign in" in form()["why"]; act("f-own"); P(*T.write("localhost:9"), "k 28"); until(lambda: "another one" in form()["why"], str(form()), 12)
    act("f-hello"); time.sleep(.5); click(ui("f-login\\tclaude")[0]); until(lambda: c("windows"), "the sign-in", 10); until(lambda: not c("windows") and ui("f-pick\\tmodel\\tClaude"), "signed in, windows put away", 25)
    P("k 28"); until(lambda: form() is None, str(form())); a = json.loads(m("agents")); assert a["agents"] and next(x for x in a["models"] if x["name"] == "Claude")["first"], a
    sh("rm -f /tmp/in ~/.local/bin/claude; mv /tmp/claude.real ~/.local/bin/claude")
@check
def own_server():
    for a in json.loads(m("agents"))["agents"]:
        if a["kept"]: m("agent",do="dismiss",name=a["name"])
    act("f-hello"); act("f-own"); P(*T.write("10.0.2.2:9"),"k 28"); until(lambda: "does not work" in form()["why"],str(form()),12); r=form()["why"]
    act("f-own"); act("f-pick","url",""); P("s .2"); act("f-own"); P(*T.write("10.0.2.2:8000"),"k 28"); until(lambda: form() is None,str(form()),15); a=json.loads(m("agents")); assert any(x["kept"] for x in a["agents"]) and any(x["first"] and x["url"].endswith(":8000/v1") for x in a["models"]),a; return r
@check
def agents_and_tasks_by_hand():
    book=lambda: json.loads(sh("cat ~/.config/dual/agents.json"))
    closed(); act("pane","3"); act("f-new","agent"); act("f-at","about"); P(*T.write("counts things")); act("f-at","name"); P(*T.write("Tim"),"s .2"); act("f-save"); until(lambda: form() is None and any(a["name"]=="Tim" and a["about"]=="counts things" for a in book()["agents"]),"made "+str(form()))
    act("f-edit","agent","Tim"); act("f-pick","model",next(x["url"] for x in json.loads(m("agents"))["models"] if x["kind"] == "server")); act("f-save"); until(lambda: next(a for a in book()["agents"] if a["name"]=="Tim")["model"],"its model")
    act("f-new","jobfor","Tim"); P(*T.write("say hi"),"s .2"); act("f-pick","rhythm","days"); act("f-day","tue"); act("f-day","mon"); act("f-save"); until(lambda: book()["jobs"],"planned "+str(form())); j=book()["jobs"][0]; assert j["when"]=="tue 08:00" and j["who"]=="Tim",j; i=str(j["id"])
    act("f-flip",i); until(lambda: "| off" in m("schedule",do="list"),"off"); act("f-flip",i); until(lambda: "| off" not in m("schedule",do="list"),"on")
    act("f-run",i); until(lambda: "last answer" in m("schedule",do="list"),"ran",60); act("f-notes","Tim"); until(lambda: any("notes.md" in w["title"] for w in c("windows")),"notes",10); closed()
    act("f-new","task","Tim"); P(*T.write("reply with the word fig"),"s .2"); act("f-save"); until(lambda: any(a["name"]=="Tim" and "fig" in (a["result"] or "").lower() for a in json.loads(m("agents"))["agents"]),"answered",60)
    act("f-new","job"); P(*T.write("x"),"s .2"); act("f-pick","rhythm","daily"); act("f-at","time"); P(*["k 14"]*5,*T.write("99"),"s .2"); act("f-save"); until(lambda: form() and form()["why"],"says why"); r=form()["why"]; act("f-shut")
    act("f-unplan",i); until(lambda: not book()["jobs"],"removed"); act("f-dismiss","Tim"); until(lambda: not any(a["name"]=="Tim" for a in book()["agents"]),"dismissed"); return r
@check
def in_plain_words():
    act("pane","3"); act("f-part","1"); act("f-shut"); time.sleep(.3); P(*T.write("every weekday at 7 in the morning tell me a joke"),"k 28"); until(lambda: "eekday" in m("schedule",do="list"),"planned",90); r=m("schedule",do="list"); act("f-unplan",r.split(".")[0]); return r[:110]
@check
def phone_forms():
    m("phone",do="ntfy",value=""); act("f-new","ntfy"); P(*T.write("http://10.0.2.2:9/x"),"s .2"); act("f-save"); until(lambda: form() is None,"kept"); act("f-test"); until(lambda: "Could not reach your phone" in note(),note(),25); m("phone",do="ntfy",value="")
    act("f-new","telegram"); P(*T.write("123:wrong"),"s .2"); act("f-save"); until(lambda: "does not know this token" in note(),note(),25); act("f-bot")
@check
def models_by_hand():
    one=lambda: next(x for x in json.loads(m("agents"))["models"] if x["url"].endswith(":8000/v1")); u=one()["url"]
    act("pane","3"); act("f-part","2"); time.sleep(.5); was=one()["first"]
    for word,see in ((("Stop Using First" if was else "Use First"),lambda: one()["first"]!=was),(("Use First" if was else "Stop Using First"),lambda: one()["first"]==was),("Turn Off",lambda: one()["off"]),("Turn On",lambda: not one()["off"])):
        click(next(x for x in ui("Source(") if u in x[4])); i=ui("Item("); assert i,"menu"
        n={"Stop Using First":-4,"Use First":-4,"Turn Off":-3,"Turn On":-3}[word]; click(i[n]); until(see,word)
    act("f-source","server",u); until(lambda: one()["off"],"switch off"); act("f-source","server",u); until(lambda: not one()["off"],"switch on")
    act("f-new","server"); P(*T.write("10.0.2.2:9"),"k 28"); until(lambda: form() and "does not work" in form()["why"],"says why",12)
@check
def skills_by_hand():
    m("skill",do="save",name="sweep_say",about="says it back",code="def run(x: str): return x",**{"with":{"x":"a"}}); act("pane","3"); act("f-part","4"); time.sleep(.5); assert ui("f-skill"),"listed"; act("f-skill","sweep_say"); until(lambda: any("sweep_say" in w["title"] for w in c("windows")),"opened",10); closed(); act("f-unlearn","sweep_say"); until(lambda: "sweep_say" not in m("skill",do="list"),"removed")
@check
def right_clicks():
    closed(); c("view",desk="me"); time.sleep(.4); P("m 700 420","r","s .4"); d=len(ui("Item(")); assert d>=4,d; P("k 1","s .2")
    right(ui('App("org.xfce.mousepad")')[0]); i=ui("Item("); assert len(i)>=3,i; click(i[0]); until(lambda: c("windows"),"Open",10); time.sleep(.5)
    right(ui('App("org.xfce.mousepad")')[0]); click(ui("Item(")[-1]); until(lambda: not c("windows"),"Quit"); return f"{d} on the desktop"
@check
def ask_from_first_screen(): act("f-say","reply with only the word plum"); until(lambda: "plum" in str(c("log")[-1:]).lower(),"answered",60)
@check
def hires():
    n=m("agent",do="start",text="Make me an agent called Joy who tells me one new joke every weekday at 9 in the morning").split()[0]; m("agent",do="wait",name=n,timeout_s=90)
    kept=[a["name"] for a in json.loads(m("agents"))["agents"] if a["kept"]]; jobs=m("schedule",do="list")
    try: assert "Joy" in kept and "by Joy" in jobs and "09:00" in jobs, (kept,jobs)
    finally: m("agent",do="dismiss",name="Joy")
@check
def a_team():
    n=m("agent",do="start",text="Use the `team` tool to give two helpers one task each: one says the capital of France, the other the capital of Peru. Then answer with both.").split()[0]; r=m("agent",do="wait",name=n,timeout_s=120); assert "Paris" in r and "Lima" in r,r; assert any(a["team_of"]==n for a in json.loads(m("agents"))["agents"]),"it used helpers"
@check
def key_and_remove_by_hand():
    import http.server, threading
    want = ["one"]
    class H(http.server.BaseHTTPRequestHandler):
        def log_message(s, *a): pass
        def do_GET(s):
            ok = s.headers.get("authorization") == "Bearer " + want[0]; s.send_response(200 if ok else 401); s.end_headers(); s.wfile.write(b'{"data":[{"id":"locked"}]}' if ok else b"{}")
    h = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H); threading.Thread(target=h.serve_forever, daemon=True).start(); at = f"10.0.2.2:{h.server_port}"
    one = lambda: next((x for x in json.loads(m("agents"))["models"] if at in x["url"]), None)
    row = lambda: next(x for x in ui("Source(") if at in x[4])
    act("pane", "3"); act("f-new", "server"); P(*T.write(at), "k 28"); until(lambda: form() and "needs a key" in form()["why"], str(form()), 12)
    act("f-at", "key"); P(*T.write("one"), "k 28"); until(lambda: form() is None and one() and one()["ready"], f"added with its key {form()} {one()}", 12)
    want[0] = "two"; until(lambda: not one()["ready"], "the old key fails", 15); act("pane", "3"); act("f-part", "2"); time.sleep(.5)
    click(row()); click(ui("Item(")[-2]); assert c("stats")["menu"], "asks for the key"; P(*T.write("two"), "k 28"); until(lambda: one()["ready"], f"the new key works {one()}", 15)
    P("k 1", "s .2"); act("pane", "3"); act("f-part", "2"); time.sleep(.5); click(row()); click(ui("Item(")[-1]); until(lambda: one() is None, "removed"); time.sleep(8); assert one() is None, "stays removed"; assert at not in sh("cat ~/.config/dual/models.json"); h.shutdown()
@check
def reboot():
    act("power","reboot"); time.sleep(4); 
    subprocess.run([sys.executable,os.path.join(os.path.dirname(os.path.abspath(__file__)),"ask.py"),str(T.PORT),"ready","20"],check=True); print("     ",T.Core()("run",command="cat /proc/uptime /etc/hostname")["out"].split()); assert "/skills ext4" in T.Core().sh("cat /proc/mounts"), "skills are on a disk of their own"
@check
def shut_down():
    import socket
    T.Core()("set", act="power\toff")
    def gone():
        try: socket.create_connection(("127.0.0.1", T.PORT), 1).close()
        except OSError: return True
    until(gone, "the machine is off", 30)
print("all of it works" if not bad else f"does not work: {bad}"); sys.exit(bool(bad))
