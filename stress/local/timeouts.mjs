#!/usr/bin/env node
// Local isolated S4 timeout/stall drill for Rowser (pure Node stdlib, no ws, no browser).
// Spawns an isolated `rowser serve` on an ephemeral loopback port under a fresh workdir, then:
//   (a) stalled HTTP header/body bursts against that relay (bounded client timeout, relay alive, leaks);
//   (b) fake raw TCP/WebSocket-like endpoints (silent accept, partial upgrade, partial frame, abrupt RST)
//       exercised by tiny raw client helpers in this file with bounded connect/header/frame timeouts;
//   (c) cleanup/leak/hygiene checks (own relay only, pid 558/port 19988 refused, no browser).
// Scope: the fake endpoints only test this script's raw client helpers; they do NOT invoke the Rust
// CDP/BiDi drivers and make no claim about real driver timeouts.
// Usage: node stress/local/timeouts.mjs --binary <rowser> --workdir <new dir under /tmp/opencode/>
//          [--port <ephemeral>] [--timeout-ms 800] [--stall-burst 8] [--fake-ops 3]
//          [--host 127.0.0.1] [--help]
import { spawn } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import path from 'node:path';
import process from 'node:process';
import { sample } from './proc.mjs';

const LIVE_PORT = 19988;
const LIVE_PID = 558;
const WS_GUID = '258EAFA5-E914-47DA-95CA-C5AB0DC85B11';
const GRACE_MS = 500;
const SETTLE_MAX_MS = 3000;

function fail(message, code = 2) {
  console.error(`timeouts: ${message}`);
  process.exit(code);
}

function usage() {
  console.log(`Usage: node stress/local/timeouts.mjs --binary <rowser> --workdir <dir> [options]

Options:
  --binary <path>        built rowser binary (or ROWSER_BIN env); required
  --workdir <dir>        new/empty temp root under /tmp/opencode/ (default /tmp/opencode/f14-timeouts-results)
  --port <n>             isolated loopback port (default: free ephemeral; 19988 always refused)
  --timeout-ms <n>       client-side bound for each stalled connect/read/frame (default 800, 50..10000)
  --stall-burst <n>      concurrent stalled HTTP header and body sockets per wave (default 8, 1..64)
  --fake-ops <n>         operations per fake stalled TCP/WS scenario (default 3, 1..20)
  --host <addr>          loopback host (default 127.0.0.1)
  -h, --help             show this help

Isolation: env -i for relay, temp OPENCODE_BROWSER_HOME/HOME/XDG under --workdir, ephemeral port,
hard refuse port 19988/pid 558, own PID/PGID only, relay stopped by SIGTERM and verified gone/port
closed, final checks assert pid 558 alive, Chrome own 0, zombies 0, expected temp files only.
Non-claims: fake TCP/raw-WS endpoints test local client helpers only; Rust CDP/BiDi drivers are not
invoked (no Chrome/Firefox), so real driver timeout claims need a later browser/driver lane.`);
}

function parseArgs(argv) {
  const args = {
    binary: process.env.ROWSER_BIN || null,
    workdir: '/tmp/opencode/f14-timeouts-results',
    port: null,
    timeoutMs: 800,
    stallBurst: 8,
    fakeOps: 3,
    host: '127.0.0.1',
    help: false,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const key = argv[i];
    const value = () => {
      if (i + 1 >= argv.length) fail(`missing value for ${key}`);
      i += 1;
      return argv[i];
    };
    switch (key) {
      case '-h':
      case '--help':
        args.help = true;
        return args;
      case '--binary': args.binary = value(); break;
      case '--workdir': args.workdir = value(); break;
      case '--port': args.port = Number(value()); break;
      case '--timeout-ms': args.timeoutMs = Number(value()); break;
      case '--stall-burst': args.stallBurst = Number(value()); break;
      case '--fake-ops': args.fakeOps = Number(value()); break;
      case '--host': args.host = value(); break;
      default: fail(`unknown arg: ${key}`);
    }
  }
  return args;
}

const round = (n, digits = 3) => Number(n.toFixed(digits));
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function readText(file) {
  try {
    return fs.readFileSync(file, 'utf8');
  } catch {
    return null;
  }
}

function sha256File(file) {
  const hash = crypto.createHash('sha256');
  hash.update(fs.readFileSync(file));
  return hash.digest('hex');
}

function procStat(pid) {
  const raw = readText(`/proc/${pid}/stat`);
  if (!raw) return null;
  const open = raw.indexOf('(');
  const close = raw.lastIndexOf(')');
  if (open < 0 || close < open) return null;
  const comm = raw.slice(open + 1, close);
  const rest = raw.slice(close + 2).trim().split(/\s+/);
  if (rest.length < 20) return null;
  return {
    pid: Number(pid),
    comm,
    state: rest[0],
    ppid: Number.parseInt(rest[1], 10),
    pgrp: Number.parseInt(rest[2], 10),
    starttime: rest[19],
  };
}

function pidExists(pid) {
  return fs.existsSync(`/proc/${pid}`);
}

function pid558Alive() {
  try {
    process.kill(LIVE_PID, 0);
    return true;
  } catch (err) {
    return err?.code === 'EPERM';
  }
}

function scanProcesses() {
  const chrome = [];
  const chromeOwn = [];
  const zombies = [];
  let entries = [];
  try {
    entries = fs.readdirSync('/proc').filter((name) => /^\d+$/.test(name));
  } catch {
    return { chrome, chromeOwn, zombies };
  }
  for (const name of entries) {
    const pid = Number(name);
    const stat = procStat(pid);
    if (!stat) continue;
    const low = stat.comm.toLowerCase();
    if (low.includes('chrome') || low.includes('chromium')) {
      const entry = { pid, comm: stat.comm };
      chrome.push(entry);
      // Run-owned only: markers for this run's workdir; computed lazily by the caller via scan.
      if (scanProcesses.workdir) {
        try {
          const cmdline = readText(`/proc/${name}/cmdline`) ?? '';
          if (cmdline.includes(scanProcesses.workdir)) chromeOwn.push(entry);
        } catch {
          // ignore vanished process
        }
      }
    }
    if (stat.state === 'Z') zombies.push({ pid, comm: stat.comm });
  }
  return { chrome, chromeOwn, zombies };
}

function leftoverRunProcesses(workdir, home, fakehome) {
  const markerHome = Buffer.from(`OPENCODE_BROWSER_HOME=${home}`);
  const markerFake = Buffer.from(`HOME=${fakehome}`);
  const leftovers = [];
  let entries = [];
  try {
    entries = fs.readdirSync('/proc').filter((name) => /^\d+$/.test(name));
  } catch {
    return leftovers;
  }
  for (const name of entries) {
    const pid = Number(name);
    if (pid === process.pid) continue;
    let raw;
    try {
      raw = fs.readFileSync(`/proc/${name}/environ`);
    } catch {
      continue;
    }
    const parts = raw.toString('latin1').split('\0');
    if (parts.some((p) => p.includes(markerHome.toString('latin1')) || p.includes(markerFake.toString('latin1')))) {
      leftovers.push(pid);
    }
  }
  return leftovers;
}

function walkEntries(root) {
  const dirs = [];
  const files = [];
  const walk = (target, rel) => {
    let entries;
    try {
      entries = fs.readdirSync(target, { withFileTypes: true });
    } catch {
      return;
    }
    for (const entry of entries) {
      const r = path.join(rel, entry.name);
      const full = path.join(target, entry.name);
      if (entry.isDirectory()) {
        dirs.push(r);
        walk(full, r);
      } else if (entry.isFile()) {
        files.push(r);
      }
    }
  };
  walk(root, '');
  return { dirs: dirs.sort(), files: files.sort() };
}

function briefSample(snap) {
  const c = snap.cgroup ?? {};
  return {
    t_iso: snap.t_iso,
    pid: snap.pid,
    alive: snap.alive,
    pids_count: snap.pids_count,
    children_count: snap.children_count,
    rss_kb: snap.rss_kb,
    pss_kb: snap.pss_kb,
    hwm_kb: snap.hwm_kb,
    fds: snap.fds,
    threads: snap.threads,
    cpu_ticks: snap.cpu_ticks,
    zombies_own: snap.zombies_own,
    zombies_global: snap.zombies_global,
    state: snap.state,
    loadavg: snap.loadavg,
    cgroup: {
      cpu_max: c.cpu_max ?? null,
      cpu_stat: c.cpu_stat ?? null,
      cpu_pressure: c.cpu_pressure ?? null,
      memory_current: c.memory_current ?? null,
      memory_max: c.memory_max ?? null,
      memory_events: c.memory_events ?? null,
      pids_current: c.pids_current ?? null,
      pids_max: c.pids_max ?? null,
    },
  };
}

function sampleRelay(pid, stateDir) {
  try {
    return sample({ pid, stateDir });
  } catch (err) {
    return { t_ms: Date.now(), t_iso: new Date().toISOString(), pid, alive: false, error: String(err?.message ?? err) };
  }
}

function cgroupDelta(before, after) {
  const b = before?.cgroup?.cpu_stat ?? {};
  const a = after?.cgroup?.cpu_stat ?? {};
  const bm = before?.cgroup?.memory_events ?? {};
  const am = after?.cgroup?.memory_events ?? {};
  const sub = (x, y) => (Number.isFinite(x) && Number.isFinite(y) ? y - x : null);
  return {
    nr_periods_delta: sub(b.nr_periods, a.nr_periods),
    nr_throttled_delta: sub(b.nr_throttled, a.nr_throttled),
    throttled_usec_delta: sub(b.throttled_usec, a.throttled_usec),
    oom_kill_delta: sub(bm.oom_kill, am.oom_kill),
  };
}

function httpGet({ host, port, reqPath, timeoutMs = 2000 }) {
  return new Promise((resolve) => {
    const started = process.hrtime.bigint();
    let settled = false;
    const finish = (ok, status, bytes, body, err) => {
      if (settled) return;
      settled = true;
      resolve({ ok, status, bytes, body, err, elapsedMs: round(Number(process.hrtime.bigint() - started) / 1e6) });
    };
    const req = http.get(
      { host, port, path: reqPath, headers: { Host: `${host}:${port}` }, agent: false },
      (res) => {
        const chunks = [];
        res.on('data', (chunk) => chunks.push(chunk));
        res.on('end', () => finish(true, res.statusCode, Buffer.concat(chunks).length, Buffer.concat(chunks), null));
        res.on('error', (err) => finish(false, res.statusCode ?? 0, 0, null, err.code || err.message));
      },
    );
    req.setTimeout(timeoutMs, () => req.destroy(new Error('timeout')));
    req.on('error', (err) => finish(false, 0, 0, null, err.code || err.message));
  });
}

async function waitVersion({ host, port, pid, timeoutMs = 15000 }) {
  const deadline = Date.now() + timeoutMs;
  let lastErr = null;
  while (Date.now() < deadline) {
    if (!pidExists(pid)) throw new Error(`isolated relay pid ${pid} exited before becoming ready`);
    const res = await httpGet({ host, port, reqPath: '/version', timeoutMs: 500 });
    if (res.ok && res.status === 200) {
      let data;
      try {
        data = JSON.parse(res.body.toString('utf8'));
      } catch (err) {
        lastErr = `bad /version JSON: ${err.message}`;
        await sleep(100);
        continue;
      }
      if (data.pid !== pid) throw new Error(`/version pid ${data.pid} != spawned pid ${pid}`);
      if (data.pid === LIVE_PID) throw new Error('refusing live pid 558');
      return data;
    }
    lastErr = res.err || `status ${res.status}`;
    await sleep(100);
  }
  throw new Error(`timeout waiting for isolated relay /version (${lastErr})`);
}

function portFree(host, port) {
  return new Promise((resolve) => {
    const srv = net.createServer();
    srv.once('error', () => resolve(false));
    srv.listen({ host, port }, () => {
      srv.close(() => resolve(true));
    });
  });
}

function ephemeralPort(host) {
  return new Promise((resolve, reject) => {
    const srv = net.createServer();
    srv.once('error', reject);
    srv.listen({ host, port: 0 }, () => {
      const port = srv.address().port;
      srv.close(() => resolve(port));
    });
  });
}

async function portRefuses(host, port, timeoutMs = 300) {
  return new Promise((resolve) => {
    const socket = net.connect({ host, port });
    let done = false;
    const finish = (refused) => {
      if (done) return;
      done = true;
      clearTimeout(timer);
      try {
        socket.destroy();
      } catch {
        // already closed
      }
      resolve(refused);
    };
    const timer = setTimeout(() => finish(false), timeoutMs);
    socket.once('connect', () => finish(false));
    socket.once('error', () => finish(true));
  });
}

// ---- (a) Stalled HTTP clients against the isolated relay ----

function stalledHttp({ host, port, timeoutMs, kind }) {
  return new Promise((resolve) => {
    const started = process.hrtime.bigint();
    let settled = false;
    let bytesReceived = 0;
    let socket;
    const finish = (outcome, error) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      try {
        if (socket && !socket.destroyed) socket.destroy();
      } catch {
        // already closed
      }
      resolve({
        kind,
        outcome,
        elapsedMs: round(Number(process.hrtime.bigint() - started) / 1e6),
        bytesReceived,
        error: error ? String(error) : null,
      });
    };
    const timer = setTimeout(() => finish('client_timeout', null), timeoutMs);
    socket = net.connect({ host, port });
    socket.setNoDelay(true);
    socket.once('connect', () => {
      if (kind === 'header') {
        // Missing the terminating CRLF: the relay keeps waiting for header bytes.
        socket.write(`GET /ui/ HTTP/1.1\r\nHost: ${host}:${port}\r\n`);
      } else {
        // Announced body with only a prefix sent: server drain/await waits on the rest.
        socket.write(
          `POST /tools/call HTTP/1.1\r\nHost: ${host}:${port}\r\nContent-Type: application/json\r\nContent-Length: 4096\r\n\r\n{"x":`,
        );
      }
    });
    socket.on('data', (chunk) => {
      bytesReceived += chunk.length;
    });
    socket.once('error', (err) => finish('socket_error', err.code || err.message));
    socket.once('close', () => finish('closed_early', 'closed before client timeout'));
  });
}

async function settleRelay(pid, home, baseline, maxMs = SETTLE_MAX_MS) {
  const deadline = Date.now() + maxMs;
  let snap = sampleRelay(pid, home);
  const nearBaseline = (s) =>
    s.alive &&
    s.zombies_own === 0 &&
    Number.isFinite(s.fds) &&
    s.fds <= baseline.fds + 2 &&
    Number.isFinite(s.threads) &&
    s.threads <= baseline.threads + 2 &&
    s.pids_count === baseline.pids_count;
  while (Date.now() < deadline && !nearBaseline(snap)) {
    await sleep(100);
    snap = sampleRelay(pid, home);
  }
  return snap;
}

// ---- (b) Fake raw TCP / WebSocket-like endpoints + raw client helpers ----

function wsAccept(key) {
  return crypto.createHash('sha1').update(`${key}${WS_GUID}`).digest('base64');
}

function connectRawWs({ host, port, reqPath = '/devtools/browser/fake', timeoutMs }) {
  return new Promise((resolve, reject) => {
    const started = process.hrtime.bigint();
    const elapsedMs = () => round(Number(process.hrtime.bigint() - started) / 1e6);
    const key = crypto.randomBytes(16).toString('base64');
    const expectedAccept = wsAccept(key);
    let stage = 'connect';
    let settled = false;
    let buffered = Buffer.alloc(0);
    let socket;
    const finishError = (kind, detail, code = null) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      try {
        if (socket && !socket.destroyed) socket.destroy();
      } catch {
        // already closed
      }
      const err = new Error(detail);
      err.timeoutName = kind;
      err.stage = stage;
      err.elapsedMs = elapsedMs();
      err.code = code;
      reject(err);
    };
    const timer = setTimeout(() => finishError('TimeoutError', `${stage} timed out after ${timeoutMs} ms`), timeoutMs);
    socket = net.connect({ host, port });
    socket.setNoDelay(true);
    socket.once('connect', () => {
      stage = 'header';
      socket.write(
        `GET ${reqPath} HTTP/1.1\r\nHost: ${host}:${port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n` +
          `Sec-WebSocket-Key: ${key}\r\nSec-WebSocket-Version: 13\r\n\r\n`,
      );
    });
    const onData = (chunk) => {
      buffered = Buffer.concat([buffered, chunk]);
      const end = buffered.indexOf('\r\n\r\n');
      if (end < 0) return;
      const headerText = buffered.subarray(0, end).toString('latin1');
      const lines = headerText.split('\r\n');
      const statusParts = (lines[0] ?? '').trim().split(/\s+/);
      const status = Number.parseInt(statusParts[1], 10);
      const headers = new Map();
      for (const line of lines.slice(1)) {
        const idx = line.indexOf(':');
        if (idx < 0) continue;
        headers.set(line.slice(0, idx).trim().toLowerCase(), line.slice(idx + 1).trim());
      }
      if (status !== 101) {
        finishError('ProtocolError', `expected 101 upgrade, got ${lines[0]}`);
        return;
      }
      if (headers.get('sec-websocket-accept') !== expectedAccept) {
        finishError('ProtocolError', 'bad Sec-WebSocket-Accept');
        return;
      }
      settled = true;
      clearTimeout(timer);
      socket.removeListener('data', onData);
      socket.removeListener('error', onError);
      socket.removeListener('close', onClose);
      resolve({ socket, buffered: buffered.subarray(end + 4), elapsedMs: elapsedMs() });
    };
    const onError = (err) => finishError('SocketError', err.code || err.message || 'socket error', err.code || null);
    const onClose = () => finishError('SocketError', 'socket closed before upgrade response', 'CLOSED');
    socket.on('data', onData);
    socket.on('error', onError);
    socket.on('close', onClose);
  });
}

function readRawWsFrame({ socket, buffered = Buffer.alloc(0), timeoutMs }) {
  return new Promise((resolve, reject) => {
    const started = process.hrtime.bigint();
    const elapsedMs = () => round(Number(process.hrtime.bigint() - started) / 1e6);
    let stage = 'frame';
    let settled = false;
    let buf = Buffer.from(buffered);
    const finishError = (kind, detail, code = null) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      socket.removeListener('data', onData);
      socket.removeListener('error', onError);
      socket.removeListener('close', onClose);
      const err = new Error(detail);
      err.timeoutName = kind;
      err.stage = stage;
      err.elapsedMs = elapsedMs();
      err.code = code;
      reject(err);
    };
    const timer = setTimeout(() => finishError('TimeoutError', `${stage} timed out after ${timeoutMs} ms`), timeoutMs);
    const parse = () => {
      if (buf.length < 2) return null;
      const fin = (buf[0] & 0x80) !== 0;
      const opcode = buf[0] & 0x0f;
      const masked = (buf[1] & 0x80) !== 0;
      let len = buf[1] & 0x7f;
      let offset = 2;
      if (len === 126) {
        if (buf.length < 4) return null;
        len = buf.readUInt16BE(2);
        offset = 4;
      } else if (len === 127) {
        if (buf.length < 10) return null;
        const big = buf.readBigUInt64BE(2);
        if (big > BigInt(Number.MAX_SAFE_INTEGER)) {
          finishError('ProtocolError', 'frame too large');
          return null;
        }
        len = Number(big);
        offset = 10;
      }
      const maskLen = masked ? 4 : 0;
      if (buf.length < offset + maskLen + len) return null;
      let payload = buf.subarray(offset + maskLen, offset + maskLen + len);
      if (masked) {
        const mask = buf.subarray(offset, offset + 4);
        payload = Buffer.from(payload);
        for (let i = 0; i < payload.length; i += 1) payload[i] ^= mask[i % 4];
      }
      return { fin, opcode, payload: Buffer.from(payload), rest: buf.subarray(offset + maskLen + len) };
    };
    const onData = (chunk) => {
      buf = Buffer.concat([buf, chunk]);
      const frame = parse();
      if (!frame) return;
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      socket.removeListener('data', onData);
      socket.removeListener('error', onError);
      socket.removeListener('close', onClose);
      resolve({ fin: frame.fin, opcode: frame.opcode, payload: frame.payload, elapsedMs: elapsedMs() });
    };
    const onError = (err) => finishError('SocketError', err.code || err.message || 'socket error', err.code || null);
    const onClose = () => finishError('SocketError', 'socket closed before frame completed', 'CLOSED');
    const ready = parse();
    if (ready) {
      settled = true;
      clearTimeout(timer);
      resolve({ fin: ready.fin, opcode: ready.opcode, payload: ready.payload, elapsedMs: elapsedMs() });
      return;
    }
    socket.on('data', onData);
    socket.on('error', onError);
    socket.on('close', onClose);
  });
}

function createFakeServer({ host, mode }) {
  return new Promise((resolve, reject) => {
    const state = { accepted: 0, closed: 0, active: new Set(), sockets: new Set() };
    const server = net.createServer((socket) => {
      state.accepted += 1;
      state.active.add(socket);
      state.sockets.add(socket);
      socket.on('close', () => {
        state.active.delete(socket);
        state.sockets.delete(socket);
        state.closed += 1;
      });
      socket.on('error', () => {
        // reset/FIN expected
      });
      if (mode === 'silent') {
        // Accept and never write anything; drain the request bytes so the peer's close/FIN is observed.
        socket.resume();
        return;
      }
      if (mode === 'partial_upgrade') {
        let sent = false;
        socket.on('data', () => {
          if (sent) return;
          sent = true;
          // Starts a 101 response but never terminates the header block.
          socket.write(
            'HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: fake\r\n',
          );
        });
        return;
      }
      if (mode === 'partial_frame') {
        let buf = Buffer.alloc(0);
        let replied = false;
        socket.on('data', (chunk) => {
          if (replied) return;
          buf = Buffer.concat([buf, chunk]);
          const end = buf.indexOf('\r\n\r\n');
          if (end < 0) return;
          replied = true;
          const text = buf.subarray(0, end).toString('latin1');
          const keyMatch = text.match(/\r\nsec-websocket-key:\s*([^\r\n]+)/i);
          const accept = keyMatch ? wsAccept(keyMatch[1].trim()) : 'fake';
          socket.write(
            `HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`,
          );
          // A text frame header announces 5 payload bytes; only 2 arrive, then silence.
          socket.write(Buffer.from([0x81, 0x05, 0x68, 0x69]));
        });
        return;
      }
      if (mode === 'rst') {
        let reset = false;
        socket.on('data', () => {
          if (reset) return;
          reset = true;
          if (typeof socket.resetAndDestroy === 'function') socket.resetAndDestroy();
          else socket.destroy();
        });
        return;
      }
    });
    server.once('error', reject);
    server.listen({ host, port: 0 }, () => {
      const port = server.address().port;
      if (port === LIVE_PORT) {
        server.close();
        reject(new Error('fake server got forbidden port 19988'));
        return;
      }
      resolve({
        server,
        port,
        state,
        async close() {
          for (const socket of state.sockets) {
            try {
              if (typeof socket.resetAndDestroy === 'function') socket.resetAndDestroy();
              else socket.destroy();
            } catch {
              // already destroyed
            }
          }
          await new Promise((done) => {
            const timer = setTimeout(done, 2000);
            server.close(() => {
              clearTimeout(timer);
              done();
            });
          });
          const drainDeadline = Date.now() + 500;
          while (state.active.size > 0 && Date.now() < drainDeadline) await sleep(25);
          return { listening: server.listening, active_after: state.active.size };
        },
      });
    });
  });
}

async function runFakeScenario({ host, mode, ops, timeoutMs, kind }) {
  if (kind === 'connect_refused') {
    let closedPort = await ephemeralPort(host);
    while (closedPort === LIVE_PORT) closedPort = await ephemeralPort(host);
    const results = [];
    for (let i = 0; i < ops; i += 1) {
      const started = process.hrtime.bigint();
      try {
        const ws = await connectRawWs({ host, port: closedPort, timeoutMs });
        ws.socket.destroy();
        results.push({ ok: false, error: 'unexpected upgrade on closed port', elapsedMs: round(Number(process.hrtime.bigint() - started) / 1e6) });
      } catch (err) {
        const elapsed = round(Number(process.hrtime.bigint() - started) / 1e6);
        const bounded = elapsed <= timeoutMs + GRACE_MS;
        const expected = err.timeoutName === 'SocketError' && err.code === 'ECONNREFUSED';
        results.push({
          ok: expected && bounded,
          kind: err.timeoutName ?? 'Error',
          code: err.code ?? null,
          stage: err.stage ?? null,
          elapsedMs: elapsed,
          bounded,
        });
      }
    }
    return {
      scenario: kind,
      mode: 'closed loopback port',
      ops,
      results,
      accepted: null,
      closed_active: null,
      server_listening: null,
      ok: results.every((r) => r.ok),
    };
  }
  const fake = await createFakeServer({ host, mode });
  const results = [];
  try {
    for (let i = 0; i < ops; i += 1) {
      const started = process.hrtime.bigint();
      if (mode === 'partial_frame') {
        let socket;
        try {
          const ws = await connectRawWs({ host, port: fake.port, timeoutMs });
          socket = ws.socket;
          socket.on('error', () => {});
          await readRawWsFrame({ socket, buffered: ws.buffered, timeoutMs });
          results.push({ ok: false, error: 'frame read unexpectedly succeeded' });
        } catch (err) {
          const elapsed = round(Number(process.hrtime.bigint() - started) / 1e6);
          const bounded = elapsed <= timeoutMs * 2 + GRACE_MS;
          const expected = err.timeoutName === 'TimeoutError' && err.stage === 'frame';
          results.push({
            ok: expected && bounded,
            kind: err.timeoutName ?? 'Error',
            stage: err.stage ?? null,
            error: err.message,
            elapsedMs: elapsed,
            bounded,
          });
        } finally {
          try {
            socket?.destroy();
          } catch {
            // already closed
          }
        }
      } else {
        try {
          const ws = await connectRawWs({ host, port: fake.port, timeoutMs });
          ws.socket.destroy();
          results.push({ ok: false, error: 'upgrade unexpectedly succeeded', elapsedMs: ws.elapsedMs });
        } catch (err) {
          const elapsed = round(Number(process.hrtime.bigint() - started) / 1e6);
          const bounded = elapsed <= timeoutMs + GRACE_MS;
          const expected =
            mode === 'rst'
              ? err.timeoutName === 'SocketError' && elapsed < timeoutMs
              : err.timeoutName === 'TimeoutError' && err.stage === 'header';
          results.push({
            ok: expected && bounded,
            kind: err.timeoutName ?? 'Error',
            stage: err.stage ?? null,
            code: err.code ?? null,
            error: err.message,
            elapsedMs: elapsed,
            bounded,
          });
        }
      }
    }
  } finally {
    await sleep(50);
  }
  const closed = await fake.close();
  const activeAfter = fake.state.active.size;
  const ok =
    results.every((r) => r.ok) &&
    activeAfter === 0 &&
    closed.listening === false &&
    (closed.active_after ?? 0) === 0 &&
    (await portRefuses(host, fake.port));
  return {
    scenario: kind,
    mode,
    port: fake.port,
    ops,
    results,
    accepted: fake.state.accepted,
    closed_connections: fake.state.closed,
    active_after_close: activeAfter,
    server_listening_after_close: closed.listening,
    ok,
  };
}

// ---- Relay lifecycle ----

function stopRelay(child, pid, starttime, host, port) {
  return new Promise((resolve) => {
    const started = Date.now();
    let forcedKill = false;
    const current = procStat(pid);
    const matches = Boolean(current && current.starttime === starttime);
    const send = (signal) => {
      try {
        if (current && current.pgrp === pid) process.kill(-pid, signal);
        else process.kill(pid, signal);
        return true;
      } catch (err) {
        if (err?.code === 'ESRCH') return false;
        try {
          process.kill(pid, signal);
          return true;
        } catch {
          return false;
        }
      }
    };
    const sent = matches ? send('SIGTERM') : false;
    const check = async () => {
      let gone = !procStat(pid) || procStat(pid)?.starttime !== starttime;
      if (!gone && Date.now() - started >= 10000) {
        forcedKill = true;
        if (matches) send('SIGKILL');
        await sleep(300);
        gone = !procStat(pid) || procStat(pid)?.starttime !== starttime;
      }
      if (!gone && Date.now() - started < 12000) {
        setTimeout(check, 100);
        return;
      }
      await sleep(150);
      const portClosed = await portRefuses(host, port);
      resolve({
        requested: true,
        sigterm_sent: sent,
        pid_gone: !procStat(pid) || procStat(pid)?.starttime !== starttime,
        exited_within_ms: Date.now() - started,
        forced_kill: forcedKill,
        port_closed: portClosed,
        ok: sent && gone && !forcedKill && portClosed,
      });
    };
    check();
    // Keep a handle on child exit ignoring errors; polling /proc is the source of truth.
    child.once('exit', () => {});
  });
}

async function main() {
  process.umask(0o077);
  const args = parseArgs(process.argv.slice(2));
  if (args.help) {
    usage();
    process.exit(0);
  }
  if (!args.binary) fail('--binary <rowser> (or ROWSER_BIN) is required; see --help');
  let binary;
  try {
    binary = fs.realpathSync(args.binary);
    fs.accessSync(binary, fs.constants.X_OK);
    if (!fs.statSync(binary).isFile()) throw new Error('not a file');
  } catch (err) {
    fail(`--binary is not an executable file: ${args.binary} (${err.message})`);
  }
  if (!Number.isInteger(args.port ?? 0) || (args.port !== null && (args.port < 1 || args.port > 65535))) fail('invalid --port');
  if (args.port === LIVE_PORT) fail('REFUSE: port 19988 is the live relay; use an isolated ephemeral port');
  if (!Number.isInteger(args.timeoutMs) || args.timeoutMs < 50 || args.timeoutMs > 10000) fail('--timeout-ms must be 50..10000');
  if (!Number.isInteger(args.stallBurst) || args.stallBurst < 1 || args.stallBurst > 64) fail('--stall-burst must be 1..64');
  if (!Number.isInteger(args.fakeOps) || args.fakeOps < 1 || args.fakeOps > 20) fail('--fake-ops must be 1..20');
  if (args.host !== '127.0.0.1' && args.host !== 'localhost') fail('--host must be 127.0.0.1 (loopback isolation)');

  const workdir = path.resolve(args.workdir);
  if (!workdir.startsWith('/tmp/opencode/') || workdir === '/tmp/opencode') {
    fail(`--workdir must resolve under /tmp/opencode/ (got ${workdir})`);
  }
  if (fs.existsSync(workdir)) {
    if (!fs.statSync(workdir).isDirectory()) fail(`--workdir exists and is not a directory: ${workdir}`);
    if (fs.readdirSync(workdir).length > 0) fail(`--workdir must be new or empty: ${workdir}`);
  } else {
    fs.mkdirSync(workdir, { recursive: true });
  }
  fs.chmodSync(workdir, 0o700);

  const home = path.join(workdir, 'home');
  const fakehome = path.join(workdir, 'fakehome');
  const xdg = path.join(workdir, 'xdg');
  const logs = path.join(workdir, 'logs');
  const results = path.join(workdir, 'results');
  const tmp = path.join(workdir, 'tmp');
  for (const dir of [
    home,
    fakehome,
    xdg,
    path.join(xdg, 'config'),
    path.join(xdg, 'data'),
    path.join(xdg, 'state'),
    path.join(xdg, 'cache'),
    logs,
    results,
    tmp,
  ]) {
    fs.mkdirSync(dir, { recursive: true });
  }
  fs.chmodSync(home, 0o700);
  fs.chmodSync(fakehome, 0o700);
  scanProcesses.workdir = workdir;

  const startedAt = Date.now();
  const errors = [];
  const record = {
    schema: 'rowser-stress-local-timeouts-v1',
    started_at: new Date().toISOString(),
    workdir,
    host: args.host,
    timeout_ms: args.timeoutMs,
    stall_burst: args.stallBurst,
    fake_ops: args.fakeOps,
    scope_note:
      'HTTP stalls target an isolated roswer serve; fake TCP/raw-WS endpoints test this script\'s raw client helpers only. Rust CDP/BiDi drivers are not invoked (no Chrome/Firefox); real driver timeout claims need a browser/driver lane.',
  };

  // ---- Preflight ----
  const pid558Before = pid558Alive();
  let port = args.port;
  if (port === null) {
    port = await ephemeralPort(args.host);
    while (port === LIVE_PORT) port = await ephemeralPort(args.host);
  }
  if (port === LIVE_PORT) fail('REFUSE: port 19988 is the live relay');
  const free = await portFree(args.host, port);
  const scanBefore = scanProcesses();
  const configBefore = fs.existsSync('/config');
  const preflight = {
    timestamp: new Date().toISOString(),
    binary,
    binary_bytes: fs.statSync(binary).size,
    binary_sha256: sha256File(binary),
    port,
    workdir,
    port_free: free,
    pid_558_alive: pid558Before,
    chrome_global_count: scanBefore.chrome.length,
    chrome_own_count: scanBefore.chromeOwn.length,
    zombies_global_count: scanBefore.zombies.length,
    config_dir_exists: configBefore,
  };
  const preflightErrors = [];
  if (port === LIVE_PORT) preflightErrors.push('forbidden port 19988');
  if (!free) preflightErrors.push(`port ${port} is not free`);
  if (!pid558Before) preflightErrors.push('live relay pid 558 is not alive');
  if (scanBefore.chromeOwn.length > 0) preflightErrors.push(`run-owned Chrome present before run: ${scanBefore.chromeOwn.length}`);
  if (scanBefore.zombies.length > 0) preflightErrors.push(`zombies present before run: ${scanBefore.zombies.length}`);
  preflight.ok = preflightErrors.length === 0;
  preflight.errors = preflightErrors;
  fs.writeFileSync(path.join(logs, 'preflight.json'), `${JSON.stringify(preflight, null, 2)}\n`, { mode: 0o600 });
  record.preflight = preflight;
  if (preflightErrors.length > 0) {
    console.error(`timeouts: preflight failed: ${preflightErrors.join('; ')}`);
    process.exit(1);
  }

  // ---- Start isolated relay (env -i equivalent, own session/PGID) ----
  const outFd = fs.openSync(path.join(logs, 'relay-stdout.log'), 'a', 0o600);
  const errFd = fs.openSync(path.join(logs, 'relay-stderr.log'), 'a', 0o600);
  const child = spawn(binary, ['serve'], {
    cwd: workdir,
    env: {
      PATH: '/usr/local/bin:/usr/bin:/bin',
      HOME: fakehome,
      TMPDIR: tmp,
      LANG: 'C',
      XDG_CONFIG_HOME: path.join(xdg, 'config'),
      XDG_DATA_HOME: path.join(xdg, 'data'),
      XDG_STATE_HOME: path.join(xdg, 'state'),
      XDG_CACHE_HOME: path.join(xdg, 'cache'),
      OPENCODE_BROWSER_HOME: home,
      OPENCODE_BROWSER_PORT: String(port),
      OPENCODE_BROWSER_AUTO_UPDATE: 'off',
      OPENCODE_BROWSER_UPDATE_CHECK: '0',
      OPENCODE_BROWSER_AUTOSTART: '0',
      OPENCODE_BROWSER_FIREFOX_DISCOVERY: '0',
    },
    detached: true,
    stdio: ['ignore', outFd, errFd],
  });
  fs.closeSync(outFd);
  fs.closeSync(errFd);
  const relayPid = child.pid;
  let spawnError = null;
  child.once('error', (err) => {
    spawnError = err;
  });
  if (!Number.isInteger(relayPid) || relayPid <= 1 || relayPid === LIVE_PID) {
    fail(`REFUSE: invalid relay pid ${relayPid}`);
  }
  const startStat = procStat(relayPid);
  const starttime = startStat?.starttime ?? null;
  if (!starttime) {
    const tail = (readText(path.join(logs, 'relay-stderr.log')) ?? '').split('\n').slice(-20).join('\n');
    fail(`isolated relay exited immediately${spawnError ? `: ${spawnError.message}` : ''}; stderr tail:\n${tail}`);
  }
  record.relay_pid = relayPid;
  record.relay_starttime = starttime;

  let version = null;
  let baseline = null;
  let httpStalls = null;
  let fakeScenarios = [];
  let stop = null;
  let cleanupErrors = [];

  try {
    try {
      version = await waitVersion({ host: args.host, port, pid: relayPid });
    } catch (err) {
      const tail = (readText(path.join(logs, 'relay-stderr.log')) ?? '').split('\n').slice(-20).join('\n');
      throw new Error(`${err.message}; stderr tail:\n${tail}`);
    }
    fs.writeFileSync(path.join(results, 'version.json'), `${JSON.stringify(version, null, 2)}\n`, { mode: 0o600 });
    record.version = { version: version.version, pid: version.pid, runtime: version.runtime, protocol: version.extensionProtocol ?? null };
    await sleep(150);
    baseline = sampleRelay(relayPid, home);
    record.baseline = briefSample(baseline);

    // ---- (a) Stalled HTTP header/body bursts ----
    const runWave = async (kind) => {
      const waveStarted = Date.now();
      const results = await Promise.all(
        Array.from({ length: args.stallBurst }, () => stalledHttp({ host: args.host, port, timeoutMs: args.timeoutMs, kind })),
      );
      const elapsed = results.map((r) => r.elapsedMs);
      const sorted = [...elapsed].sort((a, b) => a - b);
      const timeouts = results.filter((r) => r.outcome === 'client_timeout');
      const unexpected = results.filter((r) => r.outcome !== 'client_timeout');
      const bounded = results.every((r) => r.elapsedMs <= args.timeoutMs + GRACE_MS);
      const notEarly = results.every((r) => r.elapsedMs >= args.timeoutMs - 50);
      return {
        kind,
        sockets: args.stallBurst,
        timeouts: timeouts.length,
        unexpected: unexpected.length,
        bounded,
        not_early: notEarly,
        min_ms: sorted[0],
        median_ms: round(sorted[Math.floor(sorted.length / 2)]),
        max_ms: sorted[sorted.length - 1],
        wall_ms: Date.now() - waveStarted,
        bytes_received_total: results.reduce((a, r) => a + r.bytesReceived, 0),
        error_samples: unexpected.slice(0, 5),
        ok: timeouts.length === results.length && bounded && notEarly,
      };
    };
    const headerWave = await runWave('header');
    const bodyWave = await runWave('body');
    const afterHttp = await settleRelay(relayPid, home, baseline);
    const versionAfterHttp = await httpGet({ host: args.host, port, reqPath: '/version', timeoutMs: 1500 });
    let versionPidAfterHttp = null;
    try {
      versionPidAfterHttp = versionAfterHttp.ok ? JSON.parse(versionAfterHttp.body.toString('utf8')).pid : null;
    } catch {
      versionPidAfterHttp = null;
    }
    const uiAfterHttp = await httpGet({ host: args.host, port, reqPath: '/ui/', timeoutMs: 1500 });
    const relayAliveAfterHttp = versionAfterHttp.ok && versionAfterHttp.status === 200 && versionPidAfterHttp === relayPid;
    const httpChecks = {
      client_timeouts_bounded: headerWave.ok && bodyWave.ok,
      relay_alive_version_pid: relayAliveAfterHttp,
      relay_ui_200: uiAfterHttp.ok && uiAfterHttp.status === 200 && uiAfterHttp.bytes > 500,
      relay_pid_unchanged: afterHttp.alive && afterHttp.pid === relayPid && afterHttp.pids_count === baseline.pids_count,
      zombies_own_zero: afterHttp.zombies_own === 0,
      zombies_global_zero: afterHttp.zombies_global === 0,
      fds_near_baseline: Number.isFinite(afterHttp.fds) && afterHttp.fds <= baseline.fds + 2,
      threads_near_baseline: Number.isFinite(afterHttp.threads) && afterHttp.threads <= baseline.threads + 2,
      pids_at_baseline: afterHttp.pids_count === baseline.pids_count,
      rss_bounded: Number.isFinite(afterHttp.rss_kb) && afterHttp.rss_kb <= baseline.rss_kb + 8192,
    };
    httpStalls = {
      header: headerWave,
      body: bodyWave,
      after: briefSample(afterHttp),
      version_after: { ok: versionAfterHttp.ok, status: versionAfterHttp.status, pid: versionPidAfterHttp },
      ui_after: { ok: uiAfterHttp.ok, status: uiAfterHttp.status, bytes: uiAfterHttp.bytes },
      cgroup_delta: cgroupDelta(baseline, afterHttp),
      checks: httpChecks,
      ok: Object.values(httpChecks).every(Boolean),
    };
    record.http_stalls = httpStalls;
    if (!httpStalls.ok) errors.push(`http stall checks failed: ${JSON.stringify(httpChecks)}`);

    // ---- (b) Fake stalled TCP / WebSocket-like endpoints ----
    const fakeDefs = [
      { kind: 'silent_accept', mode: 'silent' },
      { kind: 'partial_upgrade', mode: 'partial_upgrade' },
      { kind: 'partial_frame', mode: 'partial_frame' },
      { kind: 'abrupt_rst', mode: 'rst' },
      { kind: 'connect_refused', mode: 'closed_port' },
    ];
    for (const def of fakeDefs) {
      const result = await runFakeScenario({
        host: args.host,
        mode: def.mode,
        kind: def.kind,
        ops: args.fakeOps,
        timeoutMs: args.timeoutMs,
      });
      fakeScenarios.push(result);
      if (!result.ok) errors.push(`fake scenario ${def.kind} failed`);
    }
    const versionAfterFake = await httpGet({ host: args.host, port, reqPath: '/version', timeoutMs: 1500 });
    let fakeVersionPid = null;
    try {
      fakeVersionPid = versionAfterFake.ok ? JSON.parse(versionAfterFake.body.toString('utf8')).pid : null;
    } catch {
      fakeVersionPid = null;
    }
    record.fake_endpoints = {
      scenarios: fakeScenarios,
      relay_alive_after: versionAfterFake.ok && versionAfterFake.status === 200 && fakeVersionPid === relayPid,
      ok: fakeScenarios.every((s) => s.ok) && versionAfterFake.ok && versionAfterFake.status === 200 && fakeVersionPid === relayPid,
    };
    if (!record.fake_endpoints.ok) errors.push('fake endpoint section failed');
  } catch (err) {
    errors.push(`section error: ${err?.message ?? String(err)}`);
  } finally {
    stop = await stopRelay(child, relayPid, starttime, args.host, port);
  }

  // ---- Final checks ----
  const scanAfter = scanProcesses();
  const leftovers = leftoverRunProcesses(workdir, home, fakehome);
  const homeEntries = walkEntries(home);
  const fakehomeEntries = walkEntries(fakehome);
  const expectedDirs = new Set(['logs', 'relays', `relays/${port}`]);
  const expectedFiles = new Set(['relay-token', 'logs/relay.log', `relays/${port}/last-port.json`, `relays/${port}/tabs.json`]);
  const unexpectedHome = [
    ...homeEntries.dirs.filter((d) => !expectedDirs.has(d)).map((d) => `dir:${d}`),
    ...homeEntries.files.filter((f) => !expectedFiles.has(f)).map((f) => `file:${f}`),
  ];
  const expectedHomeOk =
    unexpectedHome.length === 0 &&
    homeEntries.files.includes('relay-token') &&
    homeEntries.files.includes('logs/relay.log');
  let tokenMode = null;
  const tokenPath = path.join(home, 'relay-token');
  if (fs.existsSync(tokenPath)) tokenMode = `0o${(fs.statSync(tokenPath).mode & 0o777).toString(8)}`;
  const portClosedAfter = await portRefuses(args.host, port);
  const relayGone = !procStat(relayPid) || procStat(relayPid)?.starttime !== starttime;
  const pid558After = pid558Alive();
  const configAfter = fs.existsSync('/config');
  const finalChecks = {
    pid_558_alive: pid558After,
    chrome_own_zero: scanAfter.chromeOwn.length === 0,
    chrome_global_zero: scanAfter.chrome.length === 0,
    zombies_zero: scanAfter.zombies.length === 0,
    relay_gone: relayGone,
    port_closed: portClosedAfter,
    no_leftover_run_processes: leftovers.length === 0,
    home_expected_files_only: expectedHomeOk,
    fakehome_empty: fakehomeEntries.dirs.length === 0 && fakehomeEntries.files.length === 0,
    relay_token_mode_600: tokenMode === '0o600',
    config_dir_unchanged: configAfter === configBefore,
    relay_stopped_cleanly: Boolean(stop && stop.ok),
  };
  const mandatoryFinal = { ...finalChecks };
  // Global Chrome count is shared-host context; own-run markers are mandatory.
  delete mandatoryFinal.chrome_global_zero;
  if (!Object.values(mandatoryFinal).every(Boolean)) {
    const failed = Object.entries(mandatoryFinal).filter(([, v]) => !v).map(([k]) => k);
    errors.push(`final checks failed: ${failed.join(',')}`);
  }
  const ok = errors.length === 0 && Boolean(httpStalls?.ok) && Boolean(record.fake_endpoints?.ok);
  const totalRuntime = round((Date.now() - startedAt) / 1000, 3);
  record.ok = ok;
  record.runtime_s = totalRuntime;
  record.stop = stop;
  record.final_checks = finalChecks;
  record.final_details = {
    chrome: scanAfter.chrome,
    chrome_own: scanAfter.chromeOwn,
    chrome_global_count: scanAfter.chrome.length,
    chrome_own_count: scanAfter.chromeOwn.length,
    zombies: scanAfter.zombies,
    leftovers,
    home_dirs: homeEntries.dirs,
    home_files: homeEntries.files,
    unexpected_home: unexpectedHome,
    fakehome_entries: [...fakehomeEntries.dirs, ...fakehomeEntries.files].sort(),
    relay_token_mode: tokenMode,
    relay_gone: relayGone,
    port_closed: portClosedAfter,
    port,
    relay_pid: relayPid,
    loadavg: readText('/proc/loadavg')?.trim() ?? null,
  };
  record.errors = errors;
  fs.writeFileSync(path.join(results, 'timeouts.json'), `${JSON.stringify(record, null, 2)}\n`, { mode: 0o600 });

  const lines = [];
  lines.push(`Rowser local isolated timeout drill: ${ok ? 'PASS' : 'FAIL'}`);
  lines.push(`workdir=${workdir} port=${port} relay_pid=${relayPid} timeout_ms=${args.timeoutMs} runtime=${totalRuntime}s`);
  lines.push(`binary=${binary} bytes=${preflight.binary_bytes} sha256=${preflight.binary_sha256}`);
  lines.push(`version=${version ? `${version.version} pid=${version.pid} runtime=${version.runtime}` : 'missing'}`);
  if (httpStalls) {
    lines.push(
      `http-stalls: ok=${httpStalls.ok} header=${httpStalls.header.timeouts}/${httpStalls.header.sockets} ` +
        `ms=${httpStalls.header.min_ms}..${httpStalls.header.max_ms} body=${httpStalls.body.timeouts}/${httpStalls.body.sockets} ` +
        `ms=${httpStalls.body.min_ms}..${httpStalls.body.max_ms} relay_alive=${httpStalls.checks.relay_alive_version_pid} ` +
        `fds=${baseline?.fds}->${httpStalls.after.fds} threads=${baseline?.threads}->${httpStalls.after.threads} ` +
        `pids=${baseline?.pids_count}->${httpStalls.after.pids_count} rss_kb=${baseline?.rss_kb}->${httpStalls.after.rss_kb} ` +
        `zombies_own=${httpStalls.after.zombies_own} zombies_global=${httpStalls.after.zombies_global}`,
    );
  }
  if (record.fake_endpoints) {
    const parts = record.fake_endpoints.scenarios.map(
      (s) => `${s.scenario}=${s.ok ? 'ok' : 'FAIL'}(${s.results.map((r) => `${r.kind}@${r.elapsedMs}ms`).join(',')})`,
    );
    lines.push(`fake-endpoints: ok=${record.fake_endpoints.ok} ${parts.join(' ')}`);
  }
  lines.push(`stop: ${JSON.stringify(stop ? { exited_within_ms: stop.exited_within_ms, forced_kill: stop.forced_kill, port_closed: stop.port_closed, ok: stop.ok } : null)}`);
  lines.push(`final_checks=${JSON.stringify(finalChecks)} chrome_own=${scanAfter.chromeOwn.length} chrome_global=${scanAfter.chrome.length} zombies=${scanAfter.zombies.length} leftovers=${leftovers.length}`);
  lines.push('scope: fake endpoints test local raw client helpers only; Rust CDP/BiDi drivers not invoked; real driver timeouts need a browser/driver lane');
  if (errors.length > 0) lines.push(`errors=${JSON.stringify(errors)}`);
  const summaryText = `${lines.join('\n')}\n`;
  fs.writeFileSync(path.join(workdir, 'summary.txt'), summaryText, { mode: 0o600 });
  process.stdout.write(summaryText);
  process.exit(ok ? 0 : 1);
}

main().catch((err) => {
  console.error(`timeouts: fatal: ${err?.stack ?? err}`);
  process.exit(1);
});
