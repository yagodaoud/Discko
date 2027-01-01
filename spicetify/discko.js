// NAME: Discko
// AUTHOR: yagodaoud
// DESCRIPTION: A cozy turntable room inside Spotify. https://github.com/yagodaoud/Discko
//
// How it stays light: nothing exists until the room is opened, and closing it removes everything. Static covers, the
// disc, the spindle, the lamp glow and the snow window frame are baked into images (not live GPU canvas layers or CSS
// masks). Animations step on an exact integer divisor of the display refresh rate and stay aligned. The tonearm canvas
// redraws only when it moves visibly, lyrics stop updating when off or hidden, and hidden Spotify videos are paused.
(async function discko() {
  "use strict";
  while (!(window.Spicetify?.Player?.addEventListener && Spicetify.Platform && Spicetify.LocalStorage && (Spicetify.Playbar?.Button || Spicetify.Topbar?.Button) && document.body)) await new Promise((r) => setTimeout(r, 300));
  if (window.disckoLoaded) return;
  window.disckoLoaded = true;

  const PHOTOS = window.disckoPhotos || "https://cdn.jsdelivr.net/gh/yagodaoud/Discko@1.1.0/nativo/img/";
  const pt = /^pt/i.test(Spicetify.Locale?.getLocale?.() || navigator.language);
  const say = pt
    ? { open: "Abrir o Discko", close: "Fechar", full: "Tela cheia", room: "Sala", lyrics: "Letra na parede", back: "Anterior", play: "Tocar ou pausar", next: "Próxima", empty: "Escolha um disco", hint: "Dê o play numa música e ela toca aqui", rooms: { auto: "Automático", manha: "Manhã", dourada: "Hora dourada", noite: "Noite", chuva: "Chuva", neve: "Neve", cidade: "Cidade" } }
    : { open: "Open Discko", close: "Close", full: "Full screen", room: "Room", lyrics: "Lyrics on the wall", back: "Previous", play: "Play or pause", next: "Next", empty: "Pick a record", hint: "Play a song and it spins here", rooms: { auto: "Automatic", manha: "Morning", dourada: "Golden hour", noite: "Night", chuva: "Rain", neve: "Snow", cidade: "City" } };

  // ---------- rooms and cameras (pixels of the original photo) ----------
  // shade: what darkens the arm and the label. air: what falls or floats.
  const ROOMS = {
    manha: { day: true, air: "leaves" },
    dourada: { day: true, air: "dust", shade: [[60, 24, 4], 0.14] },
    noite: { shade: [[30, 14, 4], 0.36] },
    chuva: { air: "drops", shade: [[8, 16, 24], 0.34] },
    neve: { air: "snow", pane: true, shade: [[12, 14, 22], 0.3] },
    cidade: { pane: true, shade: [[12, 9, 14], 0.36] },
  };
  const SWATCH = { auto: ["#f3dfb8", "#4a2c1a"], manha: ["#fff3da", "#d9b98a"], dourada: ["#ffc98a", "#b9693c"], noite: ["#ffb060", "#3a2015"], chuva: ["#9fb6c4", "#263640"], neve: ["#e6eef6", "#5f7690"], cidade: ["#f0b56a", "#141a2c"] };
  const WIDE = {
    w: 2720, h: 1530, cx: 970, cy: 1134, a: 299.3, b: 90, d: -38.5, k: 0.099, e: 285, k2: 0.031, hole: [1327, 1070], lamp: [410, 900], pin: [962.2, 1112, 977.9, 1134.7],
    sleeve: [1502, 617, 2099.5, 616.5, 2106.5, 1219, 1504, 1220],
    shelf: [[692.7, 145, 994.4, 144.5, 993.2, 427, 689.3, 427], [1037.6, 145, 1339, 145, 1339, 427, 1035.8, 427], [1381.6, 144.5, 1683.5, 144.5, 1685.6, 427, 1383.6, 427], [1728.1, 144.5, 2029.8, 144.5, 2034, 427, 1730.8, 427]],
    wall: [690, 548, 760, 400], verse: 46, name: "larga",
  };
  const TALL = {
    w: 1530, h: 2720, cx: 697, cy: 1917, a: 364.3, b: 127.4, d: -26, k: 0.136, e: 341, k2: 0.051, hole: [1117, 1832.5], lamp: [190, 1560], pin: [688.2, 1890.5, 706.5, 1918.5],
    sleeve: [753, 1216, 1441.5, 1215.5, 1445.5, 1911, 754, 1911],
    shelf: [[195.4, 564.5, 545.6, 563.5, 545, 893, 193.3, 893], [593, 564.5, 940.4, 563.5, 942.4, 893, 593, 893], [989.7, 563.5, 1338.4, 563.5, 1340.8, 893, 991.7, 893]],
    wall: [197, 955, 1140, 235], verse: 50, name: "alta", tall: true,
  };
  /** A point of the record plane (radius 1) at height h, in the photo. */
  const at = (c, x, z, h) => { const w = 1 - c.k * z - c.k2 * h; return [c.cx + (c.a * x + c.d * z) / w, c.cy + (c.b * z - c.e * h) / w]; };

  const H = 0.05, L = 1.25, REST = 1.15, START = 0.95, END = 0.45, TURN = 2400, TAU = Math.PI * 2;
  const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
  const loadImg = (src, cors) => new Promise((ok, no) => { const i = new Image(); if (cors) i.crossOrigin = "anonymous"; i.decoding = "async"; i.onload = () => i.decode().then(() => ok(i), () => ok(i)); i.onerror = no; i.src = src; });
  const image = (src) => (/^https?:/i.test(src) ? loadImg(src, true).catch(() => loadImg(src, false)) : loadImg(src, false));
  const el = (tag, cls, parent) => { const e = document.createElement(tag); if (cls) e.className = cls; parent?.append(e); return e; };
  const canvas = (w, h) => { const c = document.createElement("canvas"); c.width = Math.max(1, Math.round(w)); c.height = Math.max(1, Math.round(h)); return c; };
  /** The same picture as an <img>, cheaper to keep on screen. If anything fails the canvas itself is used. */
  async function bitmap(s, c) {
    let url;
    try {
      const blob = await new Promise((ok) => c.toBlob(ok)); if (!blob || S !== s) return c;
      url = URL.createObjectURL(blob); const im = el("img"); im.alt = ""; im.decoding = "async"; im.src = url; await im.decode();
      if (S !== s || !im.naturalWidth) throw 0;
      im.style.cssText = c.style.cssText; im.dataset.blob = url; s.urls.add(url); c.width = c.height = 0; return im;
    } catch { if (url) URL.revokeObjectURL(url); return c; }
  }
  const free = (s, nodes) => nodes.forEach((e) => { if (e.tagName === "CANVAS") e.width = e.height = 0; if (e.dataset?.blob) { URL.revokeObjectURL(e.dataset.blob); s.urls.delete(e.dataset.blob); } e.remove(); });
  const hull = (q) => { const x = q.filter((_, i) => !(i & 1)), y = q.filter((_, i) => i & 1); return [Math.min(...x), Math.min(...y), Math.max(...x), Math.max(...y)]; };
  const trace = (g, q) => { g.beginPath(); for (let i = 0; i < q.length; i += 2) g.lineTo(q[i], q[i + 1]); g.closePath(); };

  // ---------- what the person chose ----------
  const saved = (k, or) => { try { return JSON.parse(Spicetify.LocalStorage.get("discko:" + k)) ?? or; } catch { return or; } };
  const save = (k, v) => Spicetify.LocalStorage.set("discko:" + k, JSON.stringify(v));
  let room = saved("room", "auto"), lyricsOn = saved("lyrics", true), shelf = saved("shelf", []);
  if (!SWATCH[room]) room = "auto";
  if (!Array.isArray(shelf)) shelf = [];
  const photoNow = () => { if (room !== "auto") return room; const h = new Date().getHours(); return h >= 6 && h < 16 ? "manha" : h >= 16 && h < 18 ? "dourada" : "noite"; };

  // ---------- what is playing ----------
  const art = (u) => (!u ? null : u.startsWith("spotify:image:") ? "https://i.scdn.co/image/" + u.slice(14) : /^https:/.test(u) ? u : null);
  function track() {
    const i = Spicetify.Player.data?.item; if (!i) return null; const m = i.metadata || {};
    return { uri: i.uri, title: m.title || i.name || "", artist: i.artists?.map((a) => a.name).join(", ") || m.artist_name || "", album: m.album_title || i.album?.name || "", albumUri: m.album_uri || i.album?.uri || "", artistUri: m.artist_uri || i.artists?.[0]?.uri || "", art: art(m.image_xlarge_url || m.image_large_url || m.image_url || i.images?.[0]?.url), song: /^spotify:track:/.test(i.uri) };
  }
  /** The albums played before this one, kept on this computer. */
  function remember(t) {
    if (!t?.albumUri?.startsWith("spotify:album:") || !t.art) return;
    shelf = [{ uri: t.albumUri, title: t.album, artist: t.artist, art: t.art }, ...shelf.filter((s) => s.uri !== t.albumUri)].slice(0, 5); save("shelf", shelf);
  }

  // ---------- lyrics, from LRCLIB (never with the person's Spotify sign-in) ----------
  const known = new Map();
  function lyricsOf(t) {
    if (!t?.song) return Promise.resolve([]);
    if (!known.has(t.uri)) {
      const secs = Spicetify.Player.getDuration() / 1000, base = "https://lrclib.net/api/", q = { track_name: t.title.replace(/\s+[-(\[].*(remaster|feat\.|with |version|edit).*$/i, ""), artist_name: t.artist.split(", ")[0] };
      const ask = async (path, more) => { const r = await fetch(base + path + "?" + new URLSearchParams({ ...q, ...more })); if (r.status === 404) return null; if (!r.ok) throw new Error("lyrics " + r.status); return r.json(); };
      const job = (async () => {
        const rows = (await ask("search", {})) || [];
        const best = rows.filter((r) => r.syncedLyrics && Math.abs(r.duration - secs) < 3).sort((a, b) => Math.abs(a.duration - secs) - Math.abs(b.duration - secs))[0];
        return best ? verses(best.syncedLyrics) : [];
      })();
      job.catch(() => known.delete(t.uri)); known.set(t.uri, job); if (known.size > 30) known.delete(known.keys().next().value);
    }
    return known.get(t.uri).catch(() => []);
  }
  const verses = (lrc) => lrc.split("\n").flatMap((l) => { const times = [...l.matchAll(/\[(\d+):(\d+(?:\.\d+)?)\]/g)], text = l.replace(/\[[^\]]*\]/g, "").trim(); return times.map((m) => ({ at: (m[1] * 60 + +m[2]) * 1000, text })); }).sort((a, b) => a.at - b.at);

  // ---------- the arm: 3D points projected by the photo's camera ----------
  const hex = (v) => [v >> 16, (v >> 8) & 255, v & 255];
  const mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);
  const css = (c, a = 1) => `rgba(${c.map((v) => Math.round(clamp(v, 0, 255))).join()},${a})`;
  function armOf(c) {
    const w0 = 1 - c.k2 * H, dy = c.hole[1] - c.cy, z = (dy * w0 + c.e * H) / (c.b + dy * c.k), x = ((c.hole[0] - c.cx) * (w0 - c.k * z) - c.d * z) / c.a, reach = Math.hypot(x, z), dir = Math.atan2(-z, -x);
    const angle = (r) => dir - Math.acos((reach * reach + L * L - r * r) / (2 * reach * L));
    // everything the arm can touch, in the photo
    let box = [1e9, 1e9, -1e9, -1e9]; const add = (p, m) => { box = [Math.min(box[0], p[0] - m), Math.min(box[1], p[1] - m), Math.max(box[2], p[0] + m), Math.max(box[3], p[1] + m)]; };
    add(c.hole, 60); for (let i = 0; i <= 12; i++) { const t = angle(REST) + (angle(END) - angle(REST)) * i / 12; for (const h of [0, H + 0.12]) add(at(c, x + (L + 0.05) * Math.cos(t), z + (L + 0.05) * Math.sin(t), h), 45); }
    return { x, z, angle, box };
  }
  const STEEL = [[-90, 0x282421], [-45, 0x423a34], [-15, 0x786a5e], [8, 0x3e3834], [30, 0x5c5651], [52, 0xbeb6ad], [66, 0xfaf4ea], [80, 0xcec6bd], [110, 0x8e8780], [150, 0x544f4b], [270, 0x282421]];
  const steel = (deg) => { const d = deg > 270 ? deg - 360 : deg, i = Math.max(1, STEEL.findIndex((s) => s[0] >= d)); return mix(hex(STEEL[i - 1][1]), hex(STEEL[i][1]), clamp((d - STEEL[i - 1][0]) / (STEEL[i][0] - STEEL[i - 1][0]), 0, 1)); };

  function drawArm(s, angle, raised) {
    const { cam: v, arm, k, metal, soft } = s, g = metal.getContext("2d"), box = arm.box, [dark, much] = ROOMS[s.photo].shade || [[0, 0, 0], 0];
    const n = Math.sin(angle), c = Math.cos(angle), lift = raised * 0.075, t = v.a * 0.031;
    const P = (u, o, h) => at(v, arm.x + u * c + o * n, arm.z + u * n - o * c, h + lift * Math.max(0, u) / L), tone = (x) => css(mix(hex(x), dark, much));
    const reset = (x) => x.setTransform(k, 0, 0, k, -box[0] * k, -box[1] * k);
    const line = (x, pts, w, color, dy = 0, round = true) => { x.strokeStyle = color; x.lineWidth = w; x.lineCap = round ? "round" : "butt"; x.lineJoin = "round"; x.beginPath(); for (const p of pts) x.lineTo(p[0], p[1] + dy); x.stroke(); };
    const fill = (q, color) => { g.fillStyle = color; trace(g, q.flat()); g.fill(); };
    const path = Array.from({ length: 25 }, (_, i) => { const u = i / 24 * 1.04, q = Math.max(0, (u - 0.72) / 0.32); return [u, 0.085 * Math.min(1, u / 0.72) - 0.03 * q * q]; });
    g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, metal.width, metal.height);
    // shadow on the record: drawn at half resolution, then blurred once
    const b = soft.getContext("2d"), sx = soft.width / metal.width, sy = soft.height / metal.height;
    b.setTransform(1, 0, 0, 1, 0, 0); b.clearRect(0, 0, soft.width, soft.height); b.setTransform(k * sx, 0, 0, k * sy, -box[0] * k * sx, -box[1] * k * sy);
    const drop = (u, o) => { const p = P(u, o, 0); return [p[0] + 11 + 13 * raised, p[1] + 5 + 9 * raised + lift * v.e * u / L]; };
    line(b, path.map((p) => drop(...p)), t * 0.95, css(mix([0, 0, 0], dark, much))); line(b, [drop(1.06, 0.045), drop(L, 0)], t * 2, css(mix([0, 0, 0], dark, much)));
    g.globalAlpha = 0.6; g.filter = `blur(${(7 + 12 * raised) * k / 2}px)`; g.drawImage(soft, 0, 0, metal.width, metal.height); g.filter = "none"; g.globalAlpha = 1; reset(g);
    // turned pieces: the flange on the post, and the neck the arm grows from
    for (const prof of [[[-0.012, 0.043], [0.022, 0.043], [0.03, 0.038]], [[0.03, 0.027], [0.05, 0.027], [0.14, 0.0175]]]) {
      const N = 40, ring = (q) => Array.from({ length: N }, (_, i) => { const a = i / N * TAU; return P(q[0], q[0] * 0.118 + q[1] * Math.cos(a), H + q[1] * Math.sin(a)); });
      for (let j = 1; j < prof.length; j++) {
        const [p, q] = [prof[j - 1], prof[j]], A = ring(p), B = ring(q), dim = 1 - clamp((p[1] - q[1]) / Math.max(0.004, q[0] - p[0]) * 0.5, -0.1, 0.3); g.lineWidth = 0.8;
        for (let i = 0; i < N; i++) {
          const m = (i + 1) % N, u = [B[i][0] - A[i][0], B[i][1] - A[i][1]], w = [A[m][0] - A[i][0], A[m][1] - A[i][1]]; if (u[0] * w[1] - u[1] * w[0] <= 0) continue;
          const color = css(mix(steel((i + 0.5) / N * 360).map((x) => x * dim), dark, much)); fill([A[i], B[i], B[m], A[m]], color); g.strokeStyle = color; g.stroke();
        }
      }
      const face = ring(prof.at(-1)), [x0, y0, x1, y1] = hull(face.flat()), shine = g.createLinearGradient(x0, y0, x1, y1); shine.addColorStop(0, tone(0xb5ada3)); shine.addColorStop(1, tone(0x5a544e));
      fill(face, shine); line(g, [...face, face[0]], t * 0.09, tone(0xcdc5ba), 0, false);
    }
    const tube = path.filter((p) => p[0] > 0.12).map((p) => P(p[0], p[1], H));
    for (const [w, color, dy] of [[1, 0x24211f, 0], [0.8, 0x8d8780, -0.03], [0.42, 0xc9c2b8, -0.14], [0.13, 0xfff7ea, -0.24]]) line(g, tube, t * w, tone(color), t * w * dy);
    // head: a metal blade carrying the golden cartridge
    const a0 = path[24], dx = L + 0.035 - a0[0], dy = -0.012 - a0[1], len = Math.hypot(dx, dy), ux = dx / len, uy = dy / len;
    const slab = ([from, w0], [end, w1], low, high, lid, side, edge) => {
      const face = (z) => [[from, w0], [end, w1], [end, -w1], [from, -w0]].map(([l, w]) => P(a0[0] + ux * l - uy * w, a0[1] + uy * l + ux * w, z)), top = face(H + high), base = face(H + low);
      for (const [i, j] of [[0, 1], [1, 2], [2, 3], [3, 0]].sort((p, q) => top[p[0]][1] + top[p[1]][1] - top[q[0]][1] - top[q[1]][1])) { const sh = g.createLinearGradient(0, top[i][1], 0, Math.max(base[i][1], top[i][1] + 0.1)); sh.addColorStop(0, tone(side[0])); sh.addColorStop(1, tone(side[1])); fill([top[i], top[j], base[j], base[i]], sh); }
      const sh = g.createLinearGradient(...top[0], ...top[2]); sh.addColorStop(0, tone(lid[0])); sh.addColorStop(0.5, tone(lid[1])); sh.addColorStop(1, tone(lid[2])); fill(top, sh); line(g, top.slice(0, 3), t * 0.1, tone(edge), 0, false);
    };
    line(g, [P(L, 0, H - 0.012), P(L, 0, 0.002)], t * 0.2, tone(0xe8dfd0));
    slab([len * 0.42, 0.027], [len * 0.97, 0.027], -0.022, 0.006, [0xc49a4c, 0xa78240, 0x8a6a30], [0xb58c42, 0x4d3a1b], 0xe2c07d);
    slab([-0.012, 0.02], [len, 0.036], 0.006, 0.013, [0xe9e2d7, 0xaaa298, 0x8b847b], [0x8d867d, 0x4a4540], 0xf3ebdf);
    for (const u of [0.45, 0.72]) { const p = P(a0[0] + dx * u, a0[1] + dy * u, H + 0.014); line(g, [[p[0] - 0.5, p[1]], [p[0] + 0.5, p[1]]], t * 0.22, tone(0x3a3632)); }
    line(g, [P(L - 0.02, 0.034, H + 0.012), P(L - 0.005, 0.07, H + 0.016), P(L, 0.09, H + 0.03)], t * 0.24, tone(0xd8cdbd));
  }

  // ---------- pieces baked once per song or size ----------
  /** The middle square of a picture. */
  const square = (g, pic, x, y, w, h) => { const s = Math.min(pic.naturalWidth, pic.naturalHeight); g.drawImage(pic, (pic.naturalWidth - s) / 2, (pic.naturalHeight - s) / 2, s, s, x, y, w, h); };
  function spare(g, x, y, w, h) {
    g.save(); g.translate(x, y); g.scale(w, h); g.fillStyle = "#c9643f"; g.fillRect(0, 0, 1, 1);
    for (const [c, a] of [["#7c3527", 0.4815], ["#45242a", 0.7015]]) { g.fillStyle = c; trace(g, [0, a * 1.04 + 0.08, 1, a * 1.04 - 0.12, 1, 1, 0, 1]); g.fill(); }
    g.fillStyle = "#f0c27a"; g.beginPath(); g.arc(0.68, 0.34, 0.15, 0, TAU); g.fill(); g.restore();
  }
  /** What stands in front of the big cover in the tall photo: record, deck and post. */
  function front(c) {
    const p = [600, 1990]; for (let i = 0; i <= 40; i++) { const t = -0.25 + i / 40 * 1.15; p.push(...at(c, Math.sin(t), -Math.cos(t), 0)); }
    return new Path2D(`M${p.join(" ")} L1000 1838 1074 1838 1074 1788Q1075 1773 1112 1773Q1150 1773 1151 1788L1151 1838 1172 1838Q1216 1839 1230 1862L1266 1990Z`);
  }
  /** A cover multiplied by the white paper in the photo, so it takes the real light. */
  function cover(s, quad, pic, big) {
    const r = hull(quad).map((v, i) => (i < 2 ? Math.floor(v) - 1 : Math.ceil(v) + 1)), k = s.k, c = canvas((r[2] - r[0]) * k, (r[3] - r[1]) * k), g = c.getContext("2d"), [x0, y0, x1, y1] = hull(quad);
    g.setTransform(k, 0, 0, k, -r[0] * k, -r[1] * k); g.imageSmoothingQuality = "high"; trace(g, quad); g.fill(); g.globalCompositeOperation = "source-in"; g.drawImage(s.img, 0, 0, s.cam.w, s.cam.h);
    g.globalCompositeOperation = "source-atop"; const paper = canvas(c.width, c.height), q = paper.getContext("2d"); q.setTransform(g.getTransform()); q.imageSmoothingQuality = "high"; if (pic) square(q, pic, x0, y0, x1 - x0, y1 - y0); else spare(q, x0, y0, x1 - x0, y1 - y0);
    const flat = () => { g.save(); g.setTransform(1, 0, 0, 1, 0, 0); g.drawImage(paper, 0, 0); g.restore(); };
    g.globalCompositeOperation = "multiply"; flat(); g.globalCompositeOperation = "destination-in"; trace(g, quad); g.fill(); g.globalCompositeOperation = "source-atop";
    if (big) { const d = g.createLinearGradient(0, y0, 0, y1); for (const [p, a] of s.cam.tall ? [[0.28, 0], [0.52, 0.55], [0.8, 0.86], [1, 0.86]] : [[0.45, 0], [0.7, 0.55], [1, 0.86]]) d.addColorStop(p, `rgba(10,6,4,${a})`); g.fillStyle = d; g.fillRect(x0, y0, x1 - x0, y1 - y0); }
    trace(g, quad); g.strokeStyle = "rgba(60,50,40,.18)"; g.lineWidth = 4; g.stroke();
    if (big && s.cam.tall) { g.globalCompositeOperation = "destination-out"; g.fill(front(s.cam)); }
    return place(c, r[0], r[1], r[2] - r[0], r[3] - r[1]);
  }
  const place = (c, x, y, w, h) => { Object.assign(c.style, { left: x + "px", top: y + "px", width: w + "px", height: h + "px" }); return c; };
  /** All that turns: soft light on the vinyl and the label. */
  function record(s, pic) {
    const n = Math.round(clamp(2 * s.cam.a * s.k, 160, 720)), c = canvas(n, n), g = c.getContext("2d"), m = n / 2, [dark, much] = ROOMS[s.photo].shade || [[0, 0, 0], 0.05];
    const shine = g.createConicGradient(0, m, m); for (const [t, a] of [[0, 0], [0.06, 0.07], [0.13, 0], [0.4, 0], [0.49, 0.05], [0.57, 0], [0.76, 0], [0.82, 0.04], [0.9, 0], [1, 0]]) shine.addColorStop(t, `rgba(255,240,220,${a})`);
    const round = (r, stops, color) => { const d = g.createRadialGradient(m, m, 0, m, m, r); for (const [t, a] of stops) d.addColorStop(t, css(color, a)); return d; };
    g.fillStyle = shine; g.fillRect(0, 0, n, n); g.globalCompositeOperation = "destination-in"; g.fillStyle = round(m, [[0.4, 0], [0.46, 1], [0.88, 1], [0.95, 0]], [0, 0, 0]); g.fillRect(0, 0, n, n);
    g.globalCompositeOperation = "source-over"; g.fillStyle = round(n * 0.21, [[0, 1], [0.82, 1], [0.9, 0.55], [1, 0]], [21, 16, 13]); g.fillRect(0, 0, n, n);
    const l = Math.round(n * 0.354), label = canvas(l, l), q = label.getContext("2d"); q.imageSmoothingQuality = "high";
    if (pic) square(q, pic, 0, 0, l, l); else for (const [r, x] of [[0.71, "#7c3527"], [0.3, "#c9643f"], [0.14, "#f0c27a"]]) { q.fillStyle = x; q.beginPath(); q.arc(l / 2, l / 2, r * l, 0, TAU); q.fill(); }
    q.fillStyle = css(dark, much); q.fillRect(0, 0, l, l); q.globalCompositeOperation = "destination-in"; const e = q.createRadialGradient(l / 2, l / 2, 0, l / 2, l / 2, l / 2); e.addColorStop(0.86, "#000"); e.addColorStop(1, "transparent"); q.fillStyle = e; q.fillRect(0, 0, l, l);
    g.drawImage(label, (n - l) / 2, (n - l) / 2); return c;
  }
  /** The post in the middle, cut from the photo, over the turning label. */
  function spindle(s) {
    const [l, t, r, b] = s.cam.pin, w = r - l, h = b - t, m = (l + r) / 2, x0 = l - w * 2.6, y0 = t - 4, W = w * 4.8, HH = h + w * 0.7, k = s.k, c = canvas(W * k, HH * k), g = c.getContext("2d"); g.setTransform(k, 0, 0, k, -x0 * k, -y0 * k);
    const blob = (x, y, rx, ry, stops) => { g.save(); g.translate(x, y); g.scale(rx, ry); const d = g.createRadialGradient(0, 0, 0, 0, 0, 1); for (const [p, a] of stops) d.addColorStop(p, `rgba(12,6,3,${a})`); g.fillStyle = d; g.fillRect(-1, -1, 2, 2); g.restore(); };
    blob(m - w * 0.95, b - w * 0.2, w * 1.6, w * 0.27, [[0, 0.6], [0.45, 0.36], [1, 0]]); blob(m, b - w * 0.1, w * 0.95, w * 0.36, [[0, 0.85], [0.5, 0.7], [0.72, 0.3], [1, 0]]);
    const L0 = l + 0.4, R0 = r - 0.4, T0 = t + 0.4; g.clip(new Path2D(`M${L0} ${b - w * 0.12}L${L0} ${t + h * 0.36}C${L0} ${t + h * 0.1} ${m - w * 0.26} ${T0} ${m} ${T0}C${m + w * 0.26} ${T0} ${R0} ${t + h * 0.1} ${R0} ${t + h * 0.36}L${R0} ${b - w * 0.12}Q${m} ${b + w * 0.1} ${L0} ${b - w * 0.12}Z`));
    g.drawImage(s.img, 0, 0, s.cam.w, s.cam.h); const d = g.createLinearGradient(0, b - h * 0.4, 0, b); d.addColorStop(0, "rgba(12,6,3,0)"); d.addColorStop(1, "rgba(12,6,3,.5)"); g.fillStyle = d; g.fillRect(l, t, w, h + w);
    return place(c, x0, y0, W, HH);
  }
  /** A tile of snow or dust that repeats without a seam. */
  function flakes(kind) {
    const c = canvas(512, 512), g = c.getContext("2d"), snow = kind === "snow"; let seed = 7; const dice = () => (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0, (seed >>> 8) / 16777216);
    for (let i = 0; i < (snow ? 46 : 34); i++) {
      const x = dice() * 512, y = dice() * 512, s = dice(), a = 0.35 + 0.65 * dice(), r = snow ? 1.6 + 3.6 * s * s : 1.1 + 2.6 * s * s;
      for (const ox of [-512, 0, 512]) for (const oy of [-512, 0, 512]) { const d = g.createRadialGradient(x + ox, y + oy, 0, x + ox, y + oy, r), ink = snow ? "247,251,255" : "255,224,173"; d.addColorStop(0.3, `rgba(${ink},${a})`); d.addColorStop(1, `rgba(${ink},0)`); g.fillStyle = d; g.fillRect(x + ox - r, y + oy - r, 2 * r, 2 * r); }
    }
    return c;
  }

  /** A small radial glow scaled up: same smooth gradient for a fraction of the texture memory. */
  function glow() {
    const c = canvas(256, 256), g = c.getContext("2d"), d = g.createRadialGradient(128, 128, 0, 128, 128, 128);
    d.addColorStop(0, "rgba(255,161,69,.17)"); d.addColorStop(0.45, "rgba(255,161,69,.06)"); d.addColorStop(1, "rgba(255,161,69,0)");
    g.fillStyle = d; g.fillRect(0, 0, 256, 256); return c;
  }

  // ---------- the room ----------
  const STYLE = `
#discko{outline:0;position:fixed;inset:0 0 var(--discko-bar,0px) 0;z-index:9000;overflow:hidden;background:#0b0f10;color:#fff6ea;font-family:var(--encore-body-font-stack,system-ui,sans-serif);user-select:none;contain:strict;-webkit-app-region:no-drag}
#discko:fullscreen{inset:0}
.Root__top-container>:not(.Root__now-playing-bar){visibility:hidden!important}
#discko *{box-sizing:border-box}
#discko .stage{position:absolute;left:0;top:0;transform-origin:0 0;transition:opacity .5s}
#discko .stage>*,#discko .stage>div>*,#discko .stage canvas{position:absolute;pointer-events:none}
#discko .photo{left:0;top:0;width:100%;height:100%;max-width:none}
#discko .disc{will-change:transform}
#discko .disc canvas,#discko .disc img{position:absolute;inset:0;width:100%;height:100%}
#discko .lamp{will-change:opacity}
#discko .sky{inset:0;overflow:hidden}
#discko .wall{overflow:visible}
#discko .wall[hidden]{display:none}
#discko .wall p{position:absolute;left:0;top:0;width:100%;margin:0;font-weight:700;line-height:1.17;letter-spacing:-.012em;transform-origin:.5em 0;transition:transform .55s cubic-bezier(.25,.8,.3,1),opacity .55s cubic-bezier(.25,.8,.3,1);display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;padding:.12em .5em .16em;margin-left:-.5em;pointer-events:auto;cursor:pointer}
#discko .wall p:hover{opacity:.85!important}
#discko .card{display:flex;flex-direction:column;justify-content:flex-end;gap:6px;text-align:left}
#discko .card button{all:unset;pointer-events:auto;cursor:pointer;align-self:flex-start;max-width:100%;display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;overflow-wrap:anywhere}
#discko .card button:hover,#discko .card button:focus-visible{text-decoration:underline;text-decoration-thickness:.055em}
#discko .slot{all:unset;position:absolute;pointer-events:auto!important;cursor:pointer;display:grid!important;place-items:center;border:2px solid transparent;opacity:0;transition:opacity .22s}
#discko .slot:hover,#discko .slot:focus-visible{opacity:1;border-color:rgba(255,226,186,.85);background:rgba(255,220,174,.16)}
#discko .slot span{max-width:92%;padding:7px 13px;border-radius:10px;background:rgba(24,19,17,.88);border:1px solid rgba(255,255,255,.26);color:#fff;text-align:center;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
#discko .bar{position:absolute;right:16px;bottom:16px;display:flex;gap:4px;padding:5px;border-radius:12px;background:rgba(24,19,17,.82);opacity:0;transition:opacity .25s}
#discko.awake .bar,#discko .bar:focus-within{opacity:1}
#discko:not(.awake):fullscreen{cursor:none}
#discko .bar button{all:unset;width:34px;height:34px;border-radius:8px;display:grid;place-items:center;cursor:pointer}
#discko .bar button:hover,#discko .bar button:focus-visible,#discko .bar button[aria-expanded=true]{background:rgba(255,255,255,.14)}
#discko .bar svg{width:17px;height:17px;fill:none;stroke:currentColor;stroke-width:1.8;stroke-linecap:round;stroke-linejoin:round}
#discko:not(:fullscreen):not(.alone) .play{display:none}
#discko .menu{position:absolute;right:16px;bottom:68px;padding:6px;border-radius:12px;background:rgba(24,19,17,.96);display:grid;min-width:190px;font-size:14px}
#discko .menu[hidden]{display:none}
#discko .menu button{all:unset;display:flex;align-items:center;gap:10px;padding:7px 10px;border-radius:7px;cursor:pointer}
#discko .menu button:hover,#discko .menu button:focus-visible{background:rgba(255,255,255,.1)}
#discko .menu button[aria-checked=true]{background:rgba(255,255,255,.16)}
#discko .menu i{width:18px;height:18px;border-radius:50%}
#discko .menu hr{border:0;border-top:1px solid rgba(255,255,255,.14);margin:5px 8px}`;
  const ICON = { back: "M7 6v12M18 6l-8 6 8 6z", play: "M7 5l11 7-11 7z", pause: "M8 5v14M16 5v14", next: "M17 6v12M6 6l8 6-8 6z", room: "M4 11l8-7 8 7v9H4zM10 20v-6h4v6", full: "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5", close: "M6 6l12 12M18 6L6 18" };
  const icon = (n) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${ICON[n]}"/></svg>`;
  const player = Spicetify.Player;
  let S = null; // the open room; null when closed

  function open() {
    if (S) return;
    const root = el("div"); root.id = "discko"; root.tabIndex = -1; root.setAttribute("role", "dialog"); root.setAttribute("aria-label", "Discko"); el("style", "", root).textContent = STYLE;
    const s = S = { root, stage: el("div", "stage", root), bar: el("div", "bar", root), menu: el("div", "menu", root), stop: new AbortController(), spin: 0, height: 0, angle: 0, moves: [], loops: [], loopDefs: [], verses: [], line: null, cad: cadence(60), pics: new Map(), urls: new Set(), videos: new Set() };
    const on = (t, e, f, o) => t.addEventListener(e, f, { signal: s.stop.signal, ...o });
    // Spotify's own player bar stays in reach
    const native = document.querySelector(".Root__now-playing-bar, [data-testid=now-playing-bar]"); const fitBar = () => { const r = native?.getBoundingClientRect(), h = r && r.height > 20 && r.bottom > innerHeight - 40 ? innerHeight - r.top : 0; root.style.setProperty("--discko-bar", h + "px"); root.classList.toggle("alone", !h); };
    fitBar(); on(window, "resize", fitBar);
    // buttons that open a page or a side panel would open it behind the room
    if (native) on(native, "click", (e) => { const b = e.target.closest("a[href],button"); if (b?.matches("a[href],[data-testid=cover-art-button]") || (b?.closest(".main-nowPlayingBar-extraControls") && !b.closest(".volume-bar,[data-testid=pip-toggle-button],[data-discko]"))) close(); }, { capture: true });
    const button = (name, act, cls) => { const b = el("button", cls, s.bar); b.innerHTML = icon(name); b.title = say[name]; b.setAttribute("aria-label", say[name]); on(b, "click", act); return b; };
    button("back", () => player.back(), "play"); s.toggle = button("play", () => player.togglePlay(), "play"); button("next", () => player.next(), "play");
    s.pick = button("room", () => menu(s.menu.hidden)); button("full", full); button("close", close); s.menu.hidden = true;
    let nap; const wake = () => { if (!root.classList.contains("awake")) root.classList.add("awake"); clearTimeout(nap); nap = setTimeout(() => { if (s.menu.hidden) root.classList.remove("awake"); }, 2500); }; on(root, "pointermove", wake, { passive: true }); on(root, "focusin", wake); wake(); s.nap = () => clearTimeout(nap);
    on(s.stage, "click", () => menu(false));
    on(document, "keydown", (e) => { if (e.key !== "Escape" || document.querySelector("[data-tippy-root],.GenericModal")) return; if (!s.menu.hidden) menu(false); else if (!document.fullscreenElement) close(); });
    on(document, "visibilitychange", () => { if (!document.hidden && s.ready) follow(true); });
    // Spotify's looping cover clips keep decoding behind the room, unseen. Longer videos and videos with sound are never touched.
    on(document, "play", (e) => { const v = e.target; if (v instanceof HTMLVideoElement && v.closest(".Root__top-container>:not(.Root__now-playing-bar)")) hush(s, v); }, { capture: true });
    hush(s);
    document.body.append(root); root.focus({ preventScroll: true });
    s.sizes = new ResizeObserver(() => { fit(); clearTimeout(s.late); s.late = setTimeout(() => S === s && build(), s.ready ? 180 : 0); }); s.sizes.observe(root);
    player.addEventListener("songchange", changed); player.addEventListener("onplaypause", flipped);
    pace(s); knob?.(true);
  }
  function hush(s, one) {
    for (const v of s.videos) if (!v.isConnected) s.videos.delete(v);
    for (const v of one ? [one] : document.querySelectorAll(".Root__top-container>:not(.Root__now-playing-bar) video")) {
      if (v.muted && !v.paused && (v.loop || v.duration < 30)) { v.pause(); s.videos.add(v); }
    }
  }
  function close() {
    const s = S; if (!s) return; S = null; s.stop.abort(); s.sizes.disconnect(); s.nap(); clearTimeout(s.late); clearTimeout(s.timer); clearTimeout(s.hushTimer); cancelAnimationFrame(s.frame); cancelAnimationFrame(s.ramp); for (const a of [...s.loops, s.turn]) a?.cancel(); // a running animation would keep its element alive
    player.removeEventListener("songchange", changed); player.removeEventListener("onplaypause", flipped);
    if (document.fullscreenElement === s.root) document.exitFullscreen().catch(() => {});
    for (const c of s.root.querySelectorAll("canvas")) c.width = c.height = 0; // gives the memory back now, not at the next collection
    for (const u of s.urls) URL.revokeObjectURL(u); s.urls.clear();
    if (player.isPlaying()) for (const v of s.videos) if (v.isConnected && v.muted && v.paused) v.play().catch(() => {});
    s.videos.clear();
    s.root.remove(); knob?.(false);
  }
  const full = () => (document.fullscreenElement ? document.exitFullscreen() : S?.root.requestFullscreen())?.catch(() => {});

  /** How often the record moves: every frame up to 80 Hz, else every 2nd, 3rd... frame, evenly, at 45 to 66 moves a second. */
  function cadence(hz) {
    hz = [60, 75, 90, 100, 120, 144, 160, 165, 170, 175, 180, 200, 240, 280, 360].find((r) => Math.abs(hz - r) / r < 0.014) || hz;
    const rate = hz <= 80 ? hz : hz / Math.ceil(hz / 66), steps = rate === hz ? 0 : Math.round((TURN / 1000) * rate);
    return { rate, steps, turn: steps ? (steps / rate) * 1000 : TURN };
  }
  /** Measures the screen: on opening, and again now and then, because the window can move to another screen. */
  function pace(s) {
    s.paced = performance.now(); const turn = (s.pacing = (s.pacing || 0) + 1), dts = []; let prev;
    const tick = (t) => {
      if (S !== s || turn !== s.pacing) return;
      if (prev !== undefined) dts.push(t - prev);
      prev = t; if (dts.length < 24) return requestAnimationFrame(tick);
      dts.sort((a, b) => a - b); const c = cadence(1000 / dts[12]);
      if (Math.abs(c.rate / s.cad.rate - 1) > 0.02 || !c.steps !== !s.cad.steps) { s.cad = c; if (s.turn) spinner(s); retime(s); }
    };
    requestAnimationFrame(tick);
  }

  function menu(show) {
    const s = S; s.menu.hidden = !show; s.pick.setAttribute("aria-expanded", show); if (!show) return; s.menu.replaceChildren(); s.menu.setAttribute("role", "menu");
    const item = (text, role, checked, act) => { const b = el("button", "", s.menu); b.setAttribute("role", role); b.setAttribute("aria-checked", checked); b.tabIndex = 0; const dot = el("i", "", b); b.append(text); b.onclick = () => { act(); menu(true); }; return dot; };
    for (const [id, name] of Object.entries(say.rooms)) item(name, "menuitemradio", id === room, () => { room = id; save("room", id); build(); }).style.background = `linear-gradient(135deg,${SWATCH[id][0]} 50%,${SWATCH[id][1]} 50%)`;
    el("hr", "", s.menu); item(say.lyrics, "menuitemcheckbox", lyricsOn, () => { lyricsOn = !lyricsOn; save("lyrics", lyricsOn); words(); }).textContent = lyricsOn ? "✓" : "";
  }

  /** The photo covers the window, like in the app. */
  function fit() {
    const s = S, w = s.root.clientWidth, h = s.root.clientHeight; if (!s.cam || !w || !h) return; const k = Math.max(w / s.cam.w, h / s.cam.h); s.scale = k;
    s.stage.style.transform = `translate(${(w - s.cam.w * k) / 2}px,${(h - s.cam.h * k) * 0.62}px) scale(${k})`;
  }
  /** Loads the photo and puts every piece in place. Only when the room, the shape or the size changed. */
  async function build() {
    const s = S; if (!s) return; const w = s.root.clientWidth, h = s.root.clientHeight; if (!w || !h) return;
    const cam = h > w ? TALL : WIDE, photo = photoNow(), k = Math.min(1, Math.max(w / cam.w, h / cam.h) * devicePixelRatio), key = [cam.name, photo, k.toFixed(3)].join(); if (key === s.key) return; const turn = (s.job = (s.job || 0) + 1);
    let img, mask; try { [img, mask] = await Promise.all([s.photo === photo && s.cam === cam ? s.img : image(`${PHOTOS}${cam.name}-${photo}.webp`), photo === "neve" ? glass(cam) : null]); } catch { if (S === s && turn === s.job && !s.ready) { Spicetify.showNotification?.(pt ? "O Discko não conseguiu carregar a sala." : "Discko couldn't load the room.", true); close(); } return; }
    if (S !== s || turn !== s.job) return;
    const look = ROOMS[photo];
    const [pinImg, lampImg, frameImg] = await Promise.all([
      bitmap(s, spindle({ cam, k, img })),
      !look.day ? bitmap(s, glow()) : null,
      mask ? bitmap(s, frameCut(cam, img, mask)) : null,
    ]);
    if (S !== s || turn !== s.job) { free(s, [pinImg, lampImg, frameImg].filter(Boolean)); return; }
    const first = !s.ready, moved = s.cam !== cam; Object.assign(s, { cam, photo, k, img, key, ready: true }); if (moved) { s.arm = armOf(cam); s.angle = s.arm.angle(REST); s.height = 0; s.moves = []; }
    for (const a of s.loops) a.cancel(); s.loops = []; s.loopDefs = [];
    free(s, [...s.stage.querySelectorAll("canvas,img[data-blob]")]); s.stage.replaceChildren();
    s.stage.style.width = cam.w + "px"; s.stage.style.height = cam.h + "px"; fit(); img.className = "photo"; img.alt = ""; s.stage.append(img);
    if (look.air === "snow") { sky(s, mask); if (frameImg) s.stage.append(frameImg); }
    s.wall = place(el("div", "wall", s.stage), ...cam.wall); s.wall.hidden = !lyricsOn; s.wall.style.fontSize = Math.max(cam.verse, 13 / s.scale) + "px"; s.wall.style.color = "#ffeee0"; s.wall.style.textShadow = look.pane ? "0 0 .5em rgba(6,8,14,.9),0 0 .2em rgba(6,8,14,.6)" : look.day ? "0 0 .5em rgba(20,30,26,.6)" : "0 0 .55em rgba(255,168,87,.5)";
    s.shelves = el("div", "", s.stage); s.shelves.style.inset = "0"; s.sleeve = el("div", "", s.stage); s.sleeve.style.inset = "0";
    // the record's plane, then the turn inside it
    const R = 0.345, [A, B, C, D] = [at(cam, -R, 0, 0), at(cam, R, 0, 0), at(cam, 0, -R, 0), at(cam, 0, R, 0)], n = 2 * cam.a, x = [(B[0] - A[0]) / (2 * R), (B[1] - A[1]) / (2 * R)], y = [(D[0] - C[0]) / (2 * R), (D[1] - C[1]) / (2 * R)];
    const plane = place(el("div", "", s.stage), (C[0] + D[0]) / 2 - n / 2, (C[1] + D[1]) / 2 - n / 2, n, n); plane.style.transform = `matrix(${[...x, ...y].map((v) => v / (n / 2)).join()},0,0)`; s.disc = el("div", "disc", plane); s.disc.style.cssText = "position:absolute;inset:0"; spinner(s);
    s.stage.append(pinImg); const b = s.arm.box; s.metal = place(canvas((b[2] - b[0]) * k, (b[3] - b[1]) * k), b[0], b[1], b[2] - b[0], b[3] - b[1]); s.soft = canvas(s.metal.width / 2, s.metal.height / 2); s.drawn = null; s.stage.append(s.metal);
    if (lampImg) { lampImg.className = "lamp"; place(lampImg, cam.lamp[0] - 128, cam.lamp[1] - 128, 256, 256); lampImg.style.transform = `scale(${1500 / 256})`; s.stage.append(lampImg); loop(s, lampImg, [{ opacity: 0.55 }, { opacity: 1, offset: 0.38 }, { opacity: 0.8, offset: 0.62 }, { opacity: 0.55 }], { secs: 7, div: 12 }); }
    if (look.air && look.air !== "snow") sky(s);
    s.shown = null; if (first) s.stage.animate([{ opacity: 0 }, { opacity: 1 }], 500); song(first); live(player.isPlaying());
  }
  /** The window glass of the snow photo as an alpha mask canvas. */
  async function glass(cam) {
    const r = await fetch(`${PHOTOS}mascara-${cam.name}-neve.webp`); if (!r.ok) throw new Error("mask"); const b = await createImageBitmap(await r.blob()), c = canvas(b.width, b.height), g = c.getContext("2d", { willReadFrequently: true }); g.drawImage(b, 0, 0); b.close();
    const d = g.getImageData(0, 0, c.width, c.height); let x0 = c.width, y0 = c.height, x1 = 0, y1 = 0; for (let i = 0; i < d.data.length; i += 4) { const a = (d.data[i + 3] = d.data[i + 2]); if (a > 8) { const x = (i / 4) % c.width, y = (i / 4 / c.width) | 0; x0 = Math.min(x0, x); x1 = Math.max(x1, x + 1); y0 = Math.min(y0, y); y1 = Math.max(y1, y + 1); } }
    const cut = canvas(x1 - x0, y1 - y0); cut.getContext("2d").putImageData(d, -x0, -y0); const z = cam.w / c.width; c.width = c.height = 0; return { cut, box: [x0 * z, y0 * z, (x1 - x0) * z, (y1 - y0) * z] };
  }
  /** Cuts the window glass out of the room photo at native photo pixels so snow sits behind it with no CSS mask pass. */
  function frameCut(cam, img, mask) {
    const [bx, by, bw, bh] = mask.box, sx = img.naturalWidth / cam.w, sy = img.naturalHeight / cam.h;
    const c = canvas(bw * sx, bh * sy), g = c.getContext("2d"); g.imageSmoothingQuality = "high";
    g.drawImage(img, Math.round(bx * sx), Math.round(by * sy), c.width, c.height, 0, 0, c.width, c.height);
    g.globalCompositeOperation = "destination-out"; g.drawImage(mask.cut, 0, 0, c.width, c.height); mask.cut.width = mask.cut.height = 0;
    return place(c, bx, by, bw, bh);
  }
  function makeLoop(s, def) {
    const sr = s.cad.rate / def.div, steps = Math.max(1, Math.round(def.secs * sr)), dur = (steps / sr) * 1000;
    const a = def.el.animate(def.frames, { iterations: Infinity, duration: dur, easing: `steps(${steps})`, ...(def.dir ? { direction: def.dir } : {}) });
    a.pause(); return a;
  }
  const loop = (s, e, frames, opt) => { const def = { el: e, frames, ...opt }; s.loopDefs.push(def); const a = makeLoop(s, def); s.loops.push(a); return a; };
  function retime(s) {
    const going = s.loops.some((a) => a.playState === "running"), old = s.loops;
    s.loops = s.loopDefs.map((def, i) => { const a = makeLoop(s, def); a.currentTime = old[i].currentTime ?? 0; old[i].cancel(); if (going) a.play(); return a; }); align(s);
  }
  /** Shifts the air by less than one step, so that it moves on the same frames as the record and never adds its own. */
  function align(s) {
    const { turn, loops } = s; if (!turn) return;
    Promise.all([turn, ...loops].map((a) => a.ready)).then(() => {
      if (S !== s || s.turn !== turn || s.loops !== loops || s.spin !== 1 || turn.playState !== "running") return;
      for (const a of loops) if (a.startTime !== null) a.startTime += (turn.startTime - a.startTime) % (1000 / s.cad.rate);
    }, () => {}); // cancelled meanwhile: the next one aligns
  }
  /** What falls or floats. Steps divide the record's cadence so weather never adds extra compositor frames. */
  function sky(s, mask) {
    const kind = ROOMS[s.photo].air, { w, h } = s.cam, box = mask?.box || [0, 0, w, h], out = place(el("div", "sky", s.stage), ...box);
    if (kind === "drops" || kind === "leaves") {
      const v = Math.max(w, h);
      if (kind === "drops") {
        const d = Math.ceil(0.036 * v), e = place(el("div", "", out), 0, -d, w, h + 2 * d);
        Object.assign(e.style, { background: `url(${PHOTOS}chuva.webp) center/${1.2 * v}px ${1.2 * v}px no-repeat`, opacity: 0.24 });
        loop(s, e, [{ transform: `translateY(${-0.036 * v}px)` }, { transform: `translateY(${0.036 * v}px)` }], { secs: 24, dir: "alternate", div: 4 });
      } else {
        const i = el("img", "", out); i.src = PHOTOS + "folhas.webp"; i.alt = "";
        Object.assign(i.style, { width: 0.84 * v + "px", height: 0.84 * v + "px", maxWidth: "none", left: w - 0.78 * v + "px", top: -0.06 * v + "px", opacity: 0.5 });
        loop(s, i, [{ transform: "rotate(-1.3deg)" }, { transform: "rotate(1.5deg) scale(1.025)" }], { secs: 11, dir: "alternate", div: 2 });
      }
      return;
    }
    const tile = flakes(kind).toDataURL(), snow = kind === "snow";
    for (const [side, secs, alpha] of snow ? [[430, 17, 0.5], [760, 16, 0.72], [1350, 15, 0.5]] : [[620, 75, 0.34], [1050, 90, 0.42]]) {
      const e = el("div", "", out); Object.assign(e.style, { left: 0, right: 0, top: -side + "px", height: box[3] + side + "px", background: `url(${tile}) 0 0/${side}px ${side}px`, opacity: alpha });
      const go = [{ transform: "none" }, { transform: `translateY(${side}px)` }]; loop(s, e, snow ? go : go.reverse(), { secs, div: 2 });
    }
  }
  function spinner(s) {
    const was = s.turn ? s.turn.currentTime % s.cad.turn : 0, rate = s.turn?.playbackRate, going = s.turn?.playState === "running"; s.turn?.cancel();
    s.turn = s.disc.animate([{ transform: "rotate(0turn)" }, { transform: "rotate(1turn)" }], { duration: s.cad.turn, iterations: Infinity, easing: s.cad.steps ? `steps(${s.cad.steps})` : "linear" });
    s.turn.currentTime = was; if (rate !== undefined) s.turn.playbackRate = rate; if (!going) s.turn.pause();
  }
  /** The platter speeds up and brakes; the room's air stops with the music. The first step may take no time: that is not a stop. */
  function live(on) {
    const s = S; if (!s?.ready) return; cancelAnimationFrame(s.ramp); s.toggle.innerHTML = icon(on ? "pause" : "play");
    let last = performance.now(); const goal = on ? 1 : 0;
    for (const a of s.loops) on ? a.play() : a.pause();
    if (s.spin === goal) { s.turn.playbackRate = 1; if (on) { s.turn.play(); align(s); } else s.turn.pause(); return; }
    if (on) s.turn.play();
    const step = (t) => { if (S !== s) return; s.spin += (goal - s.spin) * (1 - Math.exp(-Math.max(0, t - last) / (on ? 380 : 550))); last = t; if (Math.abs(goal - s.spin) < 0.012) s.spin = goal; if (s.spin || on) s.turn.playbackRate = Math.max(s.spin, 0.001); else s.turn.pause(); if (s.spin !== goal) s.ramp = requestAnimationFrame(step); else if (on) align(s); }; s.ramp = requestAnimationFrame(step);
  }

  // ---------- following the music ----------
  const radius = (ahead = 0) => { const len = player.getDuration(); return !player.isPlaying() ? REST : len > 0 ? START - (START - END) * clamp((player.getProgress() + ahead) / len, 0, 1) : START; };
  function changed() { const s = S; if (s) { hush(s); clearTimeout(s.hushTimer); s.hushTimer = setTimeout(() => S === s && hush(s), 600); } song(false, true); }
  function flipped() { const s = S; if (!s?.ready) return; const on = player.isPlaying(); if (s.on === on) return; s.on = on; live(on); swing(false); follow(true); }
  async function song(still, fresh) {
    const s = S; if (!s?.ready) return; const t = track(), id = t ? t.uri + t.title : ""; s.on = player.isPlaying(); if (still && s.on) swing(false); else if (fresh && s.on && s.shown !== id) swing(true); else { if (!s.moves.length) s.angle = s.arm.angle(radius()); s.drawn = null; ink(s); }
    if (s.shown === id) return; const cut = s.shown === null; s.shown = id; const job = (s.songs = (s.songs || 0) + 1); words();
    // the albums before this one; it joins them when the next one starts
    const row = shelf.filter((x) => x.uri !== t?.albumUri).slice(0, s.cam.shelf.length); remember(t);
    const pic = (u) => { if (!u) return null; if (!s.pics.has(u)) { s.pics.set(u, image(u).catch(() => null)); if (s.pics.size > 8) s.pics.delete(s.pics.keys().next().value); } return s.pics.get(u); };
    const key = s.key, main = await pic(t?.art); if (S !== s || s.songs !== job || s.key !== key) return;
    const swap = (box, fresh) => { const old = [...box.children]; box.append(...fresh); if (cut) return free(s, old); for (const e of fresh) e.animate([{ opacity: 0 }, { opacity: 1 }], 750); setTimeout(free, 760, s, old); };
    const [sleeveImg, discImg] = await Promise.all([bitmap(s, cover(s, s.cam.sleeve, main, true)), bitmap(s, record(s, main))]);
    if (S !== s || s.songs !== job || s.key !== key) { free(s, [sleeveImg, discImg]); return; }
    const card = el("div", "card"), [x0, y0, x1, y1] = hull(s.cam.sleeve); place(card, x0 + 40, y0, x1 - x0 - 80, y1 - y0 - (s.cam.tall ? 162 : 36)); const go = (uri) => () => { const p = Spicetify.URI?.from?.(uri)?.toURLPath?.(true); if (p) { close(); Spicetify.Platform.History.push(p); } };
    for (const [text, size, least, weight, color, uri] of t ? [[t.title, 44, 14, 700, 1, t.uri], [t.artist, 30, 11, 500, 0.9, t.artistUri], [t.album === t.title ? "" : t.album, 25, 10, 400, 0.68, t.albumUri]] : [[say.empty, 44, 14, 700, 1], [say.hint, 30, 11, 500, 0.9]]) if (text) { const b = el("button", "", card); b.textContent = text; b.style.cssText = `font-size:${Math.max(size, least / s.scale)}px;font-weight:${weight};line-height:1.2;color:rgba(255,246,234,${color})`; if (uri) b.onclick = go(uri); else b.disabled = true; }
    swap(s.sleeve, [sleeveImg, card]); swap(s.disc, [discImg]);
    // the shelf: newest on the right. Only when its albums changed.
    const names = key + row.map((x) => x.uri).join(); if (names === s.row) return; const pics = await Promise.all(row.map((x) => pic(x.art))); if (S !== s || s.songs !== job || s.key !== key) return;
    const covs = await Promise.all(row.map((x, i) => bitmap(s, cover(s, s.cam.shelf[s.cam.shelf.length - 1 - i], pics[i], false))));
    if (S !== s || s.songs !== job || s.key !== key) { free(s, covs); return; }
    s.row = names; const pieces = [];
    row.forEach((x, i) => { const q = s.cam.shelf[s.cam.shelf.length - 1 - i], [a, b, c, d] = hull(q), slot = place(el("button", "slot"), a, b, c - a, d - b), tag = el("span", "", slot); tag.textContent = "▶ " + x.title; tag.style.fontSize = Math.max(22, 13 / s.scale) + "px"; slot.setAttribute("aria-label", `${x.title}, ${x.artist}`); slot.onclick = () => player.playUri(x.uri); pieces.push(covs[i], slot); }); swap(s.shelves, pieces);
  }

  /** Lift, pass by the rest if the song changed, land in the right groove. */
  function swing(rest) {
    const s = S; s.moves = [["lift", 320], ...(rest ? [["rest", 800]] : []), ["land", 1250], ["lower", 420]]; s.from = null; cancelAnimationFrame(s.frame); let last = performance.now();
    const step = (now) => {
      if (S !== s || !s.moves.length) return; const [m, ms] = s.moves[0]; if (!s.from) { s.from = [s.angle, s.height, 0]; s.to = m === "rest" ? s.arm.angle(REST) : m === "land" ? s.arm.angle(radius(1700)) : 0; } s.from[2] += clamp(now - last, 0, 100); last = now;
      const p = Math.min(1, s.from[2] / ms), e = p < 0.5 ? 4 * p * p * p : 1 - (2 - 2 * p) ** 3 / 2, [a, h] = s.from; if (m === "lift") s.height = h + (1 - h) * e; else if (m === "lower") s.height = h * (1 - e); else s.angle = a + (s.to - a) * e;
      ink(s); if (p >= 1) { s.moves.shift(); s.from = null; } if (s.moves.length) s.frame = requestAnimationFrame(step); else follow();
    }; s.frame = requestAnimationFrame(step);
  }
  /** Redraws the arm only when the difference would show. */
  function ink(s) { const d = s.drawn, lim = s.moves.length ? 0.25 : Math.max(1, 0.75 * devicePixelRatio); if (d && d[1] === s.height && Math.abs(d[0] - s.angle) * s.cam.a * L * s.k < lim) return; s.drawn = [s.angle, s.height]; drawArm(s, s.angle, s.height); }

  /** One look a second, or sooner for a line of the lyrics: enough for the groove, and exact for the next line of the lyrics. */
  function follow(now) {
    const s = S; if (!s?.ready) return; clearTimeout(s.timer); if (document.hidden) return; const pos = player.getProgress(), t = performance.now();
    if (s.seen && s.on && !now && Math.abs(pos - s.seen[0] - (t - s.seen[1])) > 1600 && !s.moves.length) swing(false); s.seen = [pos, t];
    if (!s.moves.length && (s.on || now)) { s.angle = s.arm.angle(radius()); ink(s); } if (lyricsOn) sing(pos); if (!s.on) return;
    const next = lyricsOn ? s.verses.find((v) => v.at - 180 > pos) : null; s.timer = setTimeout(follow, next ? clamp(next.at - 180 - pos + 8, 30, 1000) : 1000); if (t - s.paced > 30000) pace(s);
    if (room === "auto" && s.photo !== photoNow()) build();
  }
  async function words() {
    const s = S, id = s.shown; s.verses = []; s.line = null; s.rows = new Map();
    const old = [...s.wall.children];
    if (old.length) { for (const p of old) p.style.opacity = 0; setTimeout(() => { old.forEach((p) => p.remove()); if (S === s && !lyricsOn) s.wall.hidden = true; }, 560); }
    else s.wall.hidden = !lyricsOn;
    if (lyricsOn) { s.wall.hidden = false; const v = await lyricsOf(track()); if (S !== s || s.shown !== id || !lyricsOn) return; s.verses = v; }
    follow();
  }
  function sing(pos) {
    const s = S, v = s.verses; if (!lyricsOn || document.hidden || !s.wall?.isConnected || s.wall.hidden || !v.length) return;
    let i = -1; while (i + 1 < v.length && v[i + 1].at <= pos + 180) i++; if (i === s.line) return; s.line = i;
    const size = parseFloat(s.wall.style.fontSize), SMALL = 0.78, gap = size * 0.24, tall = s.cam.wall[3], want = [i - 1, i, i + 1, i + 2].filter((k) => k >= 0 && k < v.length), rows = s.rows, fresh = [];
    for (const [k, p] of rows) if (!want.includes(k)) { p.style.opacity = 0; p.style.pointerEvents = "none"; p.style.transform = `translateY(${p.y - size * 0.6}px) scale(${p.s})`; rows.delete(k); setTimeout(() => p.remove(), 560); }
    for (const k of want) if (!rows.has(k)) { const p = el("p", "", s.wall); p.textContent = v[k].text || "♪"; p.style.opacity = 0; p.onclick = () => player.seek(v[k].at); rows.set(k, p); fresh.push(p); }
    for (const k of want) rows.get(k).h = rows.get(k).offsetHeight; // read once, before writing
    const y = new Map(), top = tall * 0.46 - (rows.get(i)?.h || 0) / 2; y.set(i, top); let down = top + (rows.get(i)?.h || 0) + gap; for (const k of [i + 1, i + 2]) if (rows.has(k)) { y.set(k, down); down += rows.get(k).h * SMALL + gap; } if (rows.has(i - 1)) y.set(i - 1, top - gap - rows.get(i - 1).h * SMALL);
    const pane = ROOMS[s.photo].pane, put = (p, yy, sc) => { p.y = yy; p.s = sc; p.style.transform = `translateY(${yy}px) scale(${sc})`; }; for (const p of fresh) { const k = [...rows].find((r) => r[1] === p)[0]; put(p, y.get(k) + size * 0.6, k === i ? 1 : SMALL); } if (fresh.length) void s.wall.offsetHeight;
    for (const k of want) { const p = rows.get(k), at = y.get(k), fits = k <= i || at + p.h * SMALL <= tall + 1; put(p, at, k === i ? 1 : SMALL); p.style.opacity = !fits ? 0 : k === i ? 0.94 : k === i + 1 ? (pane ? 0.56 : 0.42) : pane ? 0.44 : 0.24; p.style.pointerEvents = fits ? "" : "none"; }
  }

  // ---------- the button ----------
  const face = `<svg viewBox="0 0 16 16" width="16" height="16" fill="currentColor"><path fill-rule="evenodd" d="M8 1a7 7 0 1 0 0 14A7 7 0 0 0 8 1zm0 1.5a5.500 5.500 0 1 1 0 11 5.500 5.500 0 0 1 0-11zM8 5.200a2.800 2.800 0 1 0 0 5.600 2.800 2.800 0 0 0 0-5.600zm0 2a.8.8 0 1 1 0 1.600.8.8 0 0 1 0-1.600z"/></svg>`;
  let knob; if (Spicetify.Playbar?.Button) { const b = new Spicetify.Playbar.Button(say.open, face, () => (S ? close() : open()), false, false), e = b.element;
    // its own look: Spicetify's button classes change with each Spotify version
    if (e) { e.dataset.discko = ""; e.setAttribute("aria-label", say.open); const v = e.querySelector("svg"); if (v) v.style.display = "block"; e.style.cssText = "all:unset;box-sizing:border-box;width:32px;height:32px;display:grid;place-items:center;cursor:pointer;flex:none;opacity:.7"; e.onmouseenter = e.onfocus = () => (e.style.opacity = 1); e.onmouseleave = e.onblur = () => (e.style.opacity = S ? 1 : 0.7); }
    knob = (on) => { if (!e) return void (b.active = on); e.setAttribute("aria-pressed", on); e.style.color = on ? "var(--spice-button,#1ed760)" : ""; e.style.opacity = on ? 1 : 0.7; }; } else new Spicetify.Topbar.Button(say.open, face, () => (S ? close() : open()));
  player.addEventListener("songchange", () => { if (!S) remember(track()); });
  remember(track());
})();
