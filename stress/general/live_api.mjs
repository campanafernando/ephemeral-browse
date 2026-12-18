#!/usr/bin/env node
// Authenticated read-only pass over the live bridge /api/mobile/* API for the operator profile.
// The session cookie is read from the environment only (never an argument, never printed).
// Records HTTP metadata and redacted JSON shape (top-level keys / array lengths), never values.
// Usage: ROWSER_PANEL_COOKIE='panel_session=...' node live_api.mjs --url https://host [--out json]
//        [--timeout-ms 8000] [--save-screenshot] [--screenshot-out file] [--allow-http]
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';

const LIVE_PORT = 19988;
const MAX_BODY_BYTES = 5 * 1024 * 1024;
const SECRET_RE = /oc_sk_[A-Za-z0-9_-]{8,}|\bsk-[A-Za-z0-9_-]{16,}|\bBearer\s+[A-Za-z0-9._~+/-]{12,}/;

function fail(message, code = 2) {
  console.error(`live_api: ${message}`);
  process.exit(code);
}

function parseArgs(argv) {
  const args = {
    url: null,
    timeoutMs: 8000,
    out: null,
    saveScreenshot: false,
    screenshotOut: null,
    allowHttp: false,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const key = argv[i];
    const value = () => {
      if (i + 1 >= argv.length) fail(`missing value for ${key}`);
      i += 1;
      return argv[i];
    };
    switch (key) {
      case '--url': args.url = value(); break;
      case '--timeout-ms': args.timeoutMs = Number(value()); break;
      case '--out': args.out = value(); break;
      case '--save-screenshot': args.saveScreenshot = true; break;
      case '--screenshot-out': args.screenshotOut = value(); break;
      case '--allow-http': args.allowHttp = true; break;
      case '-h':
      case '--help':
        console.log('Usage: ROWSER_PANEL_COOKIE=... node live_api.mjs --url https://host [--out json] [--timeout-ms 8000] [--save-screenshot] [--screenshot-out file] [--allow-http]');
        process.exit(0);
      default: fail(`unknown arg: ${key}`);
    }
  }
  if (!args.url) fail('--url is required');
  if (!Number.isFinite(args.timeoutMs) || args.timeoutMs < 500) fail('--timeout-ms must be >= 500');
  return args;
}

function parseBase(raw, allowHttp) {
  let url;
  try {
    url = new URL(raw);
  } catch {
    fail(`invalid --url: ${raw}`);
  }
  if (url.protocol !== 'https:' && url.protocol !== 'http:') fail('--url must be http(s)');
  if (url.protocol === 'http:' && !allowHttp) fail('http requires --allow-http (local fixtures only)');
  if (url.username || url.password) fail('--url must not carry userinfo');
  if (url.port === String(LIVE_PORT)) fail('refusing live relay port 19988');
  if (url.search || url.hash) fail('--url must be a base origin without query/fragment');
  return url.origin;
}

// Cookie comes from the operator environment. Names only in output; value never logged.
function cookieHeader() {
  const whole = process.env.ROWSER_PANEL_COOKIE;
  const session = process.env.ROWSER_PANEL_SESSION;
  let header = null;
  let source = null;
  if (whole) {
    header = whole;
    source = 'ROWSER_PANEL_COOKIE';
  } else if (session) {
    header = `panel_session=${session}`;
    source = 'ROWSER_PANEL_SESSION';
  }
  if (!header) fail('missing operator cookie: set ROWSER_PANEL_COOKIE or ROWSER_PANEL_SESSION (never printed)');
  if (/[\r\n]/.test(header)) fail('cookie env contains a newline');
  if (!header.includes('=')) fail('cookie env does not look like a Cookie header');
  return { header, source };
}

const round = (n, digits = 3) => Number(n.toFixed(digits));

async function request(url, { headers, timeoutMs, wantBody = false, method = 'GET' }) {
  const t0 = performance.now();
  try {
    const res = await fetch(url, { method, headers, redirect: 'manual', signal: AbortSignal.timeout(timeoutMs) });
    let body = Buffer.alloc(0);
    if (wantBody) {
      const declared = Number(res.headers.get('content-length') || 0);
      if (declared > MAX_BODY_BYTES) {
        await res.body?.cancel();
      } else {
        body = Buffer.from(await res.arrayBuffer());
      }
    } else {
      await res.body?.cancel();
    }
    const cookieNames = (res.headers.getSetCookie?.() ?? []).map((c) => c.split('=')[0].trim()).filter(Boolean);
    return {
      ok: true,
      status: res.status,
      ms: round(performance.now() - t0),
      contentType: res.headers.get('content-type') || '',
      cacheControl: res.headers.get('cache-control') || '',
      etag: res.headers.get('etag'),
      cookieNames,
      body,
      bytes: body.length,
    };
  } catch (err) {
    const timeout = err?.name === 'TimeoutError' || err?.name === 'AbortError';
    return {
      ok: false,
      status: null,
      ms: round(performance.now() - t0),
      timeout,
      error: timeout ? 'timeout' : String(err?.cause?.code || err?.code || err?.name || 'network-error'),
    };
  }
}

// Redacted shape only: top-level keys and array lengths. No values ever reach the output.
function redactedShape(body, contentType) {
  if (!contentType.includes('json') || !body.length) return null;
  try {
    const parsed = JSON.parse(body.toString('utf8'));
    if (Array.isArray(parsed)) return { type: 'array', length: parsed.length };
    if (parsed && typeof parsed === 'object') {
      const shape = { type: 'object', keys: Object.keys(parsed).sort() };
      const arrays = {};
      for (const [key, value] of Object.entries(parsed)) {
        if (Array.isArray(value)) arrays[key] = value.length;
      }
      if (Object.keys(arrays).length) shape.array_lengths = arrays;
      return shape;
    }
    return { type: typeof parsed };
  } catch {
    return { type: 'unparsable-json' };
  }
}

const ENDPOINTS = [
  { id: 'status', path: '/api/mobile/status', expect: 'json' },
  { id: 'browser', path: '/api/mobile/browser', expect: 'json' },
  { id: 'browser-tabs', path: '/api/mobile/browser/tabs', expect: 'json' },
  { id: 'browser-screenshot', path: '/api/mobile/browser/screenshot', expect: 'image' },
];

async function main() {
  const args = parseArgs(process.argv.slice(2));
  const origin = parseBase(args.url, args.allowHttp);
  const cookie = cookieHeader();
  const results = [];
  const failures = [];

  for (const endpoint of ENDPOINTS) {
    const url = `${origin}${endpoint.path}`;
    const accept = endpoint.expect === 'image' ? 'image/png,image/*;q=0.9' : 'application/json';
    const res = await request(url, {
      headers: {
        Cookie: cookie.header,
        'X-Requested-With': 'mobile',
        Accept: accept,
      },
      timeoutMs: args.timeoutMs,
      wantBody: true,
    });
    const entry = {
      id: endpoint.id,
      path: endpoint.path,
      status: res.status,
      ms: res.ms,
      content_type: res.contentType || null,
      cache_control: res.cacheControl || null,
      etag: res.etag || null,
      bytes: res.bytes,
      set_cookie_names: res.cookieNames || [],
      json_shape: null,
      secret_pattern_found: false,
      screenshot_saved: null,
      ok: false,
    };
    if (!res.ok) {
      entry.error = res.timeout ? 'timeout' : res.error;
      failures.push(`${endpoint.id}: ${entry.error}`);
    } else {
      entry.json_shape = redactedShape(res.body, res.contentType);
      entry.secret_pattern_found = SECRET_RE.test(res.body.toString('utf8'));
      if (entry.secret_pattern_found) failures.push(`${endpoint.id}: body matches a secret pattern (value not recorded)`);
      if (res.status !== 200) failures.push(`${endpoint.id}: HTTP ${res.status}`);
      else if (endpoint.expect === 'json' && !res.contentType.includes('json')) failures.push(`${endpoint.id}: expected JSON content-type, got ${res.contentType || 'none'}`);
      else if (endpoint.expect === 'image' && !res.contentType.startsWith('image/')) failures.push(`${endpoint.id}: expected image content-type, got ${res.contentType || 'none'}`);
      if (res.status === 401) failures.push(`${endpoint.id}: 401 (cookie invalid/expired)`);
      if (endpoint.expect === 'image' && res.status === 200 && res.bytes > 0 && (args.saveScreenshot || args.screenshotOut)) {
        const outPath = path.resolve(args.screenshotOut || path.join(args.out ? path.dirname(path.resolve(args.out)) : process.cwd(), 'screenshot.bin'));
        fs.mkdirSync(path.dirname(outPath), { recursive: true });
        fs.writeFileSync(outPath, res.body, { mode: 0o600 });
        fs.chmodSync(outPath, 0o600);
        entry.screenshot_saved = { path: outPath, bytes: res.body.length, sha256: crypto.createHash('sha256').update(res.body).digest('hex') };
      }
      entry.ok = res.status === 200 && !failures.some((f) => f.startsWith(`${endpoint.id}:`));
    }
    results.push(entry);
  }

  const summary = {
    generated_at: new Date().toISOString(),
    origin,
    cookie_source: cookie.source,
    read_only: true,
    endpoints: results,
    failures,
    ok: failures.length === 0,
  };
  if (args.out) {
    fs.mkdirSync(path.dirname(path.resolve(args.out)), { recursive: true });
    fs.writeFileSync(args.out, `${JSON.stringify(summary, null, 2)}\n`);
  }
  console.log(`live_api: ${summary.ok ? 'PASS' : 'FAIL'} endpoints=${results.length} failures=${failures.length}`);
  for (const entry of results) console.log(`  ${entry.id}: status=${entry.status} ms=${entry.ms} type=${entry.content_type || 'none'} bytes=${entry.bytes}`);
  for (const failure of failures.slice(0, 10)) console.log(`  FAIL ${failure}`);
  process.exit(summary.ok ? 0 : 1);
}

main().catch((err) => fail(`unhandled: ${err?.stack || err}`));
