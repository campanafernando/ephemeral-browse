#!/usr/bin/env node
// Progressive closed-loop HTTP ramp against an isolated Rowser relay /ui/ static shell.
// Usage: node ramp.mjs --port <p> --pid <relayPid> --out <json> [--steps 1,4,8,16,32,64]
//                     [--seconds 3] [--warmup 1] [--cooldown 1] [--state-dir <home>] [--host 127.0.0.1]
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { sample, summarize } from './proc.mjs';

const LIVE_PORT = 19988;
const LIVE_PID = 558;

function fail(message, code = 2) {
  console.error(`ramp: ${message}`);
  process.exit(code);
}

function parseArgs(argv) {
  const args = {
    host: '127.0.0.1',
    port: null,
    pid: null,
    steps: '1,4,8,16,32,64',
    seconds: 3,
    warmup: 1,
    cooldown: 1,
    timeoutMs: 5000,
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
      case '--steps': args.steps = value(); break;
      case '--seconds': args.seconds = Number(value()); break;
      case '--warmup': args.warmup = Number(value()); break;
      case '--cooldown': args.cooldown = Number(value()); break;
      case '--timeout-ms': args.timeoutMs = Number(value()); break;
      case '--state-dir': args.stateDir = value(); break;
      case '--out': args.out = value(); break;
      default: fail(`unknown arg: ${key}`);
    }
  }
  return args;
}

function parseSteps(raw) {
  const steps = raw.split(',').map((s) => Number.parseInt(s.trim(), 10));
  if (steps.length === 0 || steps.some((n) => !Number.isInteger(n) || n <= 0 || n > 512)) fail(`bad --steps: ${raw}`);
  return steps;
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

function clampNonNegative(n) {
  return Number.isFinite(n) && n >= 0 ? n : 0;
}

function httpRequest({ host, port, timeoutMs, agent, method, reqPath, headers = {}, collectBody = false }) {
  return new Promise((resolve) => {
    const start = process.hrtime.bigint();
    let done = false;
    const finish = (ok, status, bytes, err, body) => {
      if (done) return;
      done = true;
      resolve({
        ok,
        status,
        bytes,
        err,
        body,
        elapsedMs: Number(process.hrtime.bigint() - start) / 1e6,
      });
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

// Header-aware probe for ETag discovery (the load request helper has no header surface).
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

function buildMix(discovery) {
  const { etag, assets, assetEtag } = discovery;
  const mix = [
    ...Array(8).fill({ method: 'GET', path: '/ui/', expect: 200, headers: {} }),
    ...Array(3).fill({ method: 'GET', path: '/version', expect: 200, headers: {} }),
    { method: 'GET', path: '/ui', expect: 308, headers: {} },
    { method: 'GET', path: assets[0], expect: 200, headers: {} },
    { method: 'GET', path: assets[1], expect: 200, headers: {} },
    { method: 'GET', path: assets[2] ?? assets[0], expect: 200, headers: {} },
    { method: 'GET', path: '/ui/', expect: 304, headers: { 'If-None-Match': etag } },
    { method: 'GET', path: assets[0], expect: 304, headers: { 'If-None-Match': `W/${assetEtag}` } },
    { method: 'GET', path: '/ui/miss', expect: 404, headers: {} },
    { method: 'GET', path: '/tools', expect: 401, headers: {} },
  ];
  return mix;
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

async function main() {
  const args = parseArgs(process.argv.slice(2));
  if (!Number.isInteger(args.port) || args.port <= 0 || args.port > 65535) fail(`invalid --port`);
  if (args.port === LIVE_PORT) fail('REFUSE: port 19988 is the live relay; use an isolated ephemeral port');
  if (!Number.isInteger(args.pid) || args.pid <= 1) fail('missing/invalid --pid');
  if (args.pid === LIVE_PID) fail('REFUSE: pid 558 is the live relay');
  if (!args.out) fail('missing --out');
  if (!(args.seconds > 0)) fail('--seconds must be > 0');
  if (!(args.warmup >= 0) || !(args.cooldown >= 0)) fail('--warmup/--cooldown must be >= 0');
  if (!(args.timeoutMs > 0)) fail('--timeout-ms must be > 0');
  const steps = parseSteps(args.steps);
  const stateDir = args.stateDir ? path.resolve(args.stateDir) : null;

  const discovery = await discoverWithHeaders(args);
  const mix = buildMix(discovery);

  // Validate every mix entry once before any load.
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
  const takeSample = (meta) => {
    let snap;
    try {
      snap = sample({ pid: args.pid, stateDir });
    } catch (e) {
      snap = { t_ms: Date.now(), pid: args.pid, alive: false, error: String(e?.message ?? e) };
    }
    const record = { ...snap, phase: meta.name, step: meta.step ?? null, concurrency: meta.concurrency ?? null };
    samples.push(record);
    return record;
  };

  let currentPhase = { name: 'baseline', step: null, concurrency: null };
  const baseline = takeSample({ name: 'baseline' });
  const sampler = setInterval(() => takeSample(currentPhase), 1000);

  let requestIndex = 0;
  async function runPhase(name, concurrency, durationMs, meta = {}) {
    const agent = new http.Agent({ keepAlive: true, maxSockets: concurrency, maxFreeSockets: concurrency });
    const latencies = [];
    const errorSamples = [];
    const statusCounts = {};
    let requests = 0;
    let errors = 0;
    let timeouts = 0;
    let mismatches = 0;
    let bytes = 0;
    const startedAt = Date.now();
    const deadline = startedAt + durationMs;

    const worker = async () => {
      while (Date.now() < deadline) {
        const my = requestIndex;
        requestIndex += 1;
        const entry = mix[my % mix.length];
        const res = await httpRequest({
          host: args.host,
          port: args.port,
          timeoutMs: args.timeoutMs,
          method: entry.method,
          reqPath: entry.path,
          headers: entry.headers,
          agent,
        });
        requests += 1;
        latencies.push(res.elapsedMs);
        if (!res.ok) {
          errors += 1;
          if (res.err === 'timeout') timeouts += 1;
          if (errorSamples.length < 10) errorSamples.push({ path: entry.path, err: res.err });
        } else if (res.status !== entry.expect) {
          mismatches += 1;
          if (errorSamples.length < 10) errorSamples.push({ path: entry.path, expected: entry.expect, got: res.status });
        } else {
          bytes += res.bytes;
          statusCounts[res.status] = (statusCounts[res.status] ?? 0) + 1;
        }
        if (!res.ok) await sleep(50);
      }
    };
    const wallStart = process.hrtime.bigint();
    await Promise.all(Array.from({ length: concurrency }, () => worker()));
    const wallMs = Number(process.hrtime.bigint() - wallStart) / 1e6;
    agent.destroy();
    const wallSec = Math.max(wallMs / 1000, 0.001);
    const stats = latencyStats(latencies);
    return {
      phase: name,
      ...meta,
      concurrency,
      requests,
      wall_sec: round(wallSec),
      rps: round(requests / wallSec, 1),
      ...stats,
      errors,
      mismatches,
      timeouts,
      response_bytes: bytes,
      status_counts: statusCounts,
      error_samples: errorSamples,
    };
  }

  let warmupResult = null;
  let totalErrors = 0;
  let totalTimeouts = 0;
  let totalMismatches = 0;

  const addTotals = (r) => {
    totalErrors += r.errors;
    totalTimeouts += r.timeouts;
    totalMismatches += r.mismatches;
  };

  if (args.warmup > 0) {
    currentPhase = { name: 'warmup', step: null, concurrency: 1 };
    warmupResult = await runPhase('warmup', 1, args.warmup * 1000);
    addTotals(warmupResult);
  }

  const stepResults = [];
  for (let i = 0; i < steps.length; i += 1) {
    const concurrency = steps[i];
    currentPhase = { name: 'step', step: i, concurrency };
    takeSample({ name: 'step', step: i, concurrency });
    const result = await runPhase(`step-${i}`, concurrency, args.seconds * 1000, { step: i });
    takeSample({ name: 'step', step: i, concurrency });
    addTotals(result);
    const stepSamples = samples.filter((s) => s.phase === 'step' && s.step === i);
    result.proc = summarize(stepSamples);
    stepResults.push(result);
    if (args.cooldown > 0 && i < steps.length - 1) {
      currentPhase = { name: 'cooldown', step: null, concurrency: null };
      takeSample({ name: 'cooldown', step: null, concurrency: null });
      await sleep(args.cooldown * 1000);
    }
  }

  currentPhase = { name: 'cooldown', step: null, concurrency: null };
  if (args.cooldown > 0) {
    takeSample({ name: 'cooldown', step: null, concurrency: null });
    await sleep(args.cooldown * 1000);
  }
  const finalSample = takeSample({ name: 'final' });
  clearInterval(sampler);

  // Relay must still be our isolated pid after the ramp.
  let aliveAfter = false;
  let afterPid = null;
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
      afterPid = j.pid ?? null;
      aliveAfter = afterPid === args.pid && afterPid !== LIVE_PID;
    }
  } catch {
    aliveAfter = false;
  }

  const overallProc = summarize(samples);
  // Own relay tree must never have zombies; global zombies must be 0 at start/end. A transient
  // external zombie between ticks (other lanes on a shared host) is reported via global_max but
  // does not fail the phase because this harness cannot own it.
  const zombiesOk =
    (overallProc.zombies?.own_max ?? 0) === 0 &&
    (baseline.zombies_global ?? 0) === 0 &&
    (finalSample.zombies_global ?? 0) === 0;
  const forbiddenOk = args.port !== LIVE_PORT && args.pid !== LIVE_PID && afterPid !== LIVE_PID;
  const checks = {
    forbidden_port_or_pid: forbiddenOk,
    version_pid_matched: discovery.version.pid === args.pid && discovery.version.pid !== LIVE_PID,
    relay_alive_after: aliveAfter,
    no_errors_mismatches_timeouts: totalErrors === 0 && totalMismatches === 0 && totalTimeouts === 0,
    zombies_zero: zombiesOk,
  };
  const ok = Object.values(checks).every(Boolean);

  const result = {
    schema: 'rowser-stress-ramp-v1',
    ok,
    started_at_iso: baseline.t_iso ?? null,
    finished_at_iso: finalSample.t_iso ?? new Date().toISOString(),
    config: {
      host: args.host,
      port: args.port,
      pid: args.pid,
      steps,
      seconds: args.seconds,
      warmup_s: args.warmup,
      cooldown_s: args.cooldown,
      timeout_ms: args.timeoutMs,
      state_dir: stateDir,
    },
    discovery: {
      relay_version: discovery.version.version ?? null,
      relay_runtime: discovery.version.runtime ?? null,
      index_etag: discovery.etag,
      assets: discovery.assets,
      mix_entries: mix.length,
    },
    warmup: warmupResult,
    steps: stepResults,
    totals: {
      requests: stepResults.reduce((a, s) => a + s.requests, 0),
      errors: totalErrors,
      mismatches: totalMismatches,
      timeouts: totalTimeouts,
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
      summary: overallProc,
    },
    host: {
      loadavg_before: baseline.loadavg ?? null,
      loadavg_after: finalSample.loadavg ?? null,
      cgroup_before: baseline.cgroup ?? null,
      cgroup_after: finalSample.cgroup ?? null,
      delta: cgroupDelta(baseline.cgroup, finalSample.cgroup),
    },
    checks,
    series: samples,
  };

  fs.mkdirSync(path.dirname(path.resolve(args.out)), { recursive: true });
  fs.writeFileSync(args.out, JSON.stringify(result, null, 2) + '\n');
  const brief = {
    ok,
    config: { port: args.port, pid: args.pid, steps, seconds: args.seconds, warmup_s: args.warmup, cooldown_s: args.cooldown },
    totals: result.totals,
    steps: stepResults.map((s) => ({
      concurrency: s.concurrency,
      requests: s.requests,
      rps: s.rps,
      p50_ms: s.p50_ms,
      p95_ms: s.p95_ms,
      p99_ms: s.p99_ms,
      max_ms: s.max_ms,
      errors: s.errors,
      mismatches: s.mismatches,
      timeouts: s.timeouts,
      proc: s.proc?.metrics
        ? {
            rss_first_last: [s.proc.metrics.rss_kb?.first ?? null, s.proc.metrics.rss_kb?.last ?? null],
            pss_first_last: [s.proc.metrics.pss_kb?.first ?? null, s.proc.metrics.pss_kb?.last ?? null],
            fds_first_last: [s.proc.metrics.fds?.first ?? null, s.proc.metrics.fds?.last ?? null],
            threads_first_last: [s.proc.metrics.threads?.first ?? null, s.proc.metrics.threads?.last ?? null],
            pids_max: s.proc.metrics.pids_count?.max ?? null,
          }
        : null,
    })),
    proc_baseline: result.proc.baseline,
    proc_final: result.proc.final,
    throttle_delta: result.host.delta,
    checks,
  };
  console.log(JSON.stringify(brief));
  process.exit(ok ? 0 : 1);
}

main().catch((e) => {
  console.error(`ramp: fatal: ${e?.stack ?? e}`);
  process.exit(1);
});
