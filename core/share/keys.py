"""Makes keys.txt: what each key types on the keyboards one can choose, from the system's own tables. Run where libxkbcommon is: python3 keys.py > keys.txt"""
import ctypes as C, unicodedata as U
x = C.CDLL("libxkbcommon.so.0")
for f in ("xkb_context_new", "xkb_keymap_new_from_names", "xkb_state_new"): getattr(x, f).restype = C.c_void_p
class Names(C.Structure): _fields_ = [(n, C.c_char_p) for n in ("rules", "model", "layout", "variant", "options")]
ctx = C.c_void_p(x.xkb_context_new(0))
KEYS = [*range(2, 14), *range(16, 28), *range(30, 42), *range(43, 54), 86]
DEAD = dict(grave=0x300, acute=0x301, circumflex=0x302, tilde=0x303, perispomeni=0x303, macron=0x304, breve=0x306, abovedot=0x307, diaeresis=0x308, abovering=0x30a, doubleacute=0x30b, caron=0x30c, cedilla=0x327, ogonek=0x328, belowcomma=0x326)
# id, what its people call it, country
ALL = """us English (US)|US
gb English (UK)|GB
us:intl English (US, international)|US
us:dvorak English (Dvorak)|US
us:colemak English (Colemak)|US
ie English (Ireland)|IE
be Belgisch / Belge|BE
cz Čeština|CZ
dk Dansk|DK
de Deutsch|DE
ch Deutsch (Schweiz)|CH
ee Eesti|EE
es Español|ES
latam Español (Latinoamérica)|MX
fr Français|FR
ca Français (Canada)|CA
ch:fr Français (Suisse)|CH
hr Hrvatski|HR
is Íslenska|IS
it Italiano|IT
lv Latviešu|LV
lt Lietuvių|LT
hu Magyar|HU
nl Nederlands|NL
no Norsk|NO
pl Polski|PL
br Português (Brasil)|BR
pt Português (Portugal)|PT
ro Română|RO
sk Slovenčina|SK
si Slovenščina|SI
fi Suomi|FI
se Svenska|SE
tr Türkçe|TR""".splitlines()
seen = set()
for l in ALL:
    (i, rest) = l.split(" ", 1); name, cc = rest.split("|"); lay, _, var = i.partition(":")
    m = C.c_void_p(x.xkb_keymap_new_from_names(ctx, C.byref(Names(b"evdev", b"pc105", lay.encode(), var.encode(), b"")), 0)); assert m, i
    rows = []
    for mods in (0, 1, 128, 129):
        st = C.c_void_p(x.xkb_state_new(m)); x.xkb_state_update_mask(st, mods, 0, 0, 0, 0, 0); r = ""
        for k in KEYS:
            s = x.xkb_state_key_get_one_sym(st, k + 8); b = C.create_string_buffer(64); x.xkb_keysym_get_name(s, b, 64); n = b.value.decode()
            c = chr(DEAD[n[5:]]) if n.startswith("dead_") and n[5:] in DEAD else chr(x.xkb_keysym_to_utf32(s) or 0x2400)
            if ord(c) < 32: c = "\u2400"
            if ord(c) in DEAD.values(): seen.add(c)
            r += c
        rows.append(r)
    if sum(a != b for a, b in zip(rows[0], rows[2])) < 2: rows[2] = rows[3] = "\u2400" * len(KEYS)
    print(i, name, cc, *rows, sep="\t")
print("+", "".join(d + a + U.normalize("NFC", a + d) for d in sorted(seen) for a in "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ" if len(U.normalize("NFC", a + d)) == 1), sep="\t")
