#!/usr/bin/env node
// Shared /proc sampler for isolated Rowser relay stress runs (std lib only, no deps).
// Usage (standalone): node proc.mjs --pid <pid> [--state-dir <path>]
import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { pathToFileURL } from 'node:url';

export const CLK_TCK = 100; // Linux USER_HZ on this host; /proc/<pid>/stat ticks are in CLK_TCK units.
const PAGE_KB = 4; // Linux x86_64 page size kB fallback when /proc/<pid>/status is unavailable.

function readText(file) {
  try {
    return fs.readFileSync(file, 'utf8');
  } catch {
    return null;
  }
}

function intOrNull(value) {
  if (value === null || value === undefined) return null;
  const n = Number.parseInt(String(value).trim(), 10);
  return Number.isFinite(n) ? n : null;
}

function parseStat(pid) {
  const raw = readText(`/proc/${pid}/stat`);
  if (!raw) return null;
  const open = raw.indexOf('(');
  const close = raw.lastIndexOf(')');
  if (open < 0 || close < open) return null;
  const comm = raw.slice(open + 1, close);
  const rest = raw.slice(close + 2).trim().split(/\s+/);
  if (rest.length < 22) return null;
  return {
    pid: Number(pid),
    comm,
    state: rest[0],
    ppid: intOrNull(rest[1]),
    utime: intOrNull(rest[11]) ?? 0,
    stime: intOrNull(rest[12]) ?? 0,
    threads_stat: intOrNull(rest[17]),
    starttime: intOrNull(rest[19]),
    rss_pages: intOrNull(rest[21]),
  };
}

function parseStatus(text) {
  if (text === null) return {};
  const match = (re) => {
    const m = text.match(re);
    return m ? intOrNull(m[1]) : null;
  };
  return {
    rss_kb: match(/^VmRSS:\s+(\d+)\s+kB/m),
    hwm_kb: match(/^VmHWM:\s+(\d+)\s+kB/m),
    threads: match(/^Threads:\s+(\d+)/m),
  };
}

function parsePssKb(pid) {
  const rollup = readText(`/proc/${pid}/smaps_rollup`);
  if (rollup === null) return null;
  const m = rollup.match(/^Pss:\s+(\d+)\s+kB/m);
  return m ? intOrNull(m[1]) : null;
}

function countFds(pid) {
  try {
    return fs.readdirSync(`/proc/${pid}/fd`).length;
  } catch {
    return null;
  }
}

function listNumericPids() {
  try {
    return fs.readdirSync('/proc').filter((name) => /^\d+$/.test(name)).map(Number);
  } catch {
    return [];
  }
}

function treeStats(dir) {
  let files = 0;
  let bytes = 0;
  const walk = (target) => {
    let st;
    try {
      st = fs.lstatSync(target);
    } catch {
      return;
    }
    if (st.isSymbolicLink()) return;
    if (st.isDirectory()) {
      let entries = [];
      try {
        entries = fs.readdirSync(target);
      } catch {
        return;
      }
      for (const name of entries) walk(path.join(target, name));
    } else if (st.isFile()) {
      files += 1;
      bytes += st.size;
    }
  };
  if (typeof dir === 'string' && dir.length > 0) walk(dir);
  return { files, bytes };
}

function parseLoadavg() {
  const raw = readText('/proc/loadavg');
  if (!raw) return null;
  const parts = raw.trim().split(/\s+/);
  const [running, total] = (parts[3] || '').split('/').map((v) => intOrNull(v));
  return {
    one: parts[0] !== undefined ? Number(parts[0]) : null,
    five: parts[1] !== undefined ? Number(parts[1]) : null,
    fifteen: parts[2] !== undefined ? Number(parts[2]) : null,
    running: running ?? null,
    total: total ?? null,
    last_pid: intOrNull(parts[4]),
  };
}

function parsePressure(text) {
  if (text === null) return null;
  const line = text.split('\n').find((l) => l.startsWith('some '));
  if (!line) return null;
  const out = {};
  for (const token of line.slice('some '.length).trim().split(/\s+/)) {
    const [key, value] = token.split('=');
    if (!key || value === undefined) continue;
    const n = Number(value);
    out[key] = Number.isFinite(n) ? n : null;
  }
  return out;
}

function parseKeyInts(text) {
  if (text === null) return null;
  const out = {};
  for (const line of text.trim().split('\n')) {
    const [key, value] = line.trim().split(/\s+/);
    if (!key || value === undefined) continue;
    out[key] = intOrNull(value);
  }
  return out;
}

function cgroupSnapshot() {
  const root = '/sys/fs/cgroup';
  const memoryMaxRaw = readText(`${root}/memory.max`);
  return {
    cpu_max: readText(`${root}/cpu.max`)?.trim() ?? null,
    cpu_stat: parseKeyInts(readText(`${root}/cpu.stat`)),
    cpu_pressure: parsePressure(readText(`${root}/cpu.pressure`)),
    memory_pressure: parsePressure(readText(`${root}/mem.pressure`)),
    memory_current: intOrNull(readText(`${root}/memory.current`)),
    memory_max: intOrNull(memoryMaxRaw),
    memory_events: parseKeyInts(readText(`${root}/memory.events`)),
    pids_current: intOrNull(readText(`${root}/pids.current`)),
    pids_max: intOrNull(readText(`${root}/pids.max`)),
  };
}

function sumFinite(values) {
  const nums = values.filter((v) => Number.isFinite(v));
  if (nums.length === 0) return null;
  return nums.reduce((a, b) => a + b, 0);
}

function maxFinite(values) {
  const nums = values.filter((v) => Number.isFinite(v));
  if (nums.length === 0) return null;
  return Math.max(...nums);
}

/// One snapshot of a process tree rooted at config.pid plus host/cgroup/state context.
/// Missing fields become null; never throws for a vanished pid or missing /proc files.
export function sample(config = {}) {
  const rootPid = Number(config.pid);
  const stateDir = config.stateDir ?? null;
  const t_ms = Date.now();
  const stats = new Map();
  for (const pid of listNumericPids()) {
    const stat = parseStat(pid);
    if (stat) stats.set(pid, stat);
  }
  const zombiesGlobal = [...stats.values()].filter((s) => s.state === 'Z').length;

  const childrenByPpid = new Map();
  for (const stat of stats.values()) {
    if (stat.ppid === null) continue;
    if (!childrenByPpid.has(stat.ppid)) childrenByPpid.set(stat.ppid, []);
    childrenByPpid.get(stat.ppid).push(stat.pid);
  }

  const treePids = [];
  if (Number.isInteger(rootPid) && rootPid > 0 && stats.has(rootPid)) {
    const queue = [rootPid];
    const seen = new Set();
    while (queue.length > 0) {
      const pid = queue.shift();
      if (seen.has(pid)) continue;
      seen.add(pid);
      treePids.push(pid);
      for (const child of childrenByPpid.get(pid) ?? []) queue.push(child);
    }
  }
  const alive = treePids.length > 0;
  const zombiesOwn = treePids.filter((pid) => stats.get(pid)?.state === 'Z').length;
  const state = treeStats(stateDir);

  let rssKb = null;
  let pssKb = null;
  let hwmKb = null;
  let fds = null;
  let threads = null;
  let cpuTicks = null;
  if (alive) {
    const rss = [];
    const pss = [];
    const hwm = [];
    const fdCounts = [];
    const threadCounts = [];
    const ticks = [];
    let anyPss = false;
    for (const pid of treePids) {
      const stat = stats.get(pid);
      const status = parseStatus(readText(`/proc/${pid}/status`));
      const rssVal = status.rss_kb ?? (stat.rss_pages !== null ? stat.rss_pages * PAGE_KB : null);
      if (rssVal !== null) rss.push(rssVal);
      const pssVal = parsePssKb(pid);
      if (pssVal !== null) {
        pss.push(pssVal);
        anyPss = true;
      }
      if (status.hwm_kb !== null) hwm.push(status.hwm_kb);
      const fdVal = countFds(pid);
      if (fdVal !== null) fdCounts.push(fdVal);
      const threadVal = status.threads ?? stat.threads_stat;
      if (threadVal !== null) threadCounts.push(threadVal);
      if (stat) ticks.push((stat.utime ?? 0) + (stat.stime ?? 0));
    }
    rssKb = sumFinite(rss);
    pssKb = anyPss ? sumFinite(pss) : null;
    hwmKb = maxFinite(hwm);
    fds = sumFinite(fdCounts);
    threads = sumFinite(threadCounts);
    cpuTicks = sumFinite(ticks);
  }

  return {
    t_ms,
    t_iso: new Date(t_ms).toISOString(),
    pid: Number.isInteger(rootPid) ? rootPid : null,
    alive,
    pids: treePids,
    pids_count: treePids.length,
    children_count: Math.max(0, treePids.length - 1),
    rss_kb: rssKb,
    pss_kb: pssKb,
    hwm_kb: hwmKb,
    fds,
    threads,
    cpu_ticks: cpuTicks,
    state,
    zombies_own: zombiesOwn,
    zombies_global: zombiesGlobal,
    loadavg: parseLoadavg(),
    cgroup: cgroupSnapshot(),
  };
}

function metricSummary(points) {
  if (points.length === 0) return null;
  const values = points.map((p) => p.v);
  const first = values[0];
  const last = values[values.length - 1];
  let slopePerMin = null;
  if (points.length >= 2) {
    const n = points.length;
    const t0 = points[0].t;
    const meanT = points.reduce((a, p) => a + (p.t - t0), 0) / n;
    const meanV = values.reduce((a, b) => a + b, 0) / n;
    let num = 0;
    let den = 0;
    for (const p of points) {
      const dt = p.t - t0 - meanT;
      num += dt * (p.v - meanV);
      den += dt * dt;
    }
    if (den > 0) slopePerMin = Number(((num / den) * 60).toFixed(3));
  }
  return {
    count: points.length,
    first,
    last,
    min: Math.min(...values),
    max: Math.max(...values),
    delta: last - first,
    slope_per_min: slopePerMin,
  };
}

/// Summarize a sample series: first/last/min/max/delta/OLS slope-per-minute per metric,
/// CPU% between consecutive samples, zombie maxima and state byte growth.
export function summarize(samples = []) {
  const valid = samples.filter((s) => s && Number.isFinite(s.t_ms));
  if (valid.length === 0) return { samples: 0, metrics: {}, cpu: null, zombies: null, state: null };
  const t0 = valid[0].t_ms;
  const pointsFor = (key) => {
    const pts = [];
    for (const s of valid) {
      const v = s[key];
      if (Number.isFinite(v)) pts.push({ t: (s.t_ms - t0) / 1000, v });
    }
    return pts;
  };
  const metrics = {};
  for (const key of ['rss_kb', 'pss_kb', 'hwm_kb', 'fds', 'threads', 'pids_count', 'children_count', 'cpu_ticks']) {
    const summary = metricSummary(pointsFor(key));
    if (summary) metrics[key] = summary;
  }
  const statePoints = [];
  for (const s of valid) {
    const bytes = s.state?.bytes;
    if (Number.isFinite(bytes)) statePoints.push({ t: (s.t_ms - t0) / 1000, v: bytes });
  }
  const stateSummary = metricSummary(statePoints);

  const cpuSeries = [];
  for (let i = 1; i < valid.length; i += 1) {
    const prev = valid[i - 1];
    const cur = valid[i];
    if (!Number.isFinite(prev.cpu_ticks) || !Number.isFinite(cur.cpu_ticks)) continue;
    const dt = (cur.t_ms - prev.t_ms) / 1000;
    if (dt <= 0) continue;
    const ticksDelta = cur.cpu_ticks - prev.cpu_ticks;
    cpuSeries.push({ t: (cur.t_ms - t0) / 1000, v: (ticksDelta / CLK_TCK / dt) * 100 });
  }
  let cpu = null;
  if (cpuSeries.length > 0) {
    const values = cpuSeries.map((p) => p.v);
    const firstTicks = valid.find((s) => Number.isFinite(s.cpu_ticks))?.cpu_ticks ?? null;
    const lastValid = [...valid].reverse().find((s) => Number.isFinite(s.cpu_ticks));
    const totalDt = valid.length > 1 ? (valid[valid.length - 1].t_ms - valid[0].t_ms) / 1000 : 0;
    const firstValid = valid.find((s) => Number.isFinite(s.cpu_ticks));
    const cpuSeconds = firstValid && lastValid ? (lastValid.cpu_ticks - firstValid.cpu_ticks) / CLK_TCK : null;
    const cpuDt = firstValid && lastValid ? (lastValid.t_ms - firstValid.t_ms) / 1000 : 0;
    cpu = {
      count: cpuSeries.length,
      first: Number(values[0].toFixed(3)),
      last: Number(values[values.length - 1].toFixed(3)),
      min: Number(Math.min(...values).toFixed(3)),
      max: Number(Math.max(...values).toFixed(3)),
      mean: Number((values.reduce((a, b) => a + b, 0) / values.length).toFixed(3)),
      cpu_seconds_used: cpuSeconds !== null ? Number(cpuSeconds.toFixed(3)) : null,
      cpu_pct_avg_of_one_core: cpuSeconds !== null && cpuDt > 0 ? Number(((cpuSeconds / cpuDt) * 100).toFixed(2)) : null,
      wall_seconds: totalDt > 0 ? Number(totalDt.toFixed(3)) : null,
    };
  }

  return {
    samples: valid.length,
    metrics,
    cpu,
    zombies: {
      global_max: Math.max(...valid.map((s) => (Number.isFinite(s.zombies_global) ? s.zombies_global : 0))),
      own_max: Math.max(...valid.map((s) => (Number.isFinite(s.zombies_own) ? s.zombies_own : 0))),
    },
    state: stateSummary ? { files_first: valid[0].state?.files ?? null, files_last: valid[valid.length - 1].state?.files ?? null, bytes: stateSummary } : null,
  };
}

function cli() {
  const argv = process.argv.slice(2);
  const args = { pid: null, stateDir: null };
  for (let i = 0; i < argv.length; i += 1) {
    if (argv[i] === '--pid') args.pid = Number(argv[++i]);
    else if (argv[i] === '--state-dir') args.stateDir = argv[++i];
    else {
      console.error(`unknown arg: ${argv[i]}`);
      process.exit(2);
    }
  }
  if (!Number.isInteger(args.pid) || args.pid <= 0) {
    console.error('usage: node proc.mjs --pid <pid> [--state-dir <path>]');
    process.exit(2);
  }
  console.log(JSON.stringify(sample(args), null, 2));
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) cli();
