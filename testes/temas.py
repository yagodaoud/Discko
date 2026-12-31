#!/usr/bin/env python3
"""Temas quebrados e maliciosos: cada um precisa ser recusado com uma mensagem, sem travar o app.
Uso: python3 testes/temas.py build/Discko.app/Contents/MacOS/Discko"""
import copy, json, os, shutil, struct, subprocess, sys, tempfile, time, zipfile, zlib

app = sys.argv[1]; root = tempfile.mkdtemp(prefix="discko-temas-"); bad = 0
def run(*a, env=None): return subprocess.run([app, *a], capture_output=True, text=True, timeout=60, env={**os.environ, **(env or {})})
base = os.path.join(root, "base"); run("--theme-export", "noite", base)
good = json.load(open(os.path.join(base, "theme.json"))); pics = {f: open(os.path.join(base, f), "rb").read() for f in ("wide.webp", "tall.webp")}

def png(w, h, rows=None, frames=0):
    def chunk(t, d): return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    raw = b"".join(b"\0" + b"\x40\x40\x40" * w for _ in range(h)) if rows is None else rows
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")
def gif(n): # n quadros de 640 por 480
    return b"GIF89a" + struct.pack("<HHBBB", 640, 480, 0x80, 0, 0) + b"\0\0\0\xff\xff\xff" + (b"\x21\xf9\x04\0\x0a\0\0\0" + b"\x2c" + struct.pack("<HHHHB", 0, 0, 640, 480, 0) + b"\x02\x02\x44\x01\0") * n + b"\x3b"

def check(name, path, ok=False):
    global bad; t = time.time()
    try: r = run("--theme-check", path)
    except subprocess.TimeoutExpired: print("TRAVOU  ", name); bad += 1; return
    out = r.stdout.strip().replace(path, "…"); right = r.returncode == (0 if ok else 1) and out.startswith("ok" if ok else "erro") and time.time() - t < 10
    if not right: bad += 1
    print("certo   " if right else "ERRADO  ", f"{name}: {out[:210] or r.stderr[-200:]} ({r.returncode})")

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

folder("tema bom", ok=True); pack("pacote bom", whole, ok=True)
folder("campos desconhecidos", lambda j: j.update(future={"x": [1]}, script="rm -rf /"), ok=True)
# manifesto
folder("JSON quebrado", raw='{"format": '); folder("JSON vazio", raw=""); folder("JSON é lista", raw="[]"); folder("aninhado demais", raw="[" * 100000)
folder("manifesto gigante", raw=" " * (2 << 20) + "{}"); folder("outro formato", put("format", "zip")); folder("versão nova", put("version", 2)); folder("versão torta", put("version", "1")); folder("sem versão", put("version", KeyError))
for v in ["../../x", "/tmp/x", "a", "A B", "x" * 65, "", 7, ".novo-1", "tema\n"]: folder(f"id {str(v)[:12]!r}", put("id", v))
folder("nome gigante", put("name", "a" * 5000)); folder("sem nome", put("name", KeyError)); folder("nome só de controles", put("name", "\u202e\u0007\n"))
folder("link javascript", put("author", {"name": "x", "link": "javascript:alert(1)"})); folder("link file", put("author", {"name": "x", "link": "file:///etc/passwd"})); folder("autor texto", put("author", "x"))
folder("sem fotos", lambda j: (j.pop("wide"), j.pop("tall"))); folder("cor torta", put("colors", {"light": "red"})); folder("clima estranho", put("weather", "snow"))
# números
folder("NaN", raw=json.dumps(good).replace("970,", "NaN,", 1)); folder("1e999", raw=json.dumps(good).replace("970,", "1e999,", 1)); folder("número é booleano", put("wide", "record", "width", True)); folder("número é texto", put("wide", "record", "width", "299"))
folder("disco zero", put("wide", "record", "width", 0)); folder("disco enorme", put("wide", "record", "width", 90000)); folder("perspectiva 5", put("wide", "record", "perspective", 5)); folder("disco fora", put("wide", "record", "center", [99999, 0])); folder("sem disco", put("wide", "record", KeyError)); folder("sem capa", put("wide", "cover", KeyError))
folder("capa com 3 cantos", lambda j: j["wide"]["cover"]["corners"].pop()); folder("capa cruzada", lambda j: j["wide"]["cover"]["corners"].reverse()); folder("capa de um ponto", put("wide", "cover", "corners", [[900, 900]] * 4))
folder("prateleira sem fim", lambda j: j["wide"]["shelf"].update(covers=j["wide"]["shelf"]["covers"] * 50)); folder("contorno sem fim", put("wide", "front", {"paths": [[[1, 1]] * 5000]})); folder("recorte torto", put("wide", "cover", "cut", [["X", 1, 2]]))
folder("tamanho zero", put("wide", "size", [0, 0])); folder("tamanho errado", put("wide", "size", [1000, 1000])); folder("letra minúscula", put("wide", "lyrics", [10, 10, 1, 1])); folder("braço longe", put("wide", "arm", {"base": [10, 10]}))
# nomes de imagem
for v in ["../base/wide.webp", "/etc/passwd", "https://example.com/a.jpg", "file:///etc/passwd", "sub/wide.webp", "..\\wide.webp", "wide.svg", "wide.webp\0.png", "con.png", "theme.json", ".wide.png"]: folder(f"imagem {v!r}", put("wide", "image", v))
# imagens
folder("falta a imagem", files={"wide.webp": None}); folder("imagem é texto", files={"wide.webp": b"#!/bin/sh\necho oi\n"}); folder("imagem vazia", files={"wide.webp": b""}); folder("imagem cortada", files={"wide.webp": pics["wide.webp"][:40000]})
folder("SVG disfarçado", files={"wide.webp": b'<svg xmlns="http://www.w3.org/2000/svg" width="2720" height="1530"><image href="https://example.com/x"/></svg>'}); folder("PDF disfarçado", files={"wide.webp": b"%PDF-1.4\n%%EOF"}); folder("GIF animado", files={"wide.webp": gif(3)})
folder("PNG de 60000 por 60000", files={"wide.webp": png(60000, 60000, b"\0")}); folder("PNG de 8000 por 8000", files={"wide.webp": png(8000, 8000, b"\0")}); folder("PNG de 32 por 18", files={"wide.webp": png(32, 18)}); folder("PNG sem pontos", files={"wide.webp": png(1600, 900, b"\0")}); folder("arquivo de 25 MB", files={"wide.webp": pics["wide.webp"] + b"\0" * (25 << 20)})
folder("máscara opaca", lambda j: j["wide"].update(front={"mask": "m.png"}), files={"m.png": png(1600, 900)})
# atalhos e arquivos estranhos
d = fresh(); os.remove(d + "/wide.webp"); os.symlink("/etc/passwd", d + "/wide.webp"); check("atalho para fora", d)
d = fresh(); os.remove(d + "/theme.json"); os.symlink(base + "/theme.json", d + "/theme.json"); check("manifesto é atalho", d)
d = fresh(); os.remove(d + "/wide.webp"); os.mkfifo(d + "/wide.webp"); check("imagem é um cano", d)
d = fresh(); os.remove(d + "/wide.webp"); os.mkdir(d + "/wide.webp"); check("imagem é uma pasta", d)
check("não existe", root + "/nada"); check("pasta vazia", tempfile.mkdtemp(dir=root))
# zips
for f in ["../fora.txt", "/tmp/fora.txt", "a/../../fora.txt", "..\\fora.txt", "C:\\fora.txt"]: pack(f"zip com {f!r}", lambda z: (whole(z), z.writestr(f, "x")))
def link(z): whole(z, ["wide.webp"]); i = zipfile.ZipInfo("wide.webp"); i.create_system = 3; i.external_attr = 0o120777 << 16; z.writestr(i, "/etc/passwd")
pack("zip com atalho", link); pack("zip bomba", lambda z: (whole(z, ["wide.webp"]), z.writestr("wide.webp", b"\0" * (300 << 20)))); pack("zip com 5000 arquivos", lambda z: (whole(z), [z.writestr(f"a{i}.txt", "") for i in range(5000)]))
def twice(z):
    import warnings; warnings.simplefilter("ignore"); whole(z); z.writestr("theme.json", "{}")
pack("dois theme.json", twice); pack("zip sem manifesto", lambda z: whole(z, ["theme.json"])); pack("zip cortado", whole, after=lambda b: b[:len(b) // 2]); pack("zip com bytes trocados", whole, after=lambda b: b[:5000] + bytes(200) + b[5200:])
def lie(b): # o índice diz que a imagem é pequena, e ela não é
    b = bytearray(b); i = b.rfind(b"PK\x01\x02"); b[i + 24:i + 28] = struct.pack("<I", 100); return bytes(b)
def lock(b):
    b = bytearray(b); i = 0
    while (i := b.find(b"PK\x01\x02", i)) >= 0: b[i + 8] |= 1; i += 4
    return bytes(b)
pack("zip que mente o tamanho", whole, after=lie); pack("zip com senha", whole, after=lock)
for name, b in [("arquivo vazio", b""), ("arquivo de texto", b"oi" * 100), ("só o fim do zip", b"PK\x05\x06" + b"\xff" * 18), ("41 MB de nada", b"\0" * (41 << 20))]:
    p = os.path.join(root, "x.disckotheme"); open(p, "wb").write(b); check(name, p)
# instalar: só entra o que o theme.json cita, e nada sai da pasta de temas
home = os.path.join(root, "casa"); d = fresh(); open(d + "/virus.command", "w").write("oi"); r = run("--theme-install", d, env={"DISCKO_TEMAS": home})
seen = sorted(os.path.relpath(os.path.join(a, f), home) for a, _, l in os.walk(home) for f in l); right = r.returncode == 0 and seen == [f"discko-noite/{f}" for f in ("tall.webp", "theme.json", "wide.webp")]
p = os.path.join(root, "volta.disckotheme"); run("--theme-pack", home + "/discko-noite", p); again = run("--theme-install", p, env={"DISCKO_TEMAS": home}); right = right and again.returncode == 0 and os.listdir(home) == ["discko-noite"]
print("certo   " if right else "ERRADO  ", "instalar da pasta, empacotar e instalar do pacote:", seen); bad += not right
# bytes ao acaso: pode recusar ou aceitar, mas não pode cair
import random; random.seed(7); src = os.path.join(root, "z.disckotheme"); run("--theme-export", "chuva", src); ok = open(src, "rb").read(); fell = 0; many = []
for i in range(200):
    b = bytearray(ok)
    for _ in range(random.randint(1, 12)): b[random.choice([random.randrange(len(b)), random.randrange(max(0, len(b) - 400), len(b)), random.randrange(6000)])] = random.randrange(256)
    p = os.path.join(root, f"r{i}.disckotheme"); open(p, "wb").write(b); many.append(p)
r = run("--theme-check", *many); lines = len(r.stdout.strip().splitlines())
print("certo   " if r.returncode in (0, 1) and lines == 200 else "ERRADO  ", f"200 pacotes com bytes ao acaso: {lines} respostas, {r.stdout.count('ok  ')} aceitos"); bad += not (r.returncode in (0, 1) and lines == 200)
shutil.rmtree(root); print(f"\n{bad} problemas"); sys.exit(bad > 0)
