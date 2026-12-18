#!/usr/bin/env node
// Raw TCP/HTTP WebSocket-upgrade burst against an isolated Rowser relay (/ui/ static shell).
// No ws dependency: unpaired /extension upgrades, unauthenticated /devtools upgrades, normal /ui/ GETs.
// Refuses port 19988 and pid 558. Never sends or reads tokens.
// Usage: node ws-burst.mjs --port <p> --pid <relayPid> --out <json> [--burst 100] [--concurrency 16]
//                          [--state-dir <home>] [--host 127.0.0.1] [--timeout-ms 3000]
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import process from 'node:process';
import { sample } from './proc.mjs';

const LIVE_PORT = 19988;
const LIVE_PID = 558;
const UNPACKED_ORIGIN = 'chrome-extension://afeafocngkodbmaipcngoamamfmekgfo';

function fail(message, code = 2) {
  console.error(`ws-burst: ${message}`);
  process.exit(code);
}

function parseArgs(argv) {
  const args = {
    host: '127.0.0.1',
    port: null,
    pid: null,
    burst: 100,
    concurrency: 16,
    timeoutMs: 3000,
    stateDir: null,
    out: null,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const key = argv[i];
    const value = () => {
      if (i + 1 >= argv.length) fail(`missing value for ${key}`);
      i += 1;
      return argv[i];
    };
    switch (key) {
      case '--host': args.host = value(); break;
      case '--port': args.port = Number(value()); break;
      case '--pid': args.pid = Number(value()); break;
      case '--burst': args.burst = Number(value()); break;
      case '--concurrency': args.concurrency = Number(value()); break;
      case '--timeout-ms': args.timeoutMs = Number(value()); break;
      case '--state-dir': args.stateDir = value(); break;
      case '--out': args.out = value(); break;
      default: fail(`unknown arg: ${key}`);
    }
  }
  return args;
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function rawRequest({ host, port, timeoutMs, text }) {
  return new Promise((resolve) => {
    const started = Date.now();
    let settled = false;
    let buffer = Buffer.alloc(0);
    let socket;
    const finish = (status, bytes, err) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      try {
        if (socket && !socket.destroyed) {
          if (socket.resetAndDestroy) socket.resetAndDestroy();
          else socket.destroy();
        }
      } catch {
        // socket already closed
      }
      resolve({ status, bytes, err, elapsedMs: Date.now() - started });
    };
    const timer = setTimeout(() => finish(null, buffer.length, 'timeout'), timeoutMs);
    socket = net.connect({ host, port });
    socket.once('connect', () => {
      socket.write(text);
    });
    socket.on('data', (chunk) => {
      buffer = Buffer.concat([buffer, chunk]);
      const headerEnd = buffer.indexOf('\r\n\r\n');
      if (headerEnd < 0) {
        if (buffer.length > 64 * 1024) finish(null, buffer.length, 'header-too-large');
        return;
      }
      const headerText = buffer.subarray(0, headerEnd).toString('latin1');
      const lines = headerText.split('\r\n');
      const statusParts = (lines[0] ?? '').trim().split(/\s+/);
      const status = Number.parseInt(statusParts[1], 10);
      if (!Number.isFinite(status)) {
        finish(null, buffer.length, 'bad-status-line');
        return;
      }
      const headers = {};
      for (const line of lines.slice(1)) {
        const idx = line.indexOf(':');
        if (idx < 0) continue;
        headers[line.slice(0, idx).trim().toLowerCase()] = line.slice(idx + 1).trim();
      }
      const contentLength = Number.parseInt(headers['content-length'] ?? '', 10);
      const bodyBytes = buffer.length - (headerEnd + 4);
      if (status === 101 || !Number.isFinite(contentLength) || bodyBytes >= contentLength) {
        finish(status, buffer.length, null);
      }
    });
    socket.on('error', (e) => finish(null, buffer.length, e.code || e.message));
    socket.on('close', () => {
      if (!settled) finish(null, buffer.length, 'closed-without-response');
    });
  });
}

function parseVersionBody(buffer, status) {
  if (status !== 200) return null;
  try {
    return JSON.parse(buffer.toString('utf8'));
  } catch {
    return null;
  }
}

async function getVersion(args) {
  const requestText =
    `GET /version HTTP/1.1\r\nHost: ${args.host}:${args.port}\r\nAccept: application/json\r\nConnection: close\r\n\r\n`;
  try {
    // Use a tiny HTTP request via raw socket parser (returns status + bytes only); parse body not needed here.
    const result = await new Promise((resolve) => {
      const socket = net.connect({ host: args.host, port: args.port });
      let buffer = Buffer.alloc(0);
      let settled = false;
      const timer = setTimeout(() => {
        if (settled) return;
        settled = true;
        socket.destroy();
        resolve(null);
      }, args.timeoutMs);
      socket.once('connect', () => socket.write(requestText));
      socket.on('data', (chunk) => {
        buffer = Buffer.concat([buffer, chunk]);
        const split = buffer.indexOf('\r\n\r\n');
        if (split < 0) return;
        const headerText = buffer.subarray(0, split).toString('latin1');
        const status = Number.parseInt((headerText.split('\r\n')[0] ?? '').split(/\s+/)[1], 10);
        const headers = {};
        for (const line of headerText.split('\r\n').slice(1)) {
          const idx = line.indexOf(':');
          if (idx > 0) headers[line.slice(0, idx).trim().toLowerCase()] = line.slice(idx + 1).trim();
        }
        const contentLength = Number.parseInt(headers['content-length'] ?? '', 10);
        const bodyBytes = buffer.length - (split + 4);
        if (!Number.isFinite(contentLength) || bodyBytes >= contentLength) {
          if (!settled) {
            settled = true;
            clearTimeout(timer);
            socket.destroy();
            resolve({ status, body: buffer.subarray(split + 4) });
          }
        }
      });
      socket.on('error', () => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        resolve(null);
      });
    });
    if (!result) return { ok: false, pid: null, status: null };
    const json = parseVersionBody(result.body, result.status);
    return { ok: Boolean(json), pid: json?.pid ?? null, status: result.status, version: json?.version ?? null };
  } catch {
    return { ok: false, pid: null, status: null };
  }
}

function extensionRequest(args, key) {
  return [
    'GET /extension HTTP/1.1',
    `Host: ${args.host}:${args.port}`,
    'Connection: Upgrade',
    'Upgrade: websocket',
    'Sec-WebSocket-Version: 13',
    `Sec-WebSocket-Key: ${key}`,
    `Origin: ${UNPACKED_ORIGIN}`,
    '',
    '',
  ].join('\r\n');
}

function devtoolsRequest(args, key, index) {
  return [
    `GET /devtools/browser/probe-${index} HTTP/1.1`,
    `Host: ${args.host}:${args.port}`,
    'Connection: Upgrade',
    'Upgrade: websocket',
    'Sec-WebSocket-Version: 13',
    `Sec-WebSocket-Key: ${key}`,
    '',
    '',
  ].join('\r\n');
}

function uiRequest(args) {
  return [`GET /ui/ HTTP/1.1`, `Host: ${args.host}:${args.port}`, 'Connection: close', '', ''].join('\r\n');
}

function opKind(index) {
  const slot = index % 10;
  if (slot <= 3) return 'extension';
  if (slot <= 6) return 'devtools';
  return 'ui';
}

function newWsKey() {
  return Buffer.from(`0123456789abcdef${String(Math.floor(Math.random() * 1e9)).padStart(7, '0')}`)
    .subarray(0, 16)
    .toString('base64');
}

function procSnapshot(args) {
  try {
    const snap = sample({ pid: args.pid, stateDir: args.stateDir ? path.resolve(args.stateDir) : null });
    return {
      pid: snap.pid ?? null,
      alive: snap.alive ?? null,
      pids: snap.pids_count ?? null,
      rss_kb: snap.rss_kb ?? null,
      pss_kb: snap.pss_kb ?? null,
      hwm_kb: snap.hwm_kb ?? null,
      fds: snap.fds ?? null,
      threads: snap.threads ?? null,
      zombies_own: snap.zombies_own ?? null,
      zombies_global: snap.zombies_global ?? null,
    };
  } catch (e) {
    return { error: String(e?.message ?? e) };
  }
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  if (!Number.isInteger(args.port) || args.port <= 0 || args.port > 65535) fail('invalid --port');
  if (args.port === LIVE_PORT) fail('REFUSE: port 19988 is the live relay; use an isolated ephemeral port');
  if (!Number.isInteger(args.pid) || args.pid <= 1) fail('missing/invalid --pid');
  if (args.pid === LIVE_PID) fail('REFUSE: pid 558 is the live relay');
  if (!args.out) fail('missing --out');
  if (!Number.isInteger(args.burst) || args.burst <= 0 || args.burst > 10000) fail('--burst must be 1..10000');
  if (!Number.isInteger(args.concurrency) || args.concurrency <= 0 || args.concurrency > 256) fail('--concurrency must be 1..256');
  if (!(args.timeoutMs > 0)) fail('--timeout-ms must be > 0');

  const before = await getVersion(args);
  if (!before.ok || before.status !== 200) fail(`relay /version unreachable on port ${args.port}`, 1);
  if (before.pid !== args.pid) fail(`REFUSE: /version pid ${before.pid} != expected ${args.pid}`, 2);
  if (before.pid === LIVE_PID) fail('REFUSE: /version pid is live pid 558', 2);

  const baseline = procSnapshot(args);

  const kinds = {
    extension: { expect: 101, operations: 0, statuses: {}, errors: 0, timeouts: 0, unexpected: 0, bytes: 0 },
    devtools: { expect: 401, operations: 0, statuses: {}, errors: 0, timeouts: 0, unexpected: 0, bytes: 0 },
    ui: { expect: 200, operations: 0, statuses: {}, errors: 0, timeouts: 0, unexpected: 0, bytes: 0 },
  };
  const errorSamples = [];

  let nextIndex = 0;
  const worker = async () => {
    while (true) {
      const index = nextIndex;
      nextIndex += 1;
      if (index >= args.burst) return;
      const kind = opKind(index);
      const stats = kinds[kind];
      stats.operations += 1;
      let text;
      let key = null;
      if (kind === 'extension') {
        key = newWsKey();
        text = extensionRequest(args, key);
      } else if (kind === 'devtools') {
        key = newWsKey();
        text = devtoolsRequest(args, key, index);
      } else {
        text = uiRequest(args);
      }
      const result = await rawRequest({ host: args.host, port: args.port, timeoutMs: args.timeoutMs, text });
      if (result.err) {
        stats.errors += 1;
        if (result.err === 'timeout') stats.timeouts += 1;
        if (errorSamples.length < 12) errorSamples.push({ index, kind, err: result.err });
      } else if (result.status !== stats.expect) {
        stats.unexpected += 1;
        if (errorSamples.length < 12) errorSamples.push({ index, kind, expected: stats.expect, got: result.status });
      } else {
        stats.statuses[result.status] = (stats.statuses[result.status] ?? 0) + 1;
        stats.bytes += result.bytes;
      }
      if (kind === 'extension') {
        // Let the relay's upgrade task observe the socket close, alternating RST and FIN-style close.
        if (index % 2 === 1) await sleep(2);
      }
    }
  };
  await Promise.all(Array.from({ length: args.concurrency }, () => worker()));
  await sleep(300);
  const after = await getVersion(args);
  const finalProc = procSnapshot(args);

  const totals = {
    operations: args.burst,
    errors: Object.values(kinds).reduce((a, k) => a + k.errors, 0),
    timeouts: Object.values(kinds).reduce((a, k) => a + k.timeouts, 0),
    unexpected: Object.values(kinds).reduce((a, k) => a + k.unexpected, 0),
    bytes: Object.values(kinds).reduce((a, k) => a + k.bytes, 0),
  };
  const delta = {
    rss_kb: Number.isFinite(baseline.rss_kb) && Number.isFinite(finalProc.rss_kb) ? finalProc.rss_kb - baseline.rss_kb : null,
    pss_kb: Number.isFinite(baseline.pss_kb) && Number.isFinite(finalProc.pss_kb) ? finalProc.pss_kb - baseline.pss_kb : null,
    fds: Number.isFinite(baseline.fds) && Number.isFinite(finalProc.fds) ? finalProc.fds - baseline.fds : null,
    threads: Number.isFinite(baseline.threads) && Number.isFinite(finalProc.threads) ? finalProc.threads - baseline.threads : null,
    pids: Number.isFinite(baseline.pids) && Number.isFinite(finalProc.pids) ? finalProc.pids - baseline.pids : null,
  };
  const checks = {
    forbidden_port_or_pid: args.port !== LIVE_PORT && args.pid !== LIVE_PID && before.pid !== LIVE_PID && after.pid !== LIVE_PID,
    version_pid_matched: before.pid === args.pid && after.pid === args.pid,
    relay_alive_after: Boolean(after.ok) && after.status === 200 && after.pid === args.pid,
    no_errors_or_unexpected: totals.errors === 0 && totals.unexpected === 0,
    fds_bounded: finalProc.fds !== null && baseline.fds !== null && finalProc.fds <= baseline.fds + 2,
    threads_bounded: finalProc.threads !== null && baseline.threads !== null && finalProc.threads <= baseline.threads + 2,
    pids_tree_single: finalProc.pids === 1,
    rss_settled: delta.rss_kb === null ? false : delta.rss_kb <= 8192,
    zombies_zero: finalProc.zombies_global === 0 && finalProc.zombies_own === 0 && baseline.zombies_global === 0,
  };
  const ok = Object.values(checks).every(Boolean);
  const result = {
    schema: 'rowser-stress-ws-burst-v1',
    ok,
    config: {
      host: args.host,
      port: args.port,
      pid: args.pid,
      burst: args.burst,
      concurrency: args.concurrency,
      timeout_ms: args.timeoutMs,
      state_dir: args.stateDir ? path.resolve(args.stateDir) : null,
    },
    discovery: { relay_version: before.version ?? null },
    kinds,
    totals,
    error_samples: errorSamples,
    proc: { baseline, final: finalProc, delta },
    checks,
  };
  fs.mkdirSync(path.dirname(path.resolve(args.out)), { recursive: true });
  fs.writeFileSync(args.out, JSON.stringify(result, null, 2) + '\n');
  console.log(JSON.stringify({ ok, config: result.config, kinds, totals, proc: result.proc, checks }));
  process.exit(ok ? 0 : 1);
}

main().catch((e) => {
  console.error(`ws-burst: fatal: ${e?.stack ?? e}`);
  process.exit(1);
});
