#!/usr/bin/env node
// Paced read-only soak of the live Rowser /ui/ edge: GET /ui/ + its own static assets,
// ETag/HEAD/304 revalidation, honest latency percentiles (p99 only when n >= 100).
// No cookies, no auth header, no mutations, no third-party load, hard cap 10 rps.
// Usage: node live_ui.mjs --url https://host [--rps 10] [--seconds 60] [--out json]
//                         [--timeout-ms 5000] [--max-assets 8] [--allow-http]
import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';

const LIVE_PORT = 19988;
const MAX_RPS = 10;
const MAX_SECONDS = 300;
const MAX_ASSETS = 8;
const MAX_INDEX_BYTES = 1024 * 1024;
const MAX_ASSET_BYTES = 2 * 1024 * 1024;

function fail(message, code = 2) {
  console.error(`live_ui: ${message}`);
  process.exit(code);
}

function parseArgs(argv) {
  const args = {
    url: null,
    rps: 10,
    seconds: 60,
    timeoutMs: 5000,
    maxAssets: MAX_ASSETS,
    out: null,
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
      case '--rps': args.rps = Number(value()); break;
      case '--seconds': args.seconds = Number(value()); break;
      case '--timeout-ms': args.timeoutMs = Number(value()); break;
      case '--max-assets': args.maxAssets = Number(value()); break;
      case '--out': args.out = value(); break;
      case '--allow-http': args.allowHttp = true; break;
      case '-h':
      case '--help':
        console.log('Usage: node live_ui.mjs --url https://host [--rps 10] [--seconds 60] [--out json] [--timeout-ms 5000] [--max-assets 8] [--allow-http]');
        process.exit(0);
      default: fail(`unknown arg: ${key}`);
    }
  }
  if (!args.url) fail('--url is required');
  if (!Number.isFinite(args.rps) || args.rps <= 0) fail('--rps must be > 0');
  if (!Number.isFinite(args.seconds) || args.seconds <= 0) fail('--seconds must be > 0');
  if (!Number.isFinite(args.timeoutMs) || args.timeoutMs < 200) fail('--timeout-ms must be >= 200');
  if (!Number.isInteger(args.maxAssets) || args.maxAssets < 0 || args.maxAssets > MAX_ASSETS) {
    fail(`--max-assets must be an integer 0..${MAX_ASSETS}`);
  }
  args.rps = Math.min(args.rps, MAX_RPS);
  args.seconds = Math.min(args.seconds, MAX_SECONDS);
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
  if (url.pathname !== '/' && url.pathname !== '') fail('--url must be a base origin (no path)');
  return url.origin;
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const round = (n, digits = 3) => Number(n.toFixed(digits));

function percentile(sorted, p) {
  if (!sorted.length) return null;
  const rank = Math.ceil((p / 100) * sorted.length);
  return round(sorted[Math.min(sorted.length - 1, Math.max(0, rank - 1))]);
}

function stats(values) {
  const sorted = [...values].sort((a, b) => a - b);
  const n = sorted.length;
  const sum = sorted.reduce((acc, x) => acc + x, 0);
  return {
    n,
    p50: percentile(sorted, 50),
    p95: percentile(sorted, 95),
    p99: n >= 100 ? percentile(sorted, 99) : null,
    p99_reason: n >= 100 ? undefined : `n=${n} < 100: p99 not claimed`,
    max: n ? round(sorted[n - 1]) : null,
    mean: n ? round(sum / n) : null,
  };
}

async function readBounded(res, cap) {
  const declared = Number(res.headers.get('content-length') || 0);
  if (declared > cap) {
    await res.body?.cancel();
    return { body: Buffer.alloc(0), bytes: declared, truncated: true };
  }
  const buf = Buffer.from(await res.arrayBuffer());
  const truncated = buf.length > cap;
  return { body: truncated ? buf.subarray(0, cap) : buf, bytes: buf.length, truncated };
}

async function request(url, { method = 'GET', headers = {}, timeoutMs, wantBody = false, cap = MAX_ASSET_BYTES } = {}) {
  const t0 = performance.now();
  try {
    const res = await fetch(url, {
      method,
      headers,
      redirect: 'manual',
      signal: AbortSignal.timeout(timeoutMs),
    });
    const read = wantBody ? await readBounded(res, cap) : { body: Buffer.alloc(0), bytes: Number(res.headers.get('content-length') || 0), truncated: false };
    if (!wantBody) await res.body?.cancel();
    const cookieNames = (res.headers.getSetCookie?.() ?? []).map((c) => c.split('=')[0].trim()).filter(Boolean);
    return {
      ok: true,
      status: res.status,
      ms: round(performance.now() - t0),
      etag: res.headers.get('etag'),
      contentType: res.headers.get('content-type'),
      location: res.headers.get('location'),
      bytes: read.bytes,
      truncated: read.truncated,
      body: read.body,
      cookieNames,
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

function extractAssets(html, origin, maxAssets) {
  const found = [];
  const seen = new Set();
  const tagRe = /<(script|link|img)\b[^>]*>/gi;
  for (const match of html.matchAll(tagRe)) {
    const tag = match[0];
    const tagName = match[1].toLowerCase();
    const attrMatch = tag.match(/\b(src|href)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/i);
    if (!attrMatch) continue;
    const raw = attrMatch[2] ?? attrMatch[3] ?? attrMatch[4] ?? '';
    if (!raw || raw.startsWith('data:') || raw.startsWith('javascript:')) continue;
    if (tagName === 'link') {
      const rel = (tag.match(/\brel\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/i) ?? [])[1] ?? '';
      const relTokens = rel.toLowerCase().split(/\s+/);
      const wanted = ['stylesheet', 'icon', 'manifest', 'apple-touch-icon', 'modulepreload', 'preload'];
      if (!relTokens.some((token) => wanted.includes(token))) continue;
    }
    let resolved;
    try {
      resolved = new URL(raw, origin).href;
    } catch {
      continue;
    }
    const parsed = new URL(resolved);
    if (parsed.origin !== origin) continue;
    if (seen.has(resolved)) continue;
    seen.add(resolved);
    found.push(resolved);
    if (found.length >= maxAssets) break;
  }
  return found;
}

function sanitizeLocation(location) {
  if (!location) return undefined;
  try {
    const url = new URL(location);
    return url.origin + url.pathname;
  } catch {
    return '<unparseable>';
  }
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  const origin = parseBase(args.url, args.allowHttp);
  const indexUrl = `${origin}/ui/`;

  const failures = [];
  const warnings = [];
  const targetStats = new Map();
  const ensureTarget = (url) => {
    if (!targetStats.has(url)) targetStats.set(url, { url, n: 0, statuses: {}, errors: 0, timeouts: 0, bytes: 0, etags: new Set() });
    return targetStats.get(url);
  };
  const record = (url, res) => {
    const t = ensureTarget(url);
    t.n += 1;
    t.bytes += res.bytes || 0;
    if (!res.ok) {
      if (res.timeout) t.timeouts += 1;
      else t.errors += 1;
      failures.push(`${url}: ${res.timeout ? 'timeout' : `error ${res.error}`}`);
      return;
    }
    const key = String(res.status);
    t.statuses[key] = (t.statuses[key] || 0) + 1;
    if (res.etag) t.etags.add(res.etag);
    if (res.status >= 500) failures.push(`${url}: HTTP ${res.status}`);
    else if (res.status !== 200) failures.push(`${url}: unexpected HTTP ${res.status}${res.status >= 300 && res.status < 400 ? ` -> ${sanitizeLocation(res.location)}` : ''}`);
    if (res.cookieNames.length) warnings.push(`${url}: Set-Cookie names ${res.cookieNames.join(',')}`);
  };

  const head = await request(indexUrl, { method: 'HEAD', timeoutMs: args.timeoutMs });
  if (!head.ok || head.status !== 200) {
    fail(`HEAD /ui/ failed: ${head.ok ? `HTTP ${head.status}` : head.error}`, 1);
  }

  const first = await request(indexUrl, { timeoutMs: args.timeoutMs, wantBody: true, cap: MAX_INDEX_BYTES });
  if (!first.ok || first.status !== 200) {
    fail(`GET /ui/ failed: ${first.ok ? `HTTP ${first.status}` : first.error}`, 1);
  }
  if (!first.etag) failures.push(`${indexUrl}: missing ETag`);
  if (head.etag && first.etag && head.etag !== first.etag) failures.push(`${indexUrl}: HEAD/GET ETag mismatch`);
  const assets = extractAssets(first.body.toString('utf8'), origin, args.maxAssets);
  const targets = [indexUrl, ...assets];

  const latencies = [];
  const started = Date.now();
  const intervalMs = 1000 / args.rps;
  let issued = 0;
  while (true) {
    const due = started + Math.round((issued + 1) * intervalMs);
    if (due - started >= args.seconds * 1000) break;
    const wait = due - Date.now();
    if (wait > 0) await sleep(wait);
    const url = targets[issued % targets.length];
    const res = await request(url, { timeoutMs: args.timeoutMs });
    latencies.push(res.ms);
    record(url, res);
    issued += 1;
  }
  const elapsedMs = Date.now() - started;

  const etagChecks = {};
  const indexEtag = first.etag;
  if (indexEtag) {
    const reval = await request(indexUrl, { headers: { 'If-None-Match': indexEtag }, timeoutMs: args.timeoutMs });
    etagChecks.index = { etag: indexEtag, status: reval.status, ok: reval.status === 304 };
    if (reval.status !== 304) failures.push(`${indexUrl}: ETag revalidation returned ${reval.status} (expected 304)`);
  }
  const firstAsset = assets.length ? [...targetStats.values()].find((t) => t.url !== indexUrl && t.etags.size) : null;
  if (firstAsset) {
    const etag = [...firstAsset.etags][0];
    const reval = await request(firstAsset.url, { headers: { 'If-None-Match': etag }, timeoutMs: args.timeoutMs });
    etagChecks.asset = { url: firstAsset.url, etag, status: reval.status, ok: reval.status === 304 };
    if (reval.status !== 304) warnings.push(`${firstAsset.url}: ETag revalidation returned ${reval.status} (expected 304)`);
  }

  const summary = {
    generated_at: new Date().toISOString(),
    origin,
    index_url: indexUrl,
    rps_target: args.rps,
    rps_capped: args.rps === MAX_RPS,
    seconds_requested: args.seconds,
    duration_ms: elapsedMs,
    n: latencies.length,
    rps_actual: round(latencies.length / (elapsedMs / 1000)),
    latency_ms: stats(latencies),
    head: { status: head.status, etag: head.etag, bytes: head.bytes },
    index: { status: first.status, etag: first.etag, bytes: first.bytes, content_type: first.contentType },
    assets_discovered: assets.length,
    targets: [...targetStats.values()].map((t) => ({ url: t.url, n: t.n, statuses: t.statuses, errors: t.errors, timeouts: t.timeouts, bytes: t.bytes, etags: [...t.etags] })),
    etag_checks: etagChecks,
    warnings,
    failures,
    ok: failures.length === 0,
  };

  if (args.out) {
    fs.mkdirSync(path.dirname(path.resolve(args.out)), { recursive: true });
    fs.writeFileSync(args.out, `${JSON.stringify(summary, null, 2)}\n`);
  }
  const lat = summary.latency_ms;
  console.log(`live_ui: ${summary.ok ? 'PASS' : 'FAIL'} n=${summary.n} rps=${summary.rps_actual} p50=${lat.p50} p95=${lat.p95} p99=${lat.p99 ?? 'n/a'} max=${lat.max} failures=${failures.length} warnings=${warnings.length}`);
  for (const failure of failures.slice(0, 10)) console.log(`  FAIL ${failure}`);
  for (const warning of warnings.slice(0, 10)) console.log(`  WARN ${warning}`);
  process.exit(summary.ok ? 0 : 1);
}

main().catch((err) => fail(`unhandled: ${err?.stack || err}`));
