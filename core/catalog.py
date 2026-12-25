"""catalog.py RELEASE ARCH ICONS: the store's catalogue, cut down to what the launcher searches: package, desktop id, name, summary, icon, keywords.
The icons go to ICONS."""
import gzip, io, sys, tarfile, urllib.request, yaml
rel, arch, icons = sys.argv[1:]
url = ("http://archive.ubuntu.com/ubuntu" if arch == "amd64" else "http://ports.ubuntu.com/ubuntu-ports") + f"/dists/{rel}"
get = lambda p: urllib.request.urlopen(f"{url}/{p}", timeout=60).read()
# Ubuntu has these only as snaps; the packages come from xtradeb.
seen = {"org.mozilla.firefox.desktop": "\t".join(("firefox", "firefox.desktop", "Firefox", "Fast, private and safe web browser", "firefox_firefox.png", "web browser internet WebBrowser Network")),
    "org.freecad.FreeCAD.desktop": "\t".join(("freecad", "org.freecad.FreeCAD.desktop", "FreeCAD", "Feature based parametric modeler", "freecad_org.freecad.FreeCAD.png", "cad 3d design engineering Graphics Science"))}
gone = {"firefox", "thunderbird", "chromium-browser", "chromium", "snapd"}
line = lambda t: " ".join(str(t or "").split())
for part in ("main", "restricted", "universe", "multiverse"):
    for c in yaml.load_all(gzip.decompress(get(f"{part}/dep11/Components-{arch}.yml.gz")), yaml.CSafeLoader):
        if c.get("Type") not in ("desktop-application", "desktop-app") or c.get("Package") in gone: continue
        name, pkg = line(c.get("Name", {}).get("C")), c.get("Package")
        if not pkg or not name: continue
        did = next(iter(c.get("Launchable", {}).get("desktop-id", [])), c["ID"])
        icon = next((i["name"] for i in c.get("Icon", {}).get("cached", []) if i.get("width") == 64), "")
        words = c.get("Keywords", {}).get("C", []) + c.get("Categories", [])
        seen[did] = "\t".join((pkg, did, name, line(c.get("Summary", {}).get("C")), icon, line(" ".join(map(str, words)))))
    with tarfile.open(fileobj=io.BytesIO(get(f"{part}/dep11/icons-64x64.tar.gz"))) as t: t.extractall(icons, filter="data")
print("\n".join(sorted(seen.values(), key=lambda l: l.split("\t")[2].lower())))
print(len(seen), "apps", file=sys.stderr)
