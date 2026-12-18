#!/usr/bin/env node
// Local visual/contract QA for the static /ui/ shell served by a pinned rowser binary.
// Node stdlib only. Starts an isolated relay (ephemeral loopback port, never 19988) and a
// private-profile headless Chrome, captures screenshots, and measures DOM, contrast,
// focus, overflow, JS-off, console/CSP, network, storage and form invariants.
// Writes only to --out (artifacts) plus a temporary isolated root beside it, removed at end.
// Usage: node scripts/ui-visual-qa.mjs --bin <rowser> --chrome <chrome> --out <artifacts-dir>
import { spawn, spawnSync } from "node:child_process"
import crypto from "node:crypto"
import fs from "node:fs"
import http from "node:http"
import net from "node:net"
import path from "node:path"

const LIVE_PORT = 19988
const LIVE_PID = 558
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
const sha256 = (buf) => crypto.createHash("sha256").update(buf).digest("hex")

function parseArgs(argv) {
  const out = { bin: process.env.ROWSER_BIN || "", chrome: process.env.ROWSER_CHROME || "", outDir: "" }
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i]
    if (a === "--bin") out.bin = argv[++i] || ""
    else if (a.startsWith("--bin=")) out.bin = a.slice(6)
    else if (a === "--chrome") out.chrome = argv[++i] || ""
    else if (a.startsWith("--chrome=")) out.chrome = a.slice(9)
    else if (a === "--out") out.outDir = argv[++i] || ""
    else if (a.startsWith("--out=")) out.outDir = a.slice(6)
    else if (a === "--help" || a === "-h") {
      console.log("Usage: node scripts/ui-visual-qa.mjs --bin <rowser> --chrome <chrome> --out <artifacts-dir>")
      process.exit(0)
    } else throw new Error(`unknown argument: ${a}`)
  }
  return out
}

// ---------- process / port helpers ----------
function procExists(pid) {
  try { process.kill(pid, 0); return true } catch { return false }
}
function procGroupPids(pgid) {
  const pids = []
  for (const name of fs.readdirSync("/proc")) {
    if (!/^\d+$/.test(name)) continue
    try {
      const stat = fs.readFileSync(`/proc/${name}/stat`, "utf8")
      const parts = stat.slice(stat.lastIndexOf(")") + 2).split(" ")
      if (Number(parts[2]) === pgid) pids.push(Number(name))
    } catch {}
  }
  return pids
}
function pidsMatching(needle) {
  const pids = []
  for (const name of fs.readdirSync("/proc")) {
    if (!/^\d+$/.test(name)) continue
    try {
      const cmd = fs.readFileSync(`/proc/${name}/cmdline`, "utf8")
      if (cmd.includes(needle)) pids.push(Number(name))
    } catch {}
  }
  return pids
}
function countChromeGlobal() {
  let n = 0
  for (const name of fs.readdirSync("/proc")) {
    if (!/^\d+$/.test(name)) continue
    try {
      const comm = fs.readFileSync(`/proc/${name}/comm`, "utf8").trim()
      if (comm.startsWith("chrome") || comm.startsWith("chromium") || comm.startsWith("google-chrome")) n++
    } catch {}
  }
  return n
}
function freePort(exclude) {
  return new Promise((resolve, reject) => {
    const tryOnce = () => {
      const srv = net.createServer()
      srv.listen(0, "127.0.0.1", () => {
        const { port } = srv.address()
        srv.close(() => (port === LIVE_PORT || exclude.includes(port) ? tryOnce() : resolve(port)))
      })
      srv.on("error", reject)
    }
    tryOnce()
  })
}
function portClosed(port, timeoutMs = 600) {
  return new Promise((resolve) => {
    const sock = net.connect({ host: "127.0.0.1", port })
    const done = (v) => { try { sock.destroy() } catch {} resolve(v) }
    sock.setTimeout(timeoutMs, () => done(true))
    sock.on("connect", () => done(false))
    sock.on("error", () => done(true))
  })
}
async function waitGroupGone(pgid, timeoutMs) {
  const deadline = Date.now() + timeoutMs
  while (Date.now() < deadline) {
    if (procGroupPids(pgid).length === 0) return true
    await sleep(50)
  }
  return procGroupPids(pgid).length === 0
}
async function terminateGroup(child, pgid, extraMatch) {
  let termSent = false, killSent = false
  try { process.kill(-pgid, "SIGTERM"); termSent = true } catch {}
  let gone = await waitGroupGone(pgid, 5000)
  if (!gone) {
    try { process.kill(-pgid, "SIGKILL"); killSent = true } catch {}
    gone = await waitGroupGone(pgid, 3000)
  }
  let extraKilled = 0
  if (extraMatch) {
    for (const p of pidsMatching(extraMatch)) { try { process.kill(p, "SIGTERM") } catch {} }
    await sleep(200)
    for (const p of pidsMatching(extraMatch)) { try { process.kill(p, "SIGKILL"); extraKilled++ } catch {} }
  }
  const deadline = Date.now() + 1500
  while (child && Date.now() < deadline && child.exitCode === null && child.signalCode === null) await sleep(30)
  return { termSent, killSent, groupGone: gone && procGroupPids(pgid).length === 0, remainingGroupPids: procGroupPids(pgid).length, extraKilled }
}
async function waitUntil(what, timeoutMs, probe, intervalMs = 100) {
  const deadline = Date.now() + timeoutMs
  let last = ""
  while (Date.now() < deadline) {
    try { const v = await probe(); if (v) return v } catch (e) {
      last = String(e?.message ?? e).slice(0, 200)
      if (last.includes("FATAL:")) throw new Error(last)
    }
    await sleep(intervalMs)
  }
  throw new Error(`timed out waiting for ${what}${last ? ` (${last})` : ""}`)
}
function httpReq(port, method, reqPath, timeoutMs = 5000) {
  return new Promise((resolve, reject) => {
    const req = http.request({ hostname: "127.0.0.1", port, path: reqPath, method, headers: { Host: `127.0.0.1:${port}` } }, (res) => {
      const chunks = []
      res.on("data", (c) => chunks.push(c))
      res.on("end", () => {
        const headers = {}
        for (const [k, v] of Object.entries(res.headers)) headers[k.toLowerCase()] = Array.isArray(v) ? v.join(", ") : String(v ?? "")
        resolve({ status: res.statusCode ?? 0, headers, body: Buffer.concat(chunks) })
      })
    })
    req.setTimeout(timeoutMs, () => req.destroy(new Error("http timeout")))
    req.on("error", reject)
    req.end()
  })
}
// ---------- contrast (WCAG 2.x relative luminance) ----------
function parseRgb(s) {
  const m = /rgba?\(([^)]+)\)/.exec(s || "")
  if (!m) return null
  const parts = m[1].split(",").map((x) => parseFloat(x))
  return { r: parts[0], g: parts[1], b: parts[2], a: parts[3] === undefined ? 1 : parts[3] }
}
function luminance({ r, g, b }) {
  const f = (v) => { const c = v / 255; return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4) }
  return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)
}
function contrastRatio(fgS, bgS) {
  const fg = parseRgb(fgS), bg = parseRgb(bgS)
  if (!fg || !bg) return null
  const l1 = luminance(fg), l2 = luminance(bg)
  return Math.round(((Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05)) * 100) / 100
}
function scoreSamples(samples) {
  return samples.map((s) => {
    const ratio = contrastRatio(s.color, s.effectiveBg)
    const size = parseFloat(s.fontSize) || 0
    const weight = parseInt(s.fontWeight, 10) || 400
    const large = size >= 24 || (size >= 18.66 && weight >= 700)
    const threshold = large ? 3 : 4.5
    return { ...s, ratio, largeText: large, aaThreshold: threshold, aaPass: ratio === null ? null : ratio >= threshold }
  })
}
// ---------- minimal CDP client (stdlib WebSocket) ----------
class Cdp {
  constructor(ws) {
    this.ws = ws; this.nextId = 1; this.pending = new Map(); this.listeners = new Set(); this.closed = false
    ws.addEventListener("message", (event) => {
      const msg = JSON.parse(String(event.data))
      if (typeof msg.id === "number") {
        const entry = this.pending.get(msg.id)
        if (!entry) return
        this.pending.delete(msg.id); clearTimeout(entry.timer)
        if (msg.error) entry.reject(new Error(msg.error.message))
        else entry.resolve(msg.result)
      } else for (const l of this.listeners) l(msg)
    })
    ws.addEventListener("close", () => {
      this.closed = true
      for (const [, e] of this.pending) { clearTimeout(e.timer); e.reject(new Error("CDP closed")) }
      this.pending.clear()
    })
  }
  static async connect(timeoutMs, port) {
    const version = await fetch(`http://127.0.0.1:${port}/json/version`, { signal: AbortSignal.timeout(timeoutMs) }).then((r) => r.json())
    const ws = new WebSocket(version.webSocketDebuggerUrl)
    await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error("CDP connect timeout")), timeoutMs)
      ws.addEventListener("open", () => { clearTimeout(timer); resolve() }, { once: true })
      ws.addEventListener("error", () => { clearTimeout(timer); reject(new Error("CDP connect failed")) }, { once: true })
    })
    return new Cdp(ws)
  }
  send(method, params = {}, sessionId, timeoutMs = 15000) {
    const id = this.nextId++
    return new Promise((resolve, reject) => {
      if (this.closed) return reject(new Error("CDP closed"))
      const timer = setTimeout(() => { this.pending.delete(id); reject(new Error(method + " timed out")) }, timeoutMs)
      this.pending.set(id, { resolve, reject, timer })
      this.ws.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }))
    })
  }
  on(listener) { this.listeners.add(listener); return () => this.listeners.delete(listener) }
  close() { try { this.ws.close() } catch {} }
}
// ---------- page-side expressions ----------
const STATE_EXPR = `(() => {
  const views = ['handoff','hunts','vault','settings'];
  const vis = (id) => { const s = document.getElementById(id); return !!(s && !s.hidden && getComputedStyle(s).display !== 'none'); };
  const navLinks = [...document.querySelectorAll('header nav a')].map((a) => {
    const r = a.getBoundingClientRect(); const cs = getComputedStyle(a);
    return { href: a.getAttribute('href'), text: (a.textContent || '').trim(), current: a.getAttribute('aria-current') === 'page',
      width: Math.round(r.width), height: Math.round(r.height), top: Math.round(r.top), bottom: Math.round(r.bottom),
      position: cs.position, display: cs.display };
  });
  const nav = document.querySelector('header nav');
  const nr = nav ? nav.getBoundingClientRect() : null; const ncs = nav ? getComputedStyle(nav) : null;
  const header = document.querySelector('body > header'); const hcs = header ? getComputedStyle(header) : null;
  const active = document.activeElement;
  const details = [...document.querySelectorAll('details')];
  const huntsBtn = [...document.querySelectorAll('#hunts button')].find((b) => (b.textContent || '').trim() === '→ Hunt');
  const out = {
    hash: location.hash, title: document.title,
    visibleSections: views.filter(vis),
    currentLinks: navLinks.filter((l) => l.current).map((l) => l.href),
    navLinks, navRect: nr ? { top: Math.round(nr.top), bottom: Math.round(nr.bottom), height: Math.round(nr.height), width: Math.round(nr.width) } : null,
    navPosition: ncs ? ncs.position : null, navDisplay: ncs ? ncs.display : null,
    navPaddingBottom: ncs ? ncs.paddingBottom : null, bodyPaddingBottom: getComputedStyle(document.body).paddingBottom,
    headerPosition: hcs ? hcs.position : null,
    innerWidth: window.innerWidth, innerHeight: window.innerHeight,
    docScrollWidth: document.documentElement.scrollWidth, bodyScrollWidth: document.body.scrollWidth,
    overflowX: document.documentElement.scrollWidth > window.innerWidth || document.body.scrollWidth > window.innerWidth,
    detailsTotal: details.length, detailsOpen: details.filter((d) => d.open).length,
    activeElement: active ? { tag: active.tagName, id: active.id || null, href: active.getAttribute ? active.getAttribute('href') : null, text: (active.textContent || '').trim().slice(0, 40) } : null,
    bodyTextLength: (document.body.innerText || '').length,
    huntsH1: (document.getElementById('hunts-title')?.textContent || '').trim(),
    huntButton: huntsBtn ? { text: (huntsBtn.textContent || '').trim(), disabled: huntsBtn.disabled, ariaDisabled: huntsBtn.getAttribute('aria-disabled'), describedBy: huntsBtn.getAttribute('aria-describedby'), note: (document.getElementById(huntsBtn.getAttribute('aria-describedby') || '')?.textContent || '').trim() } : null,
    visibleH1: (() => { const h = [...document.querySelectorAll('section:not([hidden]) h1')].find((e) => getComputedStyle(e).display !== 'none' && e.getClientRects().length); return h ? (h.textContent || '').trim() : null; })(),
    colorScheme: getComputedStyle(document.documentElement).colorScheme || null,
    prefersDark: matchMedia('(prefers-color-scheme: dark)').matches,
    prefersReducedMotion: matchMedia('(prefers-reduced-motion: reduce)').matches,
  };
  return out;
})()`
const SECURITY_EXPR = `(async () => {
  const idb = indexedDB.databases ? await indexedDB.databases().catch(() => 'error') : null;
  const cacheKeys = ('caches' in window) ? await caches.keys().catch(() => 'error') : null;
  const swRegs = (navigator.serviceWorker && navigator.serviceWorker.getRegistrations) ? await navigator.serviceWorker.getRegistrations() : [];
  return {
    localStorageLength: localStorage.length, sessionStorageLength: sessionStorage.length,
    cookie: document.cookie,
    indexedDBDatabases: idb, cachesKeys: cacheKeys, serviceWorkerRegistrations: swRegs.length,
    formsOrInputs: document.querySelectorAll('form,input,textarea,select').length,
    embeds: document.querySelectorAll('iframe,object,embed,progress,meter').length,
    inlineScripts: [...document.querySelectorAll('script')].filter((s) => !s.src).length,
    scriptsTotal: document.scripts.length,
    styleTags: document.querySelectorAll('style').length,
    styleAttrs: document.querySelectorAll('[style]').length,
    eventHandlerAttrs: [...document.querySelectorAll('*')].filter((el) => [...el.attributes].some((a) => /^on/i.test(a.name))).length,
    externalRefs: [...document.querySelectorAll('[src],[href]')].map((e) => e.getAttribute('src') || e.getAttribute('href') || '').filter((u) => /^(?:https?:)?\\/\\//i.test(u)),
    allButtonsDisabled: [...document.querySelectorAll('button')].every((b) => b.disabled && b.getAttribute('aria-disabled') === 'true'),
    buttonsTotal: document.querySelectorAll('button').length,
  };
})()`
const SAMPLES_EXPR = `(() => {
  const parse = (s) => { const m = /rgba?\\(([^)]+)\\)/.exec(s || ''); if (!m) return null; const p = m[1].split(',').map(Number); return { r: p[0], g: p[1], b: p[2], a: p[3] === undefined ? 1 : p[3] }; };
  const effBg = (el) => {
    const layers = []; let cur = el;
    while (cur && cur !== document.documentElement) { layers.push(getComputedStyle(cur).backgroundColor); cur = cur.parentElement; }
    if (document.documentElement) layers.push(getComputedStyle(document.documentElement).backgroundColor);
    let acc = { r: 255, g: 255, b: 255, a: 1 };
    for (let i = layers.length - 1; i >= 0; i--) {
      const c = parse(layers[i]); if (!c) continue;
      acc = { r: c.r * c.a + acc.r * (1 - c.a), g: c.g * c.a + acc.g * (1 - c.a), b: c.b * c.a + acc.b * (1 - c.a), a: 1 };
    }
    return 'rgb(' + Math.round(acc.r) + ', ' + Math.round(acc.g) + ', ' + Math.round(acc.b) + ')';
  };
  const visible = (el) => {
    if (!el || el.getClientRects().length === 0) return false;
    for (let cur = el; cur && cur !== document.documentElement; cur = cur.parentElement) {
      const cs = getComputedStyle(cur);
      if (cs.display === 'none' || cs.visibility === 'hidden') return false;
    }
    return true;
  };
  const pick = (sel) => [...document.querySelectorAll(sel)].find(visible) || null;
  const info = (label, el) => {
    if (!el) return null;
    const cs = getComputedStyle(el);
    return { label, tag: el.tagName, text: (el.textContent || '').trim().replace(/\\s+/g, ' ').slice(0, 48),
      color: cs.color, effectiveBg: effBg(el), backgroundColor: cs.backgroundColor,
      fontSize: cs.fontSize, fontWeight: cs.fontWeight };
  };
  const specs = [
    ['skip-link', 'a[href="#main"]'], ['brand', 'header > a'],
    ['nav-current', 'header nav a[aria-current="page"]'], ['nav-other', 'header nav a:not([aria-current="page"])'],
    ['pilot-badge', 'header > p'], ['notice', 'main > p'],
    ['visible-h1', 'section:not([hidden]) h1'], ['visible-h2', 'section:not([hidden]) h2'],
    ['visible-small', 'section:not([hidden]) small'], ['visible-button', 'section:not([hidden]) button'],
    ['visible-summary', 'section:not([hidden]) summary'], ['footer', 'footer'],
    ['preview-label', '[data-preview] > p:first-of-type'],
  ];
  return specs.map(([label, sel]) => info(label, pick(sel))).filter(Boolean);
})()`
const FOCUS_EXPR = `(() => {
  const a = document.activeElement;
  if (!a) return null;
  const cs = getComputedStyle(a); const r = a.getBoundingClientRect();
  let fv = null; try { fv = a.matches(':focus-visible'); } catch {}
  return { tag: a.tagName, id: a.id || null, href: a.getAttribute ? a.getAttribute('href') : null,
    text: (a.textContent || '').trim().slice(0, 40), top: Math.round(r.top), height: Math.round(r.height),
    outlineStyle: cs.outlineStyle, outlineWidth: cs.outlineWidth, outlineColor: cs.outlineColor, isFocusVisible: fv };
})()`

async function main() {
  const args = parseArgs(process.argv.slice(2))
  if (!args.bin || !args.chrome || !args.outDir) throw new Error("--bin, --chrome and --out are required")
  for (const [label, p] of [["bin", args.bin], ["chrome", args.chrome]]) {
    if (!fs.existsSync(p)) throw new Error(`${label} not found: ${p}`)
  }
  const outDir = path.resolve(args.outDir)
  fs.mkdirSync(outDir, { recursive: true, mode: 0o700 })
  const runRoot = fs.mkdtempSync(path.join(path.dirname(outDir), ".ui-visual-qa-run-"))
  const results = {
    startedAt: new Date().toISOString(),
    bin: { sha256: sha256(fs.readFileSync(args.bin)), bytes: fs.statSync(args.bin).size },
    axe: { present: false, detail: "checked PATH executables and local node_modules; none found (see detail)" },
    livePid558AliveBefore: procExists(LIVE_PID),
    chromeGlobalBefore: countChromeGlobal(),
    checks: {}, screenshots: [], routes: {}, samples: {}, cleanup: {},
    error: null,
  }
  // axe/pa11y presence (measured search, stdlib only)
  {
    const hits = []
    for (const dir of (process.env.PATH || "").split(":").filter(Boolean)) {
      for (const name of ["axe", "pa11y"]) if (fs.existsSync(path.join(dir, name))) hits.push(`${name} in PATH:${dir}`)
    }
    for (const cand of ["node_modules/axe-core", "node_modules/@axe-core", "node_modules/pa11y"]) {
      if (fs.existsSync(path.join(process.cwd(), cand))) hits.push(cand)
    }
    results.axe = hits.length
      ? { present: true, detail: hits.join("; ") }
      : { present: false, detail: "no axe/pa11y executable in PATH and no axe-core/pa11y package in cwd node_modules at run time; no automated axe/WCAG crawl claimed" }
  }
  let secret = ""
  const scrub = (s) => (secret ? String(s).split(secret).join("[redacted]") : String(s))
  let relay = null, chrome = null, relayPort = 0, debugPort = 0
  const isolatedEnv = (port, extra = {}) => ({
    PATH: "/usr/bin:/bin", LANG: "C.UTF-8",
    HOME: path.join(runRoot, "home"), USERPROFILE: path.join(runRoot, "home"),
    XDG_CONFIG_HOME: path.join(runRoot, "config"), XDG_DATA_HOME: path.join(runRoot, "data"),
    XDG_STATE_HOME: path.join(runRoot, "state"), XDG_CACHE_HOME: path.join(runRoot, "cache"),
    OPENCODE_BROWSER_HOME: path.join(runRoot, "browse"),
    OPENCODE_BROWSER_PORT: String(port),
    OPENCODE_BROWSER_AUTO_UPDATE: "off", OPENCODE_BROWSER_UPDATE_CHECK: "0",
    OPENCODE_BROWSER_AUTOSTART: "0", OPENCODE_BROWSER_FIREFOX_DISCOVERY: "0",
    TMPDIR: path.join(runRoot, "tmp"), ...extra,
  })
  const spawnLogged = (cmd, argv, logPath, env) => {
    fs.mkdirSync(path.dirname(logPath), { recursive: true, mode: 0o700 })
    const fd = fs.openSync(logPath, "a", 0o600)
    const child = spawn(cmd, argv, { env, stdio: ["ignore", fd, fd], detached: true })
    try { fs.closeSync(fd) } catch {}
    return child
  }
  try {
    for (const sub of ["home", "config", "data", "state", "cache", "browse", "tmp", "logs"]) {
      fs.mkdirSync(path.join(runRoot, sub), { recursive: true, mode: 0o700 })
    }
    // ---- isolated relay ----
    relayPort = await freePort([])
    if (relayPort === LIVE_PORT) throw new Error("refusing live port 19988")
    const relayLog = path.join(runRoot, "logs", "relay.log")
    const relayChild = spawnLogged(args.bin, ["serve"], relayLog, isolatedEnv(relayPort))
    relay = { child: relayChild, pgid: relayChild.pid ?? 0, port: relayPort, logPath: relayLog }
    if (!relay.pgid) throw new Error("relay did not spawn")
    const version = await waitUntil("isolated relay /version", 15000, async () => {
      if (relayChild.exitCode !== null) throw new Error(`FATAL: relay exited early code=${relayChild.exitCode}`)
      const res = await httpReq(relayPort, "GET", "/version", 1200).catch(() => null)
      if (!res || res.status !== 200) return undefined
      const j = JSON.parse(res.body.toString("utf8"))
      return j && jPVersion(j) ? j : undefined
    }, 100)
    function jPVersion(j) { return !!j.version }
    results.relay = {
      port: relayPort, pid: relay.pgid, version: version.version, runtime: version.runtime,
      extensionProtocol: version.extensionProtocol ?? null,
      pidMatchesSpawn: Number(version.pid) === relay.pgid, pidIsLive558: Number(version.pid) === LIVE_PID,
    }
    const tokenPath = path.join(runRoot, "browse", "relay-token")
    await waitUntil("relay-token", 10000, async () => (fs.existsSync(tokenPath) ? true : undefined), 50)
    secret = fs.readFileSync(tokenPath, "utf8").trim()
    if (!secret) throw new Error("empty relay token")
    results.relay.tokenMode600 = (fs.statSync(tokenPath).mode & 0o777) === 0o600
    results.relay.tokenLength = secret.length

    // ---- HTTP contract (loopback self only) ----
    const uiRes = await httpReq(relayPort, "GET", "/ui/")
    const headerKeys = ["content-type", "content-security-policy", "x-frame-options", "x-content-type-options", "referrer-policy", "etag", "cache-control", "set-cookie"]
    const uiHeaders = {}
    for (const k of headerKeys) uiHeaders[k] = uiRes.headers[k] ?? null
    results.http = { status: uiRes.status, bytes: uiRes.body.length, sha256: sha256(uiRes.body), headers: uiHeaders }
    const headRes = await httpReq(relayPort, "HEAD", "/ui/")
    const redirRes = await httpReq(relayPort, "GET", "/ui")
    results.http.headStatus = headRes.status
    results.http.redirect = { status: redirRes.status, location: redirRes.headers.location ?? null }

    // ---- headless Chrome (private profile) ----
    const profileDir = path.join(runRoot, "profile")
    fs.mkdirSync(path.join(profileDir, "Default"), { recursive: true, mode: 0o700 })
    fs.writeFileSync(path.join(profileDir, "Default", "Preferences"), JSON.stringify({ extensions: { ui: { developer_mode: true } } }))
    debugPort = await freePort([relayPort])
    const chromeArgs = [
      "--headless=new", "--no-sandbox", "--disable-dev-shm-usage",
      `--user-data-dir=${profileDir}`,
      `--remote-debugging-port=${debugPort}`, "--remote-debugging-address=127.0.0.1",
      "--no-first-run", "--no-default-browser-check", "--password-store=basic", "--use-mock-keychain",
      "--disable-background-networking", "--disable-component-update", "--disable-extensions",
      "--window-size=1440,900",
      "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE localhost, EXCLUDE 127.0.0.1",
      "about:blank",
    ]
    const chromeLog = path.join(runRoot, "logs", "chrome.log")
    const chromeChild = spawnLogged(args.chrome, chromeArgs, chromeLog, isolatedEnv(debugPort))
    chrome = { child: chromeChild, pgid: chromeChild.pid ?? 0, profileDir, debugPort, logPath: chromeLog }
    if (!chrome.pgid) throw new Error("chrome did not spawn")
    const cdp = await waitUntil("Chrome debugging port", 30000, async () => {
      if (chromeChild.exitCode !== null) throw new Error(`FATAL: chrome exited early code=${chromeChild.exitCode}`)
      try { return await Cdp.connect(2000, debugPort) } catch { return undefined }
    }, 200)
    chrome.cdp = cdp
    const bv = await cdp.send("Browser.getVersion")
    results.chrome = { product: bv.product ?? null, protocolVersion: bv.protocolVersion ?? null, debugPort, pid: chrome.pgid }

    const base = `http://127.0.0.1:${relayPort}`
    const attachPage = async () => {
      const { targetId } = await cdp.send("Target.createTarget", { url: "about:blank" })
      const { sessionId } = await cdp.send("Target.attachToTarget", { targetId, flatten: true })
      await cdp.send("Page.enable", {}, sessionId)
      await cdp.send("Runtime.enable", {}, sessionId)
      await cdp.send("Log.enable", {}, sessionId).catch(() => undefined)
      await cdp.send("Network.enable", {}, sessionId).catch(() => undefined)
      await cdp.send("Emulation.setFocusEmulationEnabled", { enabled: true }, sessionId).catch(() => undefined)
      await cdp.send("Target.activateTarget", { targetId }).catch(() => undefined)
      await cdp.send("Page.bringToFront", {}, sessionId).catch(() => undefined)
      const events = { requests: [], responses: [], failures: [], exceptions: [], consoleErrors: [], logEntries: [], websocketCreated: 0 }
      const off = cdp.on((msg) => {
        if (msg.sessionId !== sessionId) return
        const p = msg.params ?? {}
        if (msg.method === "Network.requestWillBeSent") events.requests.push({ url: String(p.request?.url ?? ""), method: String(p.request?.method ?? ""), type: String(p.type ?? "") })
        else if (msg.method === "Network.responseReceived") events.responses.push({ url: String(p.response?.url ?? ""), status: Number(p.response?.status ?? 0) })
        else if (msg.method === "Network.loadingFailed") events.failures.push({ errorText: String(p.errorText ?? "") })
        else if (msg.method === "Network.webSocketCreated") events.websocketCreated++
        else if (msg.method === "Runtime.exceptionThrown") events.exceptions.push(String(p.exceptionDetails?.exception?.description ?? p.exceptionDetails?.text ?? "exception").slice(0, 300))
        else if (msg.method === "Runtime.consoleAPICalled" && (p.type === "error" || p.type === "assert")) {
          events.consoleErrors.push(`${p.type}: ${(p.args ?? []).map((a) => a.value ?? a.description ?? "").join(" ")}`.slice(0, 300))
        } else if (msg.method === "Log.entryAdded") {
          const e = p.entry ?? {}
          events.logEntries.push({ level: String(e.level ?? ""), text: String(e.text ?? "").slice(0, 300) })
          if (e.level === "error") events.consoleErrors.push(`log: ${String(e.text ?? "").slice(0, 300)}`)
        }
      })
      return { targetId, sessionId, events, off }
    }
    const pageEval = async (sessionId, expression, timeoutMs = 12000) => {
      const res = await cdp.send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true, userGesture: true }, sessionId, timeoutMs)
      if (res.exceptionDetails) throw new Error("page eval: " + scrub(res.exceptionDetails.exception?.description ?? res.exceptionDetails.text ?? "exception").slice(0, 200))
      return res.result?.value
    }
    const navigate = async (page, url) => {
      const res = await cdp.send("Page.navigate", { url }, page.sessionId)
      if (res?.errorText) throw new Error(`Page.navigate error: ${res.errorText}`)
      await waitUntil(`navigation ${url}`, 12000, async () => {
        const v = await pageEval(page.sessionId, "({ready:document.readyState,url:location.href,title:document.title})")
        return v && v.ready === "complete" && v.url.startsWith(url.split("#")[0]) ? v : undefined
      }, 50)
      await pageEval(page.sessionId, "document.fonts && document.fonts.ready ? document.fonts.ready.then(() => true) : true").catch(() => undefined)
      await sleep(120)
    }
    const screenshot = async (page, name) => {
      const shot = await cdp.send("Page.captureScreenshot", { format: "png" }, page.sessionId, 20000)
      const buf = Buffer.from(shot.data, "base64")
      const file = path.join(outDir, name)
      fs.writeFileSync(file, buf)
      const rec = { file: name, bytes: buf.length, sha256: sha256(buf) }
      results.screenshots.push(rec)
      return rec
    }
    const setViewport = async (page, w, h, mobile) => {
      await cdp.send("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 1, mobile }, page.sessionId)
    }
    const setMedia = async (page, features) => {
      await cdp.send("Emulation.setEmulatedMedia", { features }, page.sessionId)
    }
    const keyTap = async (page, key, code, vk) => {
      const base = { key, code, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk }
      await cdp.send("Input.dispatchKeyEvent", { type: "keyDown", ...base }, page.sessionId)
      await cdp.send("Input.dispatchKeyEvent", { type: "keyUp", ...base }, page.sessionId)
    }
    const clickNav = async (page, view) => {
      await pageEval(page.sessionId, `document.querySelector('nav a[href="#${view}"]').click()`)
      await waitUntil(`nav ${view}`, 4000, async () => ((await pageEval(page.sessionId, "location.hash")) === `#${view}` ? true : undefined), 40)
      await sleep(250) // let 120ms state transitions settle before measuring colors/rects
    }
    const collectSamples = async (page, key) => {
      const raw = await pageEval(page.sessionId, SAMPLES_EXPR)
      results.samples[key] = scoreSamples(raw || [])
      return results.samples[key]
    }

    const page = await attachPage()
    // ---- desktop light (default handoff) + screenshot ----
    await setViewport(page, 1440, 900, false)
    await setMedia(page, [{ name: "prefers-color-scheme", value: "light" }])
    await navigate(page, `${base}/ui/`)
    results.checks.desktopLightHandoffState = await pageEval(page.sessionId, STATE_EXPR)
    await screenshot(page, "desktop-light.png")
    await collectSamples(page, "desktop-light-handoff")

    // ---- routes via nav clicks (desktop light): focus moves, sections toggle, intent tile, details ----
    results.checks.routeStates = {}
    results.checks.routeSamples = {}
    for (const view of ["handoff", "hunts", "vault", "settings"]) {
      await clickNav(page, view)
      const st = await pageEval(page.sessionId, STATE_EXPR)
      results.checks.routeStates[view] = st
      const raw = await pageEval(page.sessionId, SAMPLES_EXPR)
      results.samples[`desktop-light-${view}`] = scoreSamples(raw || [])
      if (view === "hunts") {
        results.checks.intentTile = { h1: st.huntsH1, button: st.huntButton, visibleH1: st.visibleH1 }
      }
    }

    // ---- keyboard focus: fresh load, Tab sequence from the top of the page ----
    await navigate(page, `${base}/ui/`)
    results.checks.keyboardInitialActive = await pageEval(page.sessionId, FOCUS_EXPR)
    results.checks.keyboardFocus = []
    for (let i = 0; i < 4; i++) {
      await keyTap(page, "Tab", "Tab", 9)
      await sleep(60)
      results.checks.keyboardFocus.push(await pageEval(page.sessionId, FOCUS_EXPR))
    }
    // programmatic focus outline on summary (focus-visible may differ; recorded as measured)
    results.checks.programmaticFocus = await pageEval(page.sessionId, `(() => {
      const s = document.querySelector('section:not([hidden]) summary'); if (!s) return null;
      s.focus(); const cs = getComputedStyle(s);
      return { tag: s.tagName, text: (s.textContent || '').trim(), outlineStyle: cs.outlineStyle, outlineWidth: cs.outlineWidth, outlineColor: cs.outlineColor };
    })()`)

    // ---- reduced motion (desktop light) ----
    const motionBefore = await pageEval(page.sessionId, `(() => { const a = document.querySelector('header nav a'); const cs = a ? getComputedStyle(a) : null; return { reduce: matchMedia('(prefers-reduced-motion: reduce)').matches, transitionDuration: cs ? cs.transitionDuration : null, transitionProperty: cs ? cs.transitionProperty : null }; })()`)
    await setMedia(page, [{ name: "prefers-color-scheme", value: "light" }, { name: "prefers-reduced-motion", value: "reduce" }])
    await sleep(60)
    const motionAfter = await pageEval(page.sessionId, `(() => { const a = document.querySelector('header nav a'); const cs = a ? getComputedStyle(a) : null; const b = document.querySelector('button'); const bs = b ? getComputedStyle(b) : null; return { reduce: matchMedia('(prefers-reduced-motion: reduce)').matches, navTransitionDuration: cs ? cs.transitionDuration : null, buttonTransitionDuration: bs ? bs.transitionDuration : null }; })()`)
    results.checks.reducedMotion = { before: motionBefore, afterReduceEmulation: motionAfter }
    await setMedia(page, [{ name: "prefers-color-scheme", value: "light" }])

    // ---- desktop dark: screenshot + samples per route ----
    await setMedia(page, [{ name: "prefers-color-scheme", value: "dark" }])
    await navigate(page, `${base}/ui/`)
    results.checks.desktopDarkHandoffState = await pageEval(page.sessionId, STATE_EXPR)
    await screenshot(page, "desktop-dark.png")
    await collectSamples(page, "desktop-dark-handoff")
    for (const view of ["hunts", "vault", "settings"]) {
      await clickNav(page, view)
      const raw = await pageEval(page.sessionId, SAMPLES_EXPR)
      results.samples[`desktop-dark-${view}`] = scoreSamples(raw || [])
    }
    await clickNav(page, "handoff")

    // ---- mobile light / dark (390x844) ----
    await setViewport(page, 390, 844, true)
    await setMedia(page, [{ name: "prefers-color-scheme", value: "light" }])
    await navigate(page, `${base}/ui/`)
    results.checks.mobileLightState = await pageEval(page.sessionId, STATE_EXPR)
    await screenshot(page, "mobile-light.png")
    await collectSamples(page, "mobile-light-handoff")
    // mobile hunts tile layout (button full-width check via state)
    await clickNav(page, "hunts")
    results.checks.mobileHuntsState = await pageEval(page.sessionId, STATE_EXPR)
    await clickNav(page, "handoff")
    await setMedia(page, [{ name: "prefers-color-scheme", value: "dark" }])
    await navigate(page, `${base}/ui/`)
    results.checks.mobileDarkState = await pageEval(page.sessionId, STATE_EXPR)
    await screenshot(page, "mobile-dark.png")
    await collectSamples(page, "mobile-dark-handoff")

    // ---- JS-off readability (separate target) ----
    {
      const nojs = await attachPage()
      let method = "", result = null, errors = []
      try {
        for (const emu of [
          { m: "Emulation.setScriptExecutionDisabled", a: { value: true } },
          { m: "Emulation.setScriptingDisabled", a: { value: true } },
        ]) {
          try {
            await cdp.send(emu.m, emu.a, nojs.sessionId)
            await setViewport(nojs, 1440, 900, false)
            await setMedia(nojs, [{ name: "prefers-color-scheme", value: "light" }])
            await navigate(nojs, `${base}/ui/#hunts`)
            result = await pageEval(nojs.sessionId, `(() => {
              const text = document.body.innerText || '';
              const disp = Object.fromEntries(['handoff','hunts','vault','settings'].map((v) => [v, getComputedStyle(document.getElementById(v)).display]));
              return { textLength: text.length, hasHandoff: text.includes('Handoff'), hasHunts: text.includes('Hunts'), hasVault: text.includes('Vault'), hasSettings: text.includes('Settings'),
                hasEmpty: text.includes('Nothing waiting for you.'), hasStatic: text.toLowerCase().includes('example only — static, not live'),
                hasIntent: text.includes('What are we running after today?'),
                displays: disp, scriptingNoneMedia: matchMedia('(scripting: none)').matches,
                currentLink: document.querySelector('nav a[aria-current="page"]')?.getAttribute('href') || null };
            })()`)
            if (result && result.hasHandoff && result.hasHunts && result.hasVault && result.hasSettings) { method = `cdp:${emu.m}`; break }
            errors.push(`${emu.m}: incomplete view text`)
          } catch (e) { errors.push(`${emu.m}: ${scrub(e.message).slice(0, 160)}`) }
        }
        if (!result || !method) {
          // Fallback: served bytes only (HTTP fetched above / refetched); check scripting:none rule in CSS asset.
          if (!method) method = "http-static-fallback"
          const cssUrls = [...uiRes.body.toString("utf8").matchAll(/href=(\/ui\/assets\/[^\s>"]+\.css)/g)].map((m) => m[1])
          let cssText = ""
          for (const u of cssUrls) { const r = await httpReq(relayPort, "GET", u); cssText += r.body.toString("utf8") + "\n" }
          const htmlText = uiRes.body.toString("utf8")
          result = {
            ...(result || {}),
            hasHandoff: htmlText.includes("id=handoff"), hasHunts: htmlText.includes("id=hunts"),
            hasVault: htmlText.includes("id=vault"), hasSettings: htmlText.includes("id=settings"),
            hasEmpty: htmlText.includes("Nothing waiting for you."),
            hasIntent: htmlText.includes("What are we running after today?"),
            cssScriptingNoneRule: /@media\s*\(\s*scripting:\s*none\s*\)/.test(cssText),
            fallbackReason: errors.join(" | ").slice(0, 300),
          }
        }
        results.checks.jsOff = { method, ...result, ...(errors.length ? { cdpErrors: errors } : {}) }
      } finally {
        nojs.off()
        await cdp.send("Target.closeTarget", { targetId: nojs.targetId }).catch(() => undefined)
      }
    }

    // ---- security / storage final ----
    await setViewport(page, 1440, 900, false)
    await setMedia(page, [{ name: "prefers-color-scheme", value: "light" }])
    await navigate(page, `${base}/ui/`)
    results.checks.security = await pageEval(page.sessionId, SECURITY_EXPR)
    await sleep(150)
    const ev = page.events
    const reqUrls = ev.requests.map((r) => r.url)
    const allowedPrefix = `${base}/`
    results.checks.network = {
      totalRequests: ev.requests.length,
      urls: reqUrls,
      outsideSameOrigin: reqUrls.filter((u) => !(u === base + "/ui/" || u.startsWith(allowedPrefix))),
      websocketCreated: ev.websocketCreated,
      failures: ev.failures,
      responses: ev.responses,
      consoleErrors: ev.consoleErrors.map((s) => scrub(s)),
      exceptions: ev.exceptions.map((s) => scrub(s)),
      logEntries: ev.logEntries.map((e) => ({ level: e.level, text: scrub(e.text) })),
      cspViolations: ev.logEntries.filter((e) => /content security policy|refused to/i.test(e.text)).map((e) => scrub(e.text))
        .concat(ev.consoleErrors.filter((t) => /content security policy|refused to/i.test(t)).map((s) => scrub(s))),
    }
    page.off()
    await cdp.send("Target.closeTarget", { targetId: page.targetId }).catch(() => undefined)
  } catch (e) {
    results.error = scrub(e?.stack ?? e?.message ?? String(e)).slice(0, 2000)
  } finally {
    // ---- cleanup: stop Chrome, then relay; scrub logs into artifacts; remove run root ----
    const cleanup = {}
    if (chrome) {
      try { chrome.cdp?.close() } catch {}
      cleanup.chromeStop = await terminateGroup(chrome.child, chrome.pgid, chrome.profileDir)
      cleanup.chromeDebugPortClosed = debugPort ? await portClosed(debugPort) : null
      const tail = (p) => { try { return scrub(fs.readFileSync(p, "utf8")).split("\n").slice(-40).join("\n") } catch { return "" } }
      if (fs.existsSync(chrome.logPath)) fs.writeFileSync(path.join(outDir, "chrome.log.txt"), tail(chrome.logPath))
    }
    if (relay) {
      cleanup.relayStop = await terminateGroup(relay.child, relay.pgid)
      cleanup.relayPortClosed = relayPort ? await portClosed(relayPort) : null
      const tail = (p) => { try { return scrub(fs.readFileSync(p, "utf8")).split("\n").slice(-40).join("\n") } catch { return "" } }
      if (fs.existsSync(relay.logPath)) fs.writeFileSync(path.join(outDir, "relay.log.txt"), tail(relay.logPath))
    }
    cleanup.livePid558AliveAfter = procExists(LIVE_PID)
    cleanup.chromeGlobalAfter = countChromeGlobal()
    cleanup.chromeOwnRemaining = chrome ? pidsMatching(chrome.profileDir).length : 0
    try { fs.rmSync(runRoot, { recursive: true, force: true }) } catch {}
    cleanup.runRootRemoved = !fs.existsSync(runRoot)
    results.cleanup = cleanup
    results.finishedAt = new Date().toISOString()
    // ---- verdict ----
    const fails = []
    const st = results.checks.desktopLightHandoffState
    if (st) {
      if (st.overflowX) fails.push("desktop overflowX")
      if (results.checks.mobileLightState?.overflowX) fails.push("mobile-light overflowX")
      if (results.checks.mobileDarkState?.overflowX) fails.push("mobile-dark overflowX")
      if (st.detailsOpen !== 0) fails.push(`details open=${st.detailsOpen}`)
      if (st.navLinks?.length !== 4) fails.push(`nav links=${st.navLinks?.length}`)
    }
    const sec = results.checks.security
    if (sec) {
      if (sec.localStorageLength !== 0 || sec.sessionStorageLength !== 0 || sec.cookie !== "") fails.push("storage/cookie non-empty")
      if (Array.isArray(sec.indexedDBDatabases) && sec.indexedDBDatabases.length !== 0) fails.push("indexedDB databases present")
      if (Array.isArray(sec.cachesKeys) && sec.cachesKeys.length !== 0) fails.push("cache storage present")
      if (sec.serviceWorkerRegistrations !== 0) fails.push("service worker registered")
      if (sec.formsOrInputs !== 0) fails.push("form/input present")
      if (sec.inlineScripts !== 0 || sec.styleTags !== 0 || sec.styleAttrs !== 0 || sec.eventHandlerAttrs !== 0) fails.push("inline code present")
    }
    const net = results.checks.network
    if (net) {
      if (net.outsideSameOrigin.length) fails.push(`outside-origin requests=${net.outsideSameOrigin.length}`)
      if (net.consoleErrors.length) fails.push(`console errors=${net.consoleErrors.length}`)
      if (net.exceptions.length) fails.push(`exceptions=${net.exceptions.length}`)
      if (net.cspViolations.length) fails.push(`csp violations=${net.cspViolations.length}`)
      if (net.websocketCreated !== 0) fails.push("websocket created")
    }
    const kb = results.checks.keyboardFocus
    if (!kb?.[0] || kb[0].href !== "#main" || kb[0].outlineStyle !== "solid") fails.push(`first Tab is not outlined skip link: ${JSON.stringify(kb?.[0] ?? null)}`)
    const tile = results.checks.intentTile
    if (!tile || tile.h1 !== "What are we running after today?" || !tile.button?.disabled || tile.button?.text !== "→ Hunt") fails.push("intent tile mismatch")
    const jsOff = results.checks.jsOff
    if (!jsOff || !(jsOff.hasHandoff && jsOff.hasHunts && jsOff.hasVault && jsOff.hasSettings)) fails.push("js-off views unreadable")
    // contrast: enabled-text AA failures (disabled buttons are WCAG-inactive-exempt; still reported per-sample)
    const contrastFailures = []
    for (const [key, samples] of Object.entries(results.samples)) {
      for (const s of samples) {
        if (s.aaPass === false && s.label !== "visible-button") contrastFailures.push(`${key}:${s.label} ratio=${s.ratio} threshold=${s.aaThreshold}`)
      }
    }
    results.contrastFailuresEnabledText = contrastFailures
    if (contrastFailures.length) fails.push(`contrast AA failures (enabled text)=${contrastFailures.length}`)
    if (results.error) fails.push(`script error: ${String(results.error).split("\n")[0].slice(0, 160)}`)
    if (results.livePid558AliveBefore && !cleanup.livePid558AliveAfter) fails.push("live pid 558 died")
    if (cleanup.chromeGlobalAfter !== 0) fails.push(`chrome global after=${cleanup.chromeGlobalAfter}`)
    if (cleanup.relayPortClosed === false) fails.push("relay port still open")
    if (!cleanup.runRootRemoved) fails.push("run root not removed")
    results.verdict = { pass: fails.length === 0, failures: fails }
    fs.writeFileSync(path.join(outDir, "results.json"), JSON.stringify(results, null, 2) + "\n")
    console.log(`ui-visual-qa: ${results.verdict.pass ? "PASS" : "FAIL"} (${fails.length} failures) -> ${path.join(outDir, "results.json")}`)
    for (const f of fails) console.log(`  FAIL: ${f}`)
    if (!results.verdict.pass) process.exitCode = 1
  }
}
main().catch((e) => { console.error(scrubTop(e)); process.exit(2) })
function scrubTop(e) { return String(e?.stack ?? e?.message ?? e).slice(0, 2000) }
