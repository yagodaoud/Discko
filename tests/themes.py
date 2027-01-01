#!/usr/bin/env python3
"""Broken and malicious themes: each one has to be refused with a message, without hanging the app.
Usage: python3 tests/themes.py build/Discko.app/Contents/MacOS/Discko"""
import copy, json, os, shutil, struct, subprocess, sys, tempfile, time, zipfile, zlib

app = sys.argv[1]; root = tempfile.mkdtemp(prefix="discko-themes-"); bad = 0
def run(*a, env=None): return subprocess.run([app, *a], capture_output=True, text=True, timeout=60, env={**os.environ, **(env or {})})
base = os.path.join(root, "base"); run("--theme-export", "noite", base)
good = json.load(open(os.path.join(base, "theme.json"))); pics = {f: open(os.path.join(base, f), "rb").read() for f in ("wide.webp", "tall.webp")}

def png(w, h, rows=None, frames=0):
    def chunk(t, d): return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    raw = b"".join(b"\0" + b"\x40\x40\x40" * w for _ in range(h)) if rows is None else rows
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")
def gif(n): # n frames of 640 by 480
    return b"GIF89a" + struct.pack("<HHBBB", 640, 480, 0x80, 0, 0) + b"\0\0\0\xff\xff\xff" + (b"\x21\xf9\x04\0\x0a\0\0\0" + b"\x2c" + struct.pack("<HHHHB", 0, 0, 640, 480, 0) + b"\x02\x02\x44\x01\0") * n + b"\x3b"

def check(name, path, ok=False):
    global bad; t = time.time()
    try: r = run("--theme-check", path)
    except subprocess.TimeoutExpired: print("HUNG    ", name); bad += 1; return
    out = r.stdout.strip().replace(path, "…"); right = r.returncode == (0 if ok else 1) and out.startswith("ok" if ok else "error") and time.time() - t < 10
    if not right: bad += 1
    print("right   " if right else "WRONG   ", f"{name}: {out[:210] or r.stderr[-200:]} ({r.returncode})")

n = 0
def fresh():
    global n; n += 1; d = os.path.join(root, f"p{n}"); shutil.copytree(base, d); return d
def folder(name, change=None, raw=None, files=None, ok=False):
    d = fresh(); j = copy.deepcopy(good)
    if change: change(j)
    open(os.path.join(d, "theme.json"), "w").write(raw if raw is not None else json.dumps(j))
    for f, b in (files or {}).items():
        p = os.path.join(d, f)
        if b is None: os.remove(p)
        else: open(p, "wb").write(b)
    check(name, d, ok)
def put(*path_value):
    *path, v = path_value
    def f(j):
        for k in path[:-1]: j = j[k]
        if v is KeyError: del j[path[-1]]
        else: j[path[-1]] = v
    return f
def pack(name, build, ok=False, after=None):
    global n; n += 1; p = os.path.join(root, f"z{n}.disckotheme")
    with zipfile.ZipFile(p, "w", zipfile.ZIP_DEFLATED) as z: build(z)
    if after: b = after(open(p, "rb").read()); open(p, "wb").write(b)
    check(name, p, ok)
def whole(z, skip=()):
    for f, b in {"theme.json": json.dumps(good).encode(), **pics}.items():
        if f not in skip: z.writestr(f, b)

folder("good theme", ok=True); pack("good package", whole, ok=True)
folder("unknown fields", lambda j: j.update(future={"x": [1]}, script="rm -rf /"), ok=True)
# manifest
folder("broken JSON", raw='{"format": '); folder("empty JSON", raw=""); folder("JSON is a list", raw="[]"); folder("nested too deep", raw="[" * 100000)
folder("giant manifest", raw=" " * (2 << 20) + "{}"); folder("another format", put("format", "zip")); folder("newer version", put("version", 2)); folder("odd version", put("version", "1")); folder("no version", put("version", KeyError))
for v in ["../../x", "/tmp/x", "a", "A B", "x" * 65, "", 7, ".new-1", "theme\n"]: folder(f"id {str(v)[:12]!r}", put("id", v))
folder("giant name", put("name", "a" * 5000)); folder("no name", put("name", KeyError)); folder("name made of control characters", put("name", "\u202e\u0007\n"))
folder("link javascript", put("author", {"name": "x", "link": "javascript:alert(1)"})); folder("link file", put("author", {"name": "x", "link": "file:///etc/passwd"})); folder("author is text", put("author", "x"))
folder("no photos", lambda j: (j.pop("wide"), j.pop("tall"))); folder("odd color", put("colors", {"light": "red"})); folder("strange weather", put("weather", "snow"))
# numbers
folder("NaN", raw=json.dumps(good).replace("970,", "NaN,", 1)); folder("1e999", raw=json.dumps(good).replace("970,", "1e999,", 1)); folder("number is a boolean", put("wide", "record", "width", True)); folder("number is text", put("wide", "record", "width", "299"))
folder("zero record", put("wide", "record", "width", 0)); folder("huge record", put("wide", "record", "width", 90000)); folder("perspective 5", put("wide", "record", "perspective", 5)); folder("record outside", put("wide", "record", "center", [99999, 0])); folder("no record", put("wide", "record", KeyError)); folder("no cover", put("wide", "cover", KeyError))
folder("cover with 3 corners", lambda j: j["wide"]["cover"]["corners"].pop()); folder("crossed cover", lambda j: j["wide"]["cover"]["corners"].reverse()); folder("single-point cover", put("wide", "cover", "corners", [[900, 900]] * 4))
folder("endless shelf", lambda j: j["wide"]["shelf"].update(covers=j["wide"]["shelf"]["covers"] * 50)); folder("endless outline", put("wide", "front", {"paths": [[[1, 1]] * 5000]})); folder("odd cutout", put("wide", "cover", "cut", [["X", 1, 2]]))
folder("zero size", put("wide", "size", [0, 0])); folder("wrong size", put("wide", "size", [1000, 1000])); folder("tiny lyrics", put("wide", "lyrics", [10, 10, 1, 1])); folder("distant arm", put("wide", "arm", {"base": [10, 10]}))
# image names
for v in ["../base/wide.webp", "/etc/passwd", "https://example.com/a.jpg", "file:///etc/passwd", "sub/wide.webp", "..\\wide.webp", "wide.svg", "wide.webp\0.png", "con.png", "theme.json", ".wide.png"]: folder(f"image {v!r}", put("wide", "image", v))
# images
folder("missing image", files={"wide.webp": None}); folder("image is text", files={"wide.webp": b"#!/bin/sh\necho hi\n"}); folder("empty image", files={"wide.webp": b""}); folder("truncated image", files={"wide.webp": pics["wide.webp"][:40000]})
folder("disguised SVG", files={"wide.webp": b'<svg xmlns="http://www.w3.org/2000/svg" width="2720" height="1530"><image href="https://example.com/x"/></svg>'}); folder("disguised PDF", files={"wide.webp": b"%PDF-1.4\n%%EOF"}); folder("animated GIF", files={"wide.webp": gif(3)})
folder("60000 by 60000 PNG", files={"wide.webp": png(60000, 60000, b"\0")}); folder("8000 by 8000 PNG", files={"wide.webp": png(8000, 8000, b"\0")}); folder("32 by 18 PNG", files={"wide.webp": png(32, 18)}); folder("PNG with no pixels", files={"wide.webp": png(1600, 900, b"\0")}); folder("25 MB file", files={"wide.webp": pics["wide.webp"] + b"\0" * (25 << 20)})
folder("opaque mask", lambda j: j["wide"].update(front={"mask": "m.png"}), files={"m.png": png(1600, 900)})
# links and strange files
d = fresh(); os.remove(d + "/wide.webp"); os.symlink("/etc/passwd", d + "/wide.webp"); check("link to the outside", d)
d = fresh(); os.remove(d + "/theme.json"); os.symlink(base + "/theme.json", d + "/theme.json"); check("manifest is a link", d)
d = fresh(); os.remove(d + "/wide.webp"); os.mkfifo(d + "/wide.webp"); check("image is a pipe", d)
d = fresh(); os.remove(d + "/wide.webp"); os.mkdir(d + "/wide.webp"); check("image is a folder", d)
check("does not exist", root + "/nothing"); check("empty folder", tempfile.mkdtemp(dir=root))
# zips
for f in ["../outside.txt", "/tmp/outside.txt", "a/../../outside.txt", "..\\outside.txt", "C:\\outside.txt"]: pack(f"zip with {f!r}", lambda z: (whole(z), z.writestr(f, "x")))
def link(z): whole(z, ["wide.webp"]); i = zipfile.ZipInfo("wide.webp"); i.create_system = 3; i.external_attr = 0o120777 << 16; z.writestr(i, "/etc/passwd")
pack("zip with a link", link); pack("zip bomb", lambda z: (whole(z, ["wide.webp"]), z.writestr("wide.webp", b"\0" * (300 << 20)))); pack("zip with 5000 files", lambda z: (whole(z), [z.writestr(f"a{i}.txt", "") for i in range(5000)]))
def twice(z):
    import warnings; warnings.simplefilter("ignore"); whole(z); z.writestr("theme.json", "{}")
pack("two theme.json", twice); pack("zip without a manifest", lambda z: whole(z, ["theme.json"])); pack("truncated zip", whole, after=lambda b: b[:len(b) // 2]); pack("zip with swapped bytes", whole, after=lambda b: b[:5000] + bytes(200) + b[5200:])
def lie(b): # the index says the image is small, and it isn't
    b = bytearray(b); i = b.rfind(b"PK\x01\x02"); b[i + 24:i + 28] = struct.pack("<I", 100); return bytes(b)
def lock(b):
    b = bytearray(b); i = 0
    while (i := b.find(b"PK\x01\x02", i)) >= 0: b[i + 8] |= 1; i += 4
    return bytes(b)
pack("zip that lies about the size", whole, after=lie); pack("zip with a password", whole, after=lock)
for name, b in [("empty file", b""), ("text file", b"hi" * 100), ("just the end of a zip", b"PK\x05\x06" + b"\xff" * 18), ("41 MB of nothing", b"\0" * (41 << 20))]:
    p = os.path.join(root, "x.disckotheme"); open(p, "wb").write(b); check(name, p)
# installing: only what theme.json mentions goes in, and nothing leaves the themes folder
home = os.path.join(root, "home"); d = fresh(); open(d + "/virus.command", "w").write("hi"); r = run("--theme-install", d, env={"DISCKO_THEMES": home})
seen = sorted(os.path.relpath(os.path.join(a, f), home) for a, _, l in os.walk(home) for f in l); right = r.returncode == 0 and seen == [f"discko-noite/{f}" for f in ("tall.webp", "theme.json", "wide.webp")]
p = os.path.join(root, "back.disckotheme"); run("--theme-pack", home + "/discko-noite", p); again = run("--theme-install", p, env={"DISCKO_THEMES": home}); right = right and again.returncode == 0 and os.listdir(home) == ["discko-noite"]
print("right   " if right else "WRONG   ", "install from the folder, package and install from the package:", seen); bad += not right
# random bytes: it may refuse or accept, but it can't go down
import random; random.seed(7); src = os.path.join(root, "z.disckotheme"); run("--theme-export", "chuva", src); ok = open(src, "rb").read(); fell = 0; many = []
for i in range(200):
    b = bytearray(ok)
    for _ in range(random.randint(1, 12)): b[random.choice([random.randrange(len(b)), random.randrange(max(0, len(b) - 400), len(b)), random.randrange(6000)])] = random.randrange(256)
    p = os.path.join(root, f"r{i}.disckotheme"); open(p, "wb").write(b); many.append(p)
r = run("--theme-check", *many); lines = len(r.stdout.strip().splitlines())
print("right   " if r.returncode in (0, 1) and lines == 200 else "WRONG   ", f"200 packages with random bytes: {lines} answers, {r.stdout.count('ok  ')} accepted"); bad += not (r.returncode in (0, 1) and lines == 200)
shutil.rmtree(root); print(f"\n{bad} problems"); sys.exit(bad > 0)
