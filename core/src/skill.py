"""Runs a saved skill: reads {"file", "code", "me", "with": [{...}, ...]} and prints a line of JSON for each."""
import ast, json, os, queue, re, shlex, socket, sys, threading, time, traceback

_me = threading.local()


class SkillError(Exception): pass


def tool(name, /, **a):
    """Any tool of this computer. Returns its text; raises if it fails."""
    if not hasattr(_me, "f"): _me.f = socket.create_connection(("127.0.0.1", 7778)).makefile("rw")
    a.setdefault("as", getattr(_me, "name", ME))
    _me.f.write(json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": a}}) + "\n"); _me.f.flush()
    m = json.loads(_me.f.readline())
    if "error" in m: raise SkillError(m["error"]["message"])
    t = m["result"]["content"][0].get("text", "")
    if m["result"]["isError"]: raise SkillError(t)
    return t


class Window:
    def __init__(self, id): self.id = id
    def act(self, *steps): return tool("act", window=self.id, steps=list(steps))
    def set(self, name, value): return self.act({"set": {name: value}})
    def fill(self, **fields): return self.act({"set": fields})
    def press(self, name): return self.act({"press": name})
    def expect(self, text): return self.act({"wait": text})
    def type(self, text): return self.act({"type": text})
    def key(self, keys): return self.act({"key": keys})
    def click(self, x, y): return self.act({"click": [x, y]})
    def text(self, find=""):
        t = tool("look", window=self.id, find=find)
        found = re.findall(r' text="((?:[^"\\]|\\.)*)"', t) if find else []
        return "\n".join(re.sub(r"\\(.)", lambda m: "\n" if m[1] == "n" else m[1], f) for f in found) or t
    def show(self): tool("show", window=self.id)
    def close(self):
        """Without keeping what was not saved."""
        tool("close", window=self.id)
        for _ in range(20):
            time.sleep(.02); now = tool("windows")
            if f"window {self.id} " not in now: return
            if q := re.search(rf"window (\d+) .* of window {self.id} ", now): return tool("act", window=int(q[1]), steps=[{"press": "Don't Save"}])


def launch(command, desk="agents"):
    w = Window(int(tool("launch", command=command, desk=desk).split()[1]))
    _me.__dict__.setdefault("open", []).append(w)
    return w
def browse(url, desk="agents"): return launch(f"chromium --app={shlex.quote(url)}", desk)
def sh(command, timeout_s=60): return tool("shell", command=command, timeout_s=timeout_s)
def tell(text): return tool("tell", text=text)


TYPES = {"str": str, "int": int, "float": float, "bool": lambda v: v if isinstance(v, bool) else {"true": True, "yes": True, "on": True, "1": True}.get(str(v).strip().lower(), False)}


def arguments(code):
    """Names, types and which are needed, or what is wrong with the code."""
    top = ast.parse(code).body
    f = next((n for n in top if isinstance(n, ast.FunctionDef) and n.name == "run"), None)
    if not f: raise SkillError("a skill needs `def run(...)`, with one argument for each thing that varies")
    if f.args.vararg or f.args.kwarg: raise SkillError("name each argument of `run`; no * or **")
    for n in top:
        if not isinstance(n, (ast.Import, ast.ImportFrom, ast.FunctionDef, ast.ClassDef, ast.Assign)) and not (isinstance(n, ast.Expr) and isinstance(n.value, ast.Constant)):
            raise SkillError(f"line {n.lineno}: only imports, constants and functions may stand outside `run`")
    a = f.args.posonlyargs + f.args.args
    kinds = {x.arg: ast.unparse(x.annotation) if x.annotation else "" for x in a + f.args.kwonlyargs}
    return kinds, [x.arg for x in a[:len(a) - len(f.args.defaults)]] + [k.arg for k, d in zip(f.args.kwonlyargs, f.args.kw_defaults) if d is None]


def one(code, file, values):
    t = time.time()
    try:
        kinds, need = arguments(code)
        if set(need) - set(values) or set(values) - set(kinds): raise SkillError(f"nothing was done: it takes {list(kinds)}, needs {need}, and got {list(values)}")
        space = dict(globals()); exec(compile(code, file, "exec"), space)
        return {"ok": True, "returned": space["run"](**{k: TYPES.get(kinds[k], lambda v: v)(v) for k, v in values.items()}), "secs": round(time.time() - t, 1)}
    except BaseException as e:
        lines = code.splitlines()
        n = e.lineno if isinstance(e, SyntaxError) else next((f.lineno for f in reversed(traceback.extract_tb(e.__traceback__)) if f.filename == file), 0)
        return {"ok": False, "with": values, "error": f"{type(e).__name__}: {e}"[:1500] + (f"\nat line {n}: {lines[n - 1].strip()}" if n and n <= len(lines) else ""), "secs": round(time.time() - t, 1)}
    finally:
        # Windows of the agents' desktop are closed; what was shown to the person stays.
        for w in _me.__dict__.pop("open", []):
            try:
                if f"window {w.id} " in "\n".join(l for l in tool("windows").splitlines() if " on agents" in l): w.close()
            except Exception: pass


if __name__ == "__main__":
    q = json.load(sys.stdin); ME = q["me"]; out = sys.stdout; sys.stdout = sys.stderr
    todo, lock = queue.Queue(), threading.Lock()
    for i, v in enumerate(q["with"]): todo.put((i, v))
    def work(n):
        if n: _me.name = f"{ME}-{n}"
        while True:
            try: i, v = todo.get_nowait()
            except queue.Empty: return
            r = json.dumps({"i": i, **one(q["code"], q["file"], v)}, default=str)
            with lock: print(r, file=out, flush=True)
    ts = [threading.Thread(target=work, args=(n,)) for n in range(min(4, len(q["with"])))]
    for t in ts: t.start()
    for t in ts: t.join()
