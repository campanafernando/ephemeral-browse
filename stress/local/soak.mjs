#!/usr/bin/env node
// Static paced soak against an isolated Rowser relay /ui/ static shell with 1 Hz proc sampling
// and clean SIGTERM stop (or --no-stop when an external harness owns the relay).
// Usage: node soak.mjs --port <p> --pid <relayPid> --out <json> [--duration 30] [--rps 100]
//                      [--state-dir <home>] [--no-stop] [--host 127.0.0.1] [--timeout-ms 5000]
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import path from 'node:path';
import process from 'node:process';
import { sample, summarize } from './proc.mjs';

const LIVE_PORT = 19988;
const LIVE_PID = 558;
const MAX_STOP_WAIT_MS = 10000;

function fail(message, code = 2) {
  console.error(`soak: ${message}`);
  process.exit(code);
}

function parseArgs(argv) {
  const args = {
    host: '127.0.0.1',
    port: null,
    pid: null,
    duration: 30,
    rps: 100,
    timeoutMs: 5000,
    stateDir: null,
    out: null,
    noStop: false,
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
      case '--duration': args.duration = Number(value()); break;
      case '--rps': args.rps = Number(value()); break;
      case '--timeout-ms': args.timeoutMs = Number(value()); break;
      case '--state-dir': args.stateDir = value(); break;
      case '--out': args.out = value(); break;
      case '--no-stop': args.noStop = true; break;
      default: fail(`unknown arg: ${key}`);
    }
  }
  return args;
}

const round = (n, digits = 3) => Number(n.toFixed(digits));
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function latencyStats(latencies) {
  if (latencies.length === 0) {
    return { count: 0, p50_ms: null, p95_ms: null, p99_ms: null, max_ms: null, min_ms: null, mean_ms: null };
  }
  const sorted = [...latencies].sort((a, b) => a - b);
  const pct = (p) => sorted[Math.min(sorted.length - 1, Math.max(0, Math.ceil((p / 100) * sorted.length) - 1))];
  const sum = sorted.reduce((a, b) => a + b, 0);
  return {
    count: sorted.length,
    p50_ms: round(pct(50)),
    p95_ms: round(pct(95)),
    p99_ms: round(pct(99)),
    max_ms: round(sorted[sorted.length - 1]),
    min_ms: round(sorted[0]),
    mean_ms: round(sum / sorted.length),
  };
}

function cgroupDelta(before, after) {
  const b = before?.cpu_stat ?? {};
  const a = after?.cpu_stat ?? {};
  const bm = before?.memory_events ?? {};
  const am = after?.memory_events ?? {};
  const num = (v) => (Number.isFinite(v) ? v : null);
  const sub = (x, y) => (x !== null && y !== null ? y - x : null);
  return {
    nr_periods_delta: sub(num(b.nr_periods), num(a.nr_periods)),
    nr_throttled_delta: sub(num(b.nr_throttled), num(a.nr_throttled)),
    throttled_usec_delta: sub(num(b.throttled_usec), num(a.throttled_usec)),
    oom_kill_delta: sub(num(bm.oom_kill), num(am.oom_kill)),
  };
}

function httpRequest({ host, port, timeoutMs, agent, method, reqPath, headers = {}, collectBody = false }) {
  return new Promise((resolve) => {
    const start = process.hrtime.bigint();
    let done = false;
    const finish = (ok, status, bytes, err, body) => {
      if (done) return;
      done = true;
      resolve({ ok, status, bytes, err, body, elapsedMs: Number(process.hrtime.bigint() - start) / 1e6 });
    };
    const request = http.request(
      { host, port, method, path: reqPath, headers: { Host: `${host}:${port}`, ...headers }, agent: agent ?? false },
      (res) => {
        let bytes = 0;
        const chunks = collectBody ? [] : null;
        res.on('data', (chunk) => {
          bytes += chunk.length;
          if (chunks) chunks.push(chunk);
        });
        res.on('end', () => finish(true, res.statusCode, bytes, null, chunks ? Buffer.concat(chunks) : null));
        res.on('error', (e) => finish(false, res.statusCode ?? 0, bytes, e.code || e.message, null));
      },
    );
    request.setTimeout(timeoutMs, () => request.destroy(new Error('timeout')));
    request.on('error', (e) => finish(false, 0, 0, e.code || e.message, null));
    request.end();
  });
}

function headerRequest(args, method, reqPath) {
  return new Promise((resolve, reject) => {
    const request = http.request(
      {
        host: args.host,
        port: args.port,
        method,
        path: reqPath,
        headers: { Host: `${args.host}:${args.port}` },
        agent: false,
      },
      (res) => {
        res.resume();
        res.on('end', () => resolve({ status: res.statusCode, headers: res.headers }));
      },
    );
    request.setTimeout(args.timeoutMs, () => request.destroy(new Error('timeout')));
    request.on('error', (e) => reject(e));
    request.end();
  });
}

async function discoverWithHeaders(args) {
  const version = await httpRequest({
    host: args.host,
    port: args.port,
    timeoutMs: args.timeoutMs,
    method: 'GET',
    reqPath: '/version',
    collectBody: true,
  });
  if (!version.ok || version.status !== 200) fail(`relay /version unreachable on port ${args.port}: ${version.err || version.status}`, 1);
  const versionJson = JSON.parse(version.body.toString('utf8'));
  if (versionJson.pid !== args.pid) fail(`REFUSE: /version pid ${versionJson.pid} != expected ${args.pid}`, 2);
  if (versionJson.pid === LIVE_PID) fail('REFUSE: /version pid is live pid 558', 2);

  const index = await httpRequest({
    host: args.host,
    port: args.port,
    timeoutMs: args.timeoutMs,
    method: 'GET',
    reqPath: '/ui/',
    collectBody: true,
  });
  if (!index.ok || index.status !== 200) fail(`cannot fetch /ui/: ${index.err || index.status}`, 1);
  const indexHead = await headerRequest(args, 'HEAD', '/ui/');
  const etag = indexHead.headers.etag;
  const indexBody = index.body?.toString('utf8') ?? '';
  const assets = [...new Set([...indexBody.matchAll(/\/ui\/assets\/[A-Za-z0-9._/-]+/g)].map((m) => m[0]))].sort();
  if (!etag || assets.length < 2) fail(`missing etag/assets on /ui/ (etag=${Boolean(etag)}, assets=${assets.length})`, 1);
  const assetHead = await headerRequest(args, 'HEAD', assets[0]);
  const assetEtag = assetHead.headers.etag;
  if (!assetEtag) fail('missing asset etag', 1);
  return { version: versionJson, etag, assets, assetEtag };
}

function buildMix(discovery) {
  const { etag, assets, assetEtag } = discovery;
  return [
    ...Array(8).fill({ method: 'GET', path: '/ui/', expect: 200, headers: {} }),
    ...Array(3).fill({ method: 'GET', path: '/version', expect: 200, headers: {} }),
    { method: 'GET', path: '/ui', expect: 308, headers: {} },
    { method: 'GET', path: assets[0], expect: 200, headers: {} },
    { method: 'GET', path: assets[1], expect: 200, headers: {} },
    { method: 'GET', path: '/ui/miss', expect: 404, headers: {} },
    { method: 'GET', path: '/ui/', expect: 304, headers: { 'If-None-Match': etag } },
    { method: 'GET', path: assets[0], expect: 304, headers: { 'If-None-Match': `W/${assetEtag}` } },
    { method: 'GET', path: '/tools', expect: 401, headers: {} },
  ];
}

function pidGone(pid) {
  return !fs.existsSync(`/proc/${pid}`);
}

function countZombiesGlobal() {
  let count = 0;
  try {
    for (const name of fs.readdirSync('/proc')) {
      if (!/^\d+$/.test(name)) continue;
      try {
        const raw = fs.readFileSync(`/proc/${name}/stat`, 'utf8');
        const close = raw.lastIndexOf(')');
        if (close < 0) continue;
        const state = raw.slice(close + 2).trim().split(/\s+/)[0];
        if (state === 'Z') count += 1;
      } catch {
        // process vanished during scan
      }
    }
  } catch {
    return null;
  }
  return count;
}

function portRefusesConnections(host, port) {
  return new Promise((resolve) => {
    const socket = net.connect({ host, port });
    let done = false;
    const finish = (closed) => {
      if (done) return;
      done = true;
      socket.destroy();
      resolve(closed);
    };
    socket.setTimeout(1000, () => finish(false));
    socket.once('connect', () => finish(false));
    socket.once('error', (e) => finish(e.code === 'ECONNREFUSED' || e.code === 'ECONNRESET'));
  });
}

function buildFlatness(loadSummary, baseline, finalSample) {
  const thresholds = {
    rss_kb_growth_max: 2048,
    pss_kb_growth_max: 2048,
    fds_idle_abs_delta_max: 2,
    threads_abs_delta_max: 2,
    pids_abs_delta_max: 0,
    state_bytes_abs_delta_max: 4096,
  };
  const m = loadSummary.metrics ?? {};
  const withinAbs = (summary, limit) => Boolean(summary) && Math.abs(summary.delta) <= limit;
  const noGrowth = (summary, limit) => Boolean(summary) && summary.delta <= limit;
  // Client keep-alive sockets count as relay fds during load, so fds flatness compares idle
  // baseline vs final after the client agent is closed; the load-tick max/slope stay reported.
  const idleFdsDelta =
    Number.isFinite(baseline.fds) && Number.isFinite(finalSample.fds) ? finalSample.fds - baseline.fds : null;
  const checks = {
    // Leak check: growth is bounded; reclaim/drop (negative delta) is allowed and reported.
    rss_no_growth: noGrowth(m.rss_kb, thresholds.rss_kb_growth_max),
    pss_no_growth: noGrowth(m.pss_kb, thresholds.pss_kb_growth_max),
    fds_flat: idleFdsDelta !== null && Math.abs(idleFdsDelta) <= thresholds.fds_idle_abs_delta_max,
    threads_flat: withinAbs(m.threads, thresholds.threads_abs_delta_max),
    pids_flat: withinAbs(m.pids_count, thresholds.pids_abs_delta_max),
    state_bytes_flat: withinAbs(loadSummary.state?.bytes, thresholds.state_bytes_abs_delta_max),
  };
  return {
    ok: Object.values(checks).every(Boolean),
    thresholds,
    checks,
    fds_idle_delta: idleFdsDelta,
    fds_load_tick_max: m.fds?.max ?? null,
    slope_per_min: {
      rss_kb: m.rss_kb?.slope_per_min ?? null,
      pss_kb: m.pss_kb?.slope_per_min ?? null,
      fds: m.fds?.slope_per_min ?? null,
      threads: m.threads?.slope_per_min ?? null,
      pids: m.pids_count?.slope_per_min ?? null,
      state_bytes: loadSummary.state?.bytes?.slope_per_min ?? null,
    },
  };
}

async function stopRelay(pid, host, port, treePids) {
  if (pid === LIVE_PID) throw new Error('REFUSE: never stop pid 558');
  const sentAt = Date.now();
  let sent = false;
  try {
    process.kill(pid, 'SIGTERM');
    sent = true;
  } catch (e) {
    if (e.code !== 'ESRCH') throw e;
  }
  let exited = pidGone(pid);
  let waitedMs = 0;
  while (!exited && Date.now() - sentAt <= MAX_STOP_WAIT_MS) {
    await sleep(100);
    if (pidGone(pid)) {
      exited = true;
      break;
    }
  }
  waitedMs = Date.now() - sentAt;
  let forcedKill = false;
  if (!exited) {
    try {
      process.kill(pid, 'SIGKILL');
    } catch {
      // already gone
    }
    forcedKill = true;
    const killAt = Date.now();
    while (Date.now() - killAt <= 2000) {
      if (pidGone(pid)) {
        exited = true;
        break;
      }
      await sleep(100);
    }
    waitedMs = Date.now() - sentAt;
  }
  await sleep(150);
  const portClosed = await portRefusesConnections(host, port);
  const treeGone = treePids.every((childPid) => pidGone(childPid));
  const zombiesAfter = countZombiesGlobal();
  return {
    requested: true,
    sigterm_sent: sent,
    exited,
    forced_kill: forcedKill,
    exited_within_ms: waitedMs,
    pid_gone: pidGone(pid),
    port_closed: portClosed,
    tree_gone: treeGone,
    zombies_after: zombiesAfter,
    ok: sent && exited && !forcedKill && portClosed && treeGone && zombiesAfter === 0,
  };
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  if (!Number.isInteger(args.port) || args.port <= 0 || args.port > 65535) fail('invalid --port');
  if (args.port === LIVE_PORT) fail('REFUSE: port 19988 is the live relay; use an isolated ephemeral port');
  if (!Number.isInteger(args.pid) || args.pid <= 1) fail('missing/invalid --pid');
  if (args.pid === LIVE_PID) fail('REFUSE: pid 558 is the live relay');
  if (!args.out) fail('missing --out');
  if (!(args.duration > 0)) fail('--duration must be > 0');
  if (!(args.rps > 0)) fail('--rps must be > 0');
  if (!(args.timeoutMs > 0)) fail('--timeout-ms must be > 0');
  const stateDir = args.stateDir ? path.resolve(args.stateDir) : null;

  const discovery = await discoverWithHeaders(args);
  const mix = buildMix(discovery);
  // Validate every mix entry once before starting the soak.
  for (const entry of mix) {
    const probe = await httpRequest({
      host: args.host,
      port: args.port,
      timeoutMs: args.timeoutMs,
      method: entry.method,
      reqPath: entry.path,
      headers: entry.headers,
    });
    if (!probe.ok || probe.status !== entry.expect) {
      fail(`mix preflight bad for ${entry.method} ${entry.path}: expected ${entry.expect}, got ${probe.ok ? probe.status : probe.err}`, 1);
    }
  }

  const samples = [];
  const takeSample = (phase) => {
    let snap;
    try {
      snap = sample({ pid: args.pid, stateDir });
    } catch (e) {
      snap = { t_ms: Date.now(), pid: args.pid, alive: false, error: String(e?.message ?? e) };
    }
    const record = { ...snap, phase };
    samples.push(record);
    return record;
  };

  const baseline = takeSample('baseline');
  const agent = new http.Agent({ keepAlive: true, maxSockets: 32, maxFreeSockets: 32 });
  const latencies = [];
  const errorSamples = [];
  const statusCounts = {};
  let issued = 0;
  let errors = 0;
  let mismatches = 0;
  let timeouts = 0;
  let bytes = 0;
  let maxInFlight = 0;
  const inFlight = new Set();

  const startNs = process.hrtime.bigint();
  const sampler = setInterval(() => takeSample('load'), 1000);
  const durationNs = BigInt(Math.round(args.duration * 1e9));
  const intervalNs = BigInt(Math.max(1, Math.round((1e9 / args.rps))));
  const endNs = startNs + durationNs;

  const launched = (async () => {
    for (let i = 0; ; i += 1) {
      const due = startNs + BigInt(i) * intervalNs;
      if (due >= endNs) break;
      const now = process.hrtime.bigint();
      if (due > now) await sleep(Number(due - now) / 1e6);
      if (process.hrtime.bigint() >= endNs) break;
      const entry = mix[i % mix.length];
      issued += 1;
      let p;
      p = httpRequest({
        host: args.host,
        port: args.port,
        timeoutMs: args.timeoutMs,
        method: entry.method,
        reqPath: entry.path,
        headers: entry.headers,
        agent,
      })
        .then((res) => {
          latencies.push(res.elapsedMs);
          if (!res.ok) {
            errors += 1;
            if (res.err === 'timeout') timeouts += 1;
            if (errorSamples.length < 10) errorSamples.push({ i, path: entry.path, err: res.err });
          } else if (res.status !== entry.expect) {
            mismatches += 1;
            if (errorSamples.length < 10) errorSamples.push({ i, path: entry.path, expected: entry.expect, got: res.status });
          } else {
            bytes += res.bytes;
            statusCounts[res.status] = (statusCounts[res.status] ?? 0) + 1;
          }
        })
        .finally(() => inFlight.delete(p));
      inFlight.add(p);
      if (inFlight.size > maxInFlight) maxInFlight = inFlight.size;
    }
  })();

  await launched;
  await Promise.all([...inFlight]);
  const elapsedSec = Number(process.hrtime.bigint() - startNs) / 1e9;
  clearInterval(sampler);
  agent.destroy();
  await sleep(300);
  const finalSample = takeSample('final');

  // Relay must still be our isolated pid at end of load.
  let relayAliveAtEnd = false;
  let endPid = null;
  try {
    const probe = await httpRequest({
      host: args.host,
      port: args.port,
      timeoutMs: args.timeoutMs,
      method: 'GET',
      reqPath: '/version',
      collectBody: true,
    });
    if (probe.ok && probe.status === 200) {
      const j = JSON.parse(probe.body.toString('utf8'));
      endPid = j.pid ?? null;
      relayAliveAtEnd = endPid === args.pid && endPid !== LIVE_PID;
    }
  } catch {
    relayAliveAtEnd = false;
  }

  let stopResult;
  if (args.noStop) {
    stopResult = {
      requested: false,
      skipped: true,
      reason: '--no-stop',
      ok: true,
      pid_gone: false,
      port_closed: null,
    };
  } else if (!relayAliveAtEnd && pidGone(args.pid)) {
    stopResult = {
      requested: true,
      skipped_already_gone: true,
      sigterm_sent: false,
      exited: true,
      forced_kill: false,
      pid_gone: true,
      port_closed: await portRefusesConnections(args.host, args.port),
      tree_gone: (finalSample.pids ?? []).every((p) => pidGone(p)),
      zombies_after: countZombiesGlobal(),
      ok: false,
    };
  } else {
    stopResult = await stopRelay(args.pid, args.host, args.port, finalSample.pids ?? [args.pid]);
  }

  const loadSamples = samples.filter((s) => s.phase === 'load' || s.phase === 'final');
  const loadSummary = summarize(loadSamples);
  const allProc = summarize(samples);
  const flatness = buildFlatness(loadSummary, baseline, finalSample);
  // Own relay tree must never have zombies; global zombies must be 0 at baseline, final and after
  // stop. A transient external zombie between 1 Hz ticks (shared host/concurrent lanes) is reported
  // in proc.summary.zombies.global_max instead of failing the soak.
  const zombiesOk =
    (allProc.zombies?.own_max ?? 0) === 0 &&
    (baseline.zombies_global ?? 0) === 0 &&
    (finalSample.zombies_global ?? 0) === 0 &&
    (args.noStop || stopResult.zombies_after === 0);
  const checks = {
    forbidden_port_or_pid: args.port !== LIVE_PORT && args.pid !== LIVE_PID && endPid !== LIVE_PID,
    version_pid_matched: discovery.version.pid === args.pid,
    no_errors_mismatches_timeouts: errors === 0 && mismatches === 0 && timeouts === 0,
    relay_alive_at_end: relayAliveAtEnd,
    flatness: flatness.ok,
    zombies_zero: zombiesOk,
    stop_clean: args.noStop ? true : Boolean(stopResult.ok),
  };
  const ok = Object.values(checks).every(Boolean);

  const result = {
    schema: 'rowser-stress-soak-v1',
    ok,
    started_at_iso: baseline.t_iso ?? null,
    finished_at_iso: finalSample.t_iso ?? new Date().toISOString(),
    config: {
      host: args.host,
      port: args.port,
      pid: args.pid,
      duration_s: args.duration,
      target_rps: args.rps,
      timeout_ms: args.timeoutMs,
      state_dir: stateDir,
      stop_requested: !args.noStop,
    },
    discovery: {
      relay_version: discovery.version.version ?? null,
      relay_runtime: discovery.version.runtime ?? null,
      index_etag: discovery.etag,
      assets: discovery.assets,
      mix_entries: mix.length,
    },
    workload: {
      issued,
      completed: latencies.length,
      elapsed_s: round(elapsedSec),
      achieved_rps: round(latencies.length / Math.max(elapsedSec, 0.001), 2),
      max_in_flight: maxInFlight,
      latencies_ms: latencyStats(latencies),
      errors,
      mismatches,
      timeouts,
      error_samples: errorSamples,
      response_bytes: bytes,
      status_counts: statusCounts,
    },
    proc: {
      baseline: {
        pid: baseline.pid ?? null,
        alive: baseline.alive ?? null,
        rss_kb: baseline.rss_kb ?? null,
        pss_kb: baseline.pss_kb ?? null,
        hwm_kb: baseline.hwm_kb ?? null,
        fds: baseline.fds ?? null,
        threads: baseline.threads ?? null,
        pids: baseline.pids_count ?? null,
        zombies_global: baseline.zombies_global ?? null,
      },
      final: {
        pid: finalSample.pid ?? null,
        alive: finalSample.alive ?? null,
        rss_kb: finalSample.rss_kb ?? null,
        pss_kb: finalSample.pss_kb ?? null,
        hwm_kb: finalSample.hwm_kb ?? null,
        fds: finalSample.fds ?? null,
        threads: finalSample.threads ?? null,
        pids: finalSample.pids_count ?? null,
        zombies_global: finalSample.zombies_global ?? null,
      },
      summary: loadSummary,
    },
    flatness,
    host: {
      loadavg_before: baseline.loadavg ?? null,
      loadavg_after: finalSample.loadavg ?? null,
      cgroup_before: baseline.cgroup ?? null,
      cgroup_after: finalSample.cgroup ?? null,
      delta: cgroupDelta(baseline.cgroup, finalSample.cgroup),
    },
    stop: stopResult,
    checks,
    series: samples,
  };

  fs.mkdirSync(path.dirname(path.resolve(args.out)), { recursive: true });
  fs.writeFileSync(args.out, JSON.stringify(result, null, 2) + '\n');
  const brief = {
    ok,
    config: result.config,
    workload: result.workload,
    proc_baseline: result.proc.baseline,
    proc_final: result.proc.final,
    proc_slope_per_min: {
      rss_kb: loadSummary.metrics.rss_kb?.slope_per_min ?? null,
      pss_kb: loadSummary.metrics.pss_kb?.slope_per_min ?? null,
      fds: loadSummary.metrics.fds?.slope_per_min ?? null,
      threads: loadSummary.metrics.threads?.slope_per_min ?? null,
      pids: loadSummary.metrics.pids_count?.slope_per_min ?? null,
    },
    proc_cpu: loadSummary.cpu,
    flatness: {
      ok: flatness.ok,
      checks: flatness.checks,
      thresholds: flatness.thresholds,
      fds_idle_delta: flatness.fds_idle_delta,
      fds_load_tick_max: flatness.fds_load_tick_max,
    },
    throttle_delta: result.host.delta,
    stop: stopResult,
    checks,
  };
  console.log(JSON.stringify(brief));
  process.exit(ok ? 0 : 1);
}

main().catch((e) => {
  console.error(`soak: fatal: ${e?.stack ?? e}`);
  process.exit(1);
});
