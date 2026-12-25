#!/usr/bin/env python3
"""Talk to a running VM. ask.py PORT ready SECONDS | run COMMAND | dev (build the sources in the VM, install, restart its desktop)"""
import functools, http.server, io, json, os, socket, sys, tarfile, threading, time

HERE = os.path.dirname(os.path.abspath(__file__))
port, what, *rest = sys.argv[1:]


def ask(timeout=600, **q):
    with socket.create_connection(("127.0.0.1", int(port)), timeout) as s:
        s.settimeout(timeout); s.sendall((json.dumps(q) + "\n").encode()); return json.loads(s.makefile().readline())


def ready(secs):
    end = time.time() + secs
    while time.time() < end:
        # What is asked before the guest has a network is lost, so do not wait long for it.
        try: return ask(.02, cmd="stats")
        except (OSError, ValueError): time.sleep(.002)
    sys.exit(1)


def sh(command):
    r = ask(cmd="run", command=command); print(r["out"] + r["err"], end="", flush=True); return r["code"]


INSTALL = r"""cd ~/.src/core && exec 2>&1 &&
{ cargo test --release -q 2>&1 | grep -E '^(error|warning)|-->|panicked|test result|^ *[0-9]* *[|=]' | head -80; cargo build --release -q 2>/dev/null; } &&
cp target/release/dual /tmp/dual.new && strip /tmp/dual.new && sudo sh -c '
chown -R root: ../rootfs && chmod 755 ../rootfs/usr/bin/app ../rootfs/etc/dual/wifi && chmod 440 ../rootfs/etc/sudoers.d/dual && cp -a ../rootfs/. /
cp share/*.png share/reactor.loop /usr/share/dual/ && cp -r share/walls /usr/share/dual/
cp policy/dual.json /etc/chromium/policies/managed/ && cp policy/*.override /usr/share/glib-2.0/schemas/ && /usr/lib/*/glib-2.0/glib-compile-schemas /usr/share/glib-2.0/schemas
cp -r home/. /etc/skel/ && mv /tmp/dual.new /usr/bin/dual && chown root: /usr/bin/dual && sync' && cp -r home/. ~/ && echo installed"""


def dev():
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w:gz", compresslevel=1) as t:
        for d in ("core", "rootfs"): t.add(os.path.join(HERE, "..", d), d, filter=lambda f: None if "__pycache__" in f.name or f.name == "core/target" else f)
    data = buf.getvalue()
    class Serve(http.server.BaseHTTPRequestHandler):
        def do_GET(self): self.send_response(200); self.end_headers(); self.wfile.write(data)
        def log_message(self, *a): pass
    web = http.server.HTTPServer(("127.0.0.1", 0), Serve); threading.Thread(target=web.serve_forever, daemon=True).start()
    if sh(f"mkdir -p ~/.src && cd ~/.src && sudo rm -rf core/src rootfs && curl -s http://10.0.2.2:{web.server_port}/ | tar xz") or sh(INSTALL): sys.exit("not installed")
    ask(cmd="run", command="(sleep .2; pkill -x dual) >/dev/null 2>&1 &"); time.sleep(1); ready(20)


if __name__ == "__main__": {"ready": lambda: ready(float(rest[0])), "run": lambda: sys.exit(sh(rest[0])), "dev": dev}[what]()
