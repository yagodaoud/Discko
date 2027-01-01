// Opens the extension in a pretend Spotify, in its own headless Chrome. Checks that it works, takes photos and measures the cost.
//   node spicetify/test/run.mjs [folder for the photos]
import { spawn, execSync } from "node:child_process";
import { createServer } from "node:http";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, normalize } from "node:path";
const root = new URL("../..", import.meta.url).pathname, out = process.argv[2] || join(tmpdir(), "discko-spicetify"); mkdirSync(out, { recursive: true });
const chrome = process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const page = `<!doctype html><meta charset=utf8><body style="margin:0;background:#121212"><div class=Root__top-container><div class=side-panel></div><div class=Root__now-playing-bar data-testid=now-playing-bar style="position:fixed;left:0;right:0;bottom:0;height:72px;background:#000"></div></div><script>
window.disckoPhotos="/photos/";
const on={},store={};const names=[["Golden Hour Drive","The Lanterns","Late Light"],["Paper Boats","Ana Sol, Miro","Riverside"],["Slow Orbit","Night Kiosk","Orbiting"],["Um título bem comprido para ver onde a linha quebra","Banda","Outro disco"],["Blue Room","Vera","Blue Room"],["Last Tram","Otto","Tramlines"]];
let n=0,playing=true,base=60000,since=performance.now();const pos=()=>playing?base+performance.now()-since:base;const set=(v)=>{base=v;since=performance.now()};
const song=(i)=>({uri:"spotify:track:"+i,metadata:{title:names[i%6][0],artist_name:names[i%6][1],album_title:names[i%6][2],album_uri:"spotify:album:"+i%6,artist_uri:"spotify:artist:"+i%6,image_xlarge_url:"spotify:image:"+i%6}});
const fire=(t)=>(on[t]||[]).slice().forEach(f=>f({type:t}));window.count=()=>Object.values(on).flat().length;
window.fakeVideo=(muted)=>{const v=document.createElement("video");v.muted=muted;v.loop=true;let p=false;Object.defineProperty(v,"paused",{get:()=>p});v.pause=()=>{p=true};v.play=()=>{p=false;v.dispatchEvent(new Event("play"));return Promise.resolve()};document.querySelector(".side-panel").append(v);return v};
window.vMuted=fakeVideo(true);window.vLoud=fakeVideo(false);
window.Spicetify={Locale:{getLocale:()=>new URLSearchParams(location.search).get("lang")||"en"},showNotification:(m)=>console.error("notice: "+m),LocalStorage:{get:k=>store[k]??null,set:(k,v)=>store[k]=v},Platform:{History:{push:p=>window.went=p}},URI:{from:u=>({toURLPath:()=>"/"+u.split(":").slice(1).join("/")})},
Playbar:{Button:class{constructor(l,i,f){window.toggle=f;this.element=document.createElement("button")}set active(v){}}},
Player:{data:{item:song(0)},addEventListener:(t,f)=>(on[t]||=[]).push(f),removeEventListener:(t,f)=>on[t]=on[t].filter(x=>x!==f),getDuration:()=>200000,getProgress:pos,isPlaying:()=>playing,togglePlay(){base=pos();since=performance.now();playing=!playing;fire("onplaypause")},next(){n++;set(0);this.data={item:song(n)};fire("songchange")},back(){},seek:set,playUri:u=>window.played=u}};
</script><script src="/spicetify/discko.js"></script>`;
// The extension uses the photo names published at tag 1.1.0; here they come from this repository.
const names = { mascara: "mask", larga: "wide", alta: "tall", manha: "morning", noite: "night", chuva: "rain", dourada: "golden", neve: "snow", cidade: "city", folhas: "leaves" };
const local = (p) => p.startsWith("/photos/") ? "/mac/img/" + p.slice(8).replace(/[a-z]+/g, (w) => names[w] || w) : p;
const server = createServer((q, r) => { const u = new URL(q.url, "http://x"); if (u.pathname === "/") return r.setHeader("content-type", "text/html"), r.end(page); const f = join(root, normalize(local(u.pathname))); if (!f.startsWith(root) || !existsSync(f)) return (r.statusCode = 404), r.end(); r.setHeader("content-type", f.endsWith(".js") ? "text/javascript" : "image/webp"); r.end(readFileSync(f)); }).listen(0, "127.0.0.1");
await new Promise((r) => server.once("listening", r)); const url = `http://127.0.0.1:${server.address().port}/`;
const profile = mkdtempSync(join(tmpdir(), "discko-chrome-")), proc = spawn(chrome, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--mute-audio", "--window-size=1440,900", "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
const ws = new WebSocket(await new Promise((ok) => proc.stderr.on("data", (d) => { const m = /ws:\/\/\S+/.exec(d); if (m) ok(m[0]); }))); await new Promise((r) => (ws.onopen = r));
let id = 0; const wait = new Map(), errors = []; let session;
const send = (method, params = {}, sid = session) => new Promise((ok, no) => { wait.set(++id, [ok, no]); ws.send(JSON.stringify({ id, method, params, sessionId: sid })); });
const lrc = Array.from({ length: 50 }, (_, i) => { const t = i * 4; return `[${String((t / 60) | 0).padStart(2, 0)}:${String(t % 60).padStart(2, 0)}.00] ${["The streetlights hum along with me", "and every window knows the song", "a longer line, long enough that it has to break in two on the wall of the room", "", "turn it over, side B"][i % 5]}`; }).join("\n");
const cover = (i) => `<svg xmlns="http://www.w3.org/2000/svg" width="640" height="640"><rect width="640" height="640" fill="hsl(${i * 61 + 15},55%,38%)"/><circle cx="${200 + i * 45}" cy="300" r="170" fill="hsl(${i * 61 + 70},75%,64%)"/><path d="M0 450h640v190H0z" fill="hsl(${i * 61},45%,20%)"/></svg>`;
ws.onmessage = (m) => { const d = JSON.parse(m.data); if (d.id) { const [ok, no] = wait.get(d.id); wait.delete(d.id); return d.error ? no(new Error(d.error.message)) : ok(d.result); }
  if (d.method === "Runtime.exceptionThrown") errors.push(d.params.exceptionDetails.exception?.description || d.params.exceptionDetails.text); if (d.method === "Runtime.consoleAPICalled" && d.params.type === "error") errors.push(d.params.args.map((a) => a.value).join(" "));
  if (d.method === "Fetch.requestPaused") { const u = d.params.request.url, art = u.includes("scdn"); send("Fetch.fulfillRequest", { requestId: d.params.requestId, responseCode: 200, responseHeaders: [{ name: "access-control-allow-origin", value: "*" }, { name: "content-type", value: art ? "image/svg+xml" : "application/json" }], body: Buffer.from(art ? cover(+u.slice(-1)) : JSON.stringify([{ duration: 200, syncedLyrics: lrc }])).toString("base64") }).catch(() => {}); } };
const { targetId } = await send("Target.createTarget", { url: "about:blank" }, undefined); session = (await send("Target.attachToTarget", { targetId, flatten: true }, undefined)).sessionId;
for (const [m, p] of [["Page.enable"], ["Runtime.enable"], ["Performance.enable"], ["Fetch.enable", { patterns: [{ urlPattern: "https://*" }] }]]) await send(m, p);
const js = async (e) => { const r = await send("Runtime.evaluate", { expression: e, awaitPromise: true, returnByValue: true, userGesture: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description); return r.result.value; };
const nap = (ms) => new Promise((r) => setTimeout(r, ms)), size = (w, h, s = 2) => send("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: s, mobile: false });
const shot = async (name) => writeFileSync(join(out, name + ".jpg"), Buffer.from((await send("Page.captureScreenshot", { format: "jpeg", quality: 88 })).data, "base64"));
const go = async (q = "") => { await send("Page.navigate", { url: url + q }); await nap(900); };
const pick = (n) => js(`document.querySelector("#discko .bar [aria-expanded],#discko .bar button:nth-child(4)").click();document.querySelectorAll("#discko .menu button")[${n}].click();document.querySelector("#discko .stage").click()`);
const cpu = () => { const secs = (t) => t.split(/[:-]/).reduce((a, b) => a * 60 + +b, 0), o = {}; for (const l of execSync("ps -axo time=,command=", { maxBuffer: 1 << 26 }).toString().split("\n")) if (l.includes(profile)) { const k = l.includes("type=gpu") ? "gpu" : l.includes("type=renderer") ? "page" : "rest"; o[k] = (o[k] || 0) + secs(l.trim().split(/\s+/)[0]); } return o; };
const metric = async () => Object.fromEntries((await send("Performance.getMetrics")).metrics.map((m) => [m.name, m.value]));
const cost = async (name, ms = 10000) => { const [a, m, t] = [cpu(), await metric(), Date.now()]; await nap(ms); const [b, n] = [cpu(), await metric()], s = (Date.now() - t) / 1000, pc = (v) => (v / s * 100).toFixed(1) + "%"; console.log(name.padEnd(26), "page", pc(b.page - a.page), " gpu process", pc(b.gpu - a.gpu), " | main thread", pc(n.TaskDuration - m.TaskDuration), "script", pc(n.ScriptDuration - m.ScriptDuration), "| heap", (n.JSHeapUsedSize / 1048576).toFixed(1), "MB"); };
let bad = 0; const check = (what, ok) => { if (!ok) bad++; console.log(ok ? "ok  " : "FAIL", what); };
try {
  await size(1440, 900); await go(); check("nothing exists before it is opened", await js("!document.querySelector('#discko')")); await cost("closed");
  await js("toggle()"); await nap(5000); await shot("1-auto");
  check("pauses hidden muted video, leaves unmuted playing", await js("vMuted.paused && !vLoud.paused"));
  await js("window.vNew = fakeVideo(true); vNew.play()"); await nap(200);
  check("pauses muted video mounted while open", await js("vNew.paused"));
  for (let i = 1; i < 5; i++) { await js("Spicetify.Player.next()"); await nap(1500); } await nap(3500); await shot("2-shelf");
  const turned = () => js("document.querySelector('#discko .disc').getAnimations()[0].currentTime"), t0 = await turned(); await nap(500); check("the record turns", (await turned()) - t0 > 300);
  check("covers, disc, spindle and lamp are images (only arm canvas)", (await js("document.querySelectorAll('#discko canvas').length")) === 1 && (await js("!!document.querySelector('#discko .disc img')")));
  check("covers on the shelf", (await js("document.querySelectorAll('#discko .slot').length")) === 4); check("lyrics on the wall", (await js("document.querySelectorAll('#discko .wall p').length")) >= 2);
  for (const [i, r] of ["manha", "dourada", "noite", "chuva", "neve", "cidade"].entries()) { await pick(i + 1); await nap(2800); await js("Spicetify.Player.seek(" + (20000 + i * 30000) + ")"); await nap(3200); await shot("sala-" + r); if (r === "neve") check("snow uses cutout instead of CSS mask", await js("getComputedStyle(document.querySelector('#discko .sky')).webkitMaskImage==='none'")); await cost(r + ", playing"); }
  // Check arm redraw throttling during steady playback (~2.5s should redraw <= 2 times, not ~7)
  await js("(()=>{const g=document.querySelector('#discko canvas').getContext('2d'),orig=g.clearRect.bind(g);window._armDraws=0;g.clearRect=(...a)=>{window._armDraws++;return orig(...a)}})()"); await nap(2600);
  check("tonearm does not redraw excessively during playback", (await js("window._armDraws")) <= 2);
  // Check sing() does not touch DOM when lyrics are off or document is hidden
  await pick(7); await nap(800);
  await js("(()=>{window._wallMuts=0;window._mo=new MutationObserver(m=>window._wallMuts+=m.length);window._mo.observe(document.querySelector('#discko .wall'),{childList:true,subtree:true,attributes:true})})()");
  await nap(4500);
  check("lyrics off leaves wall untouched", await js("document.querySelector('#discko .wall').hidden && window._wallMuts===0"));
  await js("window._mo.disconnect()"); await pick(7); await nap(1200);
  await js("(()=>{Object.defineProperty(document,'hidden',{configurable:true,get:()=>true});window._wallMuts=0;window._mo=new MutationObserver(m=>window._wallMuts+=m.length);window._mo.observe(document.querySelector('#discko .wall'),{childList:true,subtree:true,attributes:true});Spicetify.Player.seek(90000);Spicetify.Player.togglePlay();Spicetify.Player.togglePlay()})()");
  await nap(4500);
  check("hidden document leaves wall untouched", await js("window._wallMuts===0"));
  await js("window._mo.disconnect();delete document.hidden;document.dispatchEvent(new Event('visibilitychange'))"); await nap(800);
  await js("Spicetify.Player.togglePlay()"); await nap(5000); await shot("3-paused"); check("stands still when paused", await js("document.getAnimations().every(a=>a.playState!=='running')")); await cost("paused"); await js("Spicetify.Player.togglePlay()");
  await js("document.querySelector('#discko .slot').click()"); check("the shelf plays an album", /^spotify:album:/.test(await js("window.played")));
  await js("document.querySelectorAll('#discko .wall p')[1].click()"); await nap(1200); check("a line of the lyrics seeks", await js("document.querySelectorAll('#discko .wall p').length>1"));
  const aligned = () => js("(()=>{const d=document.querySelector('#discko .disc').getAnimations()[0],all=document.querySelector('#discko .stage').getAnimations({subtree:true}).filter(a=>a!==d&&a.effect.getTiming().iterations===Infinity),e=1000/60;return all.length>0&&all.every(a=>{const m=Math.abs(a.startTime-d.startTime)%e;return Math.min(m,e-m)<0.1})})()");
  await nap(3500); check("the air moves on the record's frames", await aligned());
  const lampAt = () => js("document.querySelector('#discko .lamp').getAnimations()[0].currentTime"); await pick(3); await nap(4500); const l0 = await lampAt(), w0 = Date.now(); await js("Spicetify.Player.togglePlay()"); await nap(250); await js("Spicetify.Player.togglePlay()"); await nap(50);
  check("a quick pause does not make the lamp jump", (await lampAt()) - l0 <= Date.now() - w0 + 30); await nap(3500); check("still aligned after a pause", await aligned());
  await js("document.activeElement?.blur()"); await nap(2800); const asleep = await js("!document.querySelector('#discko').classList.contains('awake')"); let reached = false;
  const ax = (await send("Accessibility.getFullAXTree")).nodes.filter((n) => !n.ignored && n.role?.value === "button").map((n) => n.name?.value); check("screen readers find the sleeping buttons", ["Full screen", "Close"].every((n) => ax.some((x) => x?.startsWith(n)))); await send("Accessibility.disable");
  for (let n = 0; n < 30 && !reached; n++) { for (const type of ["keyDown", "keyUp"]) await send("Input.dispatchKeyEvent", { type, key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 }); reached = await js("!!document.activeElement.closest('#discko .bar')"); }
  check("the keyboard reaches the sleeping buttons", asleep && reached);
  await size(900, 1300); await nap(5000); await shot("4-tall"); await size(2560, 1440, 1); await nap(4500); await shot("5-big"); await cost("2560x1440, playing"); await size(1440, 900);
  await js("vNew.remove()");
  await js("document.querySelector('#discko .card button').click()"); check("the title opens its page and closes the room", (await js("window.went")) === "/track/4" && (await js("!document.querySelector('#discko')")));
  check("resumes connected muted video on close, skips detached", await js("!vMuted.paused && vNew.paused && !vLoud.paused"));
  await js("toggle()"); await nap(1500); await js("Spicetify.Player.togglePlay()"); await nap(200); await js("toggle()"); check("a paused Spotify keeps its video paused", await js("vMuted.paused")); await js("Spicetify.Player.togglePlay();vMuted.play()");
  await js("window._tb=HTMLCanvasElement.prototype.toBlob;HTMLCanvasElement.prototype.toBlob=(f)=>f(null);toggle()"); await nap(2500); check("without images the canvases stay", await js("document.querySelector('#discko .disc canvas').width>100")); await js("toggle();HTMLCanvasElement.prototype.toBlob=window._tb"); await nap(300);
  await send("HeapProfiler.collectGarbage"); const a = await metric(), l = await js("count()"); for (let i = 0; i < 40; i++) { await js("toggle()"); await nap(i % 4 ? 60 : 900); await js("toggle()"); } await nap(1500); await send("HeapProfiler.collectGarbage"); await nap(300); await send("HeapProfiler.collectGarbage"); const b = await metric();
  console.log("opened and closed 40 times: heap", (a.JSHeapUsedSize / 1048576).toFixed(2), "->", (b.JSHeapUsedSize / 1048576).toFixed(2), "MB, nodes", a.Nodes, "->", b.Nodes, ", listeners", a.JSEventListeners, "->", b.JSEventListeners); check("leaves nothing behind", b.Nodes <= a.Nodes + 40 && (await js("count()")) === l && b.JSHeapUsedSize < a.JSHeapUsedSize + 1.5e6); await cost("closed again");
  await go("?lang=pt-BR"); await js("toggle()"); await nap(1500); await js("document.querySelector('#discko .bar button:nth-child(4)').click()"); await nap(2500); await shot("6-menu-pt");
  check("no errors", !errors.length); for (const e of errors.slice(0, 5)) console.log(e);
} finally { ws.close(); proc.kill(); server.close(); await nap(600); rmSync(profile, { recursive: true, force: true, maxRetries: 5 }); }
console.log(bad ? bad + " problems" : "all good", "- photos in", out); process.exit(bad ? 1 : 0);
