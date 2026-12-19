#!/usr/bin/env node
// council.mjs: run and tally the design-hillclimb council.
//
//   judges                                                         list configured judges and relay eligibility
//   score   <council-dir> <round> <evidence-dir> --judges a,b,c    each judge scores one capture
//   compare <council-dir> <round> <kept-dir> <new-dir> --judges    each judge picks between the two, unlabelled
//   noise   <council-dir> <round-a> <round-b>                      how far scores moved between two runs
//   diff    <council-dir> <kept-round> <new-round> [--noise n]     score changes per judge between two rounds
//   collect <council-dir> <round> score|compare                    tally again from the saved replies
//
// Use --criteria key1,key2,... on the first score to enforce the agreed rubric.
// <council-dir> holds brief.md and compare-brief.md. Results land in <council-dir>/round-<round>/.
// A judge is a delegate lane (delegate-skills) and runs read-only on a private copy of the evidence.
// With --manual, score and compare only prepare each judge's folder: hand the folders to any judges,
// save each reply as round-<round>/<mode>/results/<judge>/final.txt, then run collect.
import { spawn, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { isDeepStrictEqual } from 'node:util';

class CouncilError extends Error {
  constructor(message, code = 1) { super(message); this.code = code; }
}

// ---------- delegate-skills ----------

function skillRoots() {
  return [
    process.env.DELEGATE_SKILLS_DIR,
    path.join(os.homedir(), '.agents', 'skills'),
    path.join(os.homedir(), '.claude', 'skills'),
    path.join(os.homedir(), '.codex', 'skills'),
  ].filter(Boolean).filter(dir => fs.existsSync(dir));
}

function findScript(skill, script) {
  for (const root of skillRoots()) {
    const candidate = path.join(root, skill, 'scripts', script);
    if (fs.existsSync(candidate)) return candidate;
  }
  return null;
}

function loadLanes() {
  const config = findScript('delegate-setup', 'config.mjs');
  if (!config) {
    throw new CouncilError('delegate-skills is not installed, so this machine has no judges to call. Install it and run delegate-setup, or run score and compare with --manual and bring the judges\' replies yourself.', 3);
  }
  const out = spawnSync('node', [config, 'load', '--cwd', process.cwd()], { encoding: 'utf8' });
  if (out.status !== 0) throw new CouncilError(`could not read the delegate lanes: ${out.stderr.trim()}`);
  return JSON.parse(out.stdout).lanes ?? {};
}

/** The relay script for a lane, or the reason the lane cannot judge. */
function relayFor(lane, lanes) {
  const entry = lanes[lane];
  if (!Object.hasOwn(lanes, lane)) return { reason: 'not configured; run delegate-setup or pick one from "council.mjs judges"' };
  const relay = findScript(`${entry.implementer}-delegate`, 'relay.mjs');
  if (!relay) return { reason: `${entry.implementer}-delegate is not installed` };
  const help = spawnSync('node', [relay, '--help'], { encoding: 'utf8' });
  if (help.status !== 0) return { reason: 'could not inspect relay options' };
  const flags = new Set(help.stdout.concat(help.stderr).match(/--[\w-]+/g));
  if (!flags.has('--read-only')) return { reason: `${entry.implementer}-delegate has no read-only mode, and a judge must not be able to edit` };
  if (entry.source !== 'project') return { relay, args: ['--lane', lane] };
  try {
    const args = projectArgs(lane, entry);
    const missing = args.find((flag, i) => i % 2 === 0 && !flags.has(flag));
    if (missing) return { reason: `relay does not support ${missing}` };
    return { relay, args };
  } catch (error) {
    if (error instanceof CouncilError) return { reason: error.message };
    throw error;
  }
}

// Resolve project settings before entering the judge's private git repository.
// lane.mjs owns trust checks and implementer-specific normalization.
function projectArgs(judge, entry) {
  const resolver = findScript('delegate-setup', 'lane.mjs');
  if (!resolver) throw new CouncilError(`${judge}: project lanes require delegate-setup's lane.mjs`);
  const resolved = spawnSync('node', [resolver, 'resolve', '--cwd', process.cwd(), '--lane', judge, '--implementer', entry.implementer], { encoding: 'utf8' });
  if (resolved.status !== 0) throw new CouncilError(`${judge}: ${resolved.stderr.trim()}`);
  const { source, dials } = JSON.parse(resolved.stdout);
  if (source !== 'project') throw new CouncilError(`${judge}: lane changed during setup. Check the project configuration.`);
  if (entry.model !== dials.model || entry.effort !== (dials.effort ?? dials.thinking) ||
      entry.variant !== dials.variant || entry.provider !== dials.provider) {
    throw new CouncilError(`${judge}: project judge changed during resolution`);
  }
  const args = [];
  for (const [key, value] of Object.entries(dials)) {
    // Explicit --read-only and --timeout take precedence, as in the relays.
    if (['readOnly', 'sandbox', 'agent', 'autonomy', 'permissionMode', 'planOnly', 'force', 'timeout'].includes(key)) continue;
    if (!['model', 'effort', 'variant', 'provider', 'thinking'].includes(key)) {
      throw new CouncilError(`${judge}: unsupported project setting "${key}"`);
    }
    args.push('--' + key, value);
  }
  return args;
}

// ---------- files ----------

function roundDir(council, round, mode) {
  if (!/^[\w-][\w.-]*$/.test(round)) throw new CouncilError('Invalid round name.', 2);
  return path.join(council, `round-${round}`, mode);
}

function readJson(file, what) {
  if (!fs.existsSync(file)) throw new CouncilError(`${what} not found: ${file}`);
  try { return JSON.parse(fs.readFileSync(file, 'utf8')); }
  catch (error) { throw new CouncilError(`${what} is not valid JSON (${file}): ${error.message}`); }
}

function writeJson(file, value) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, `${JSON.stringify(value, null, 2)}\n`);
}

function readBrief(council, name) {
  const file = path.join(council, name);
  if (!fs.existsSync(file)) throw new CouncilError(`${name} not found in ${council}. Write it from the skill's template first.`);
  const text = fs.readFileSync(file, 'utf8');
  // Template placeholders are prose in angle brackets; an HTML tag in a brief has no space or carries "=" or "/".
  const left = (text.match(/<[A-Za-z][^<>\n]*>/g) ?? []).find(tag => /^<(criterion-key|product|Screen)>$/.test(tag) || (tag.includes(' ') && !/[=/]/.test(tag)));
  if (left) throw new CouncilError(`${name} still has an unfilled template placeholder: ${left}`);
  return text;
}

// Files an operating system adds when someone opens a folder (Finder, Explorer). They are not evidence:
// judges do not get them and they do not count as a change to a capture.
const isOsFile = name => ['.DS_Store', 'Thumbs.db', 'desktop.ini'].includes(name) || name.startsWith('._');

/** A private directory for one judge: the evidence, the brief, and a git commit so the relay can detect writes. */
function prepare(workDir, sources, brief) {
  fs.rmSync(workDir, { recursive: true, force: true });
  fs.mkdirSync(workDir, { recursive: true });
  for (const { from, to } of sources) {
    if (!fs.existsSync(from)) throw new CouncilError(`evidence directory not found: ${from}`);
    fs.cpSync(from, path.join(workDir, to), { recursive: true, filter: source => source === from || !isOsFile(path.basename(source)) });
  }
  fs.writeFileSync(path.join(workDir, 'BRIEF.md'), brief);
  for (const args of [['init', '-q'], ['add', '-A'], ['-c', 'user.name=council', '-c', 'user.email=council@local', 'commit', '-qm', 'evidence']]) {
    const git = spawnSync('git', args, { cwd: workDir, encoding: 'utf8' });
    if (git.status !== 0) throw new CouncilError(`git ${args[0]} failed in ${workDir}: ${git.stderr.trim()}`);
  }
}

// ---------- running judges ----------

function runJudge({ judge, relay, args: laneArgs, workDir, outDir, brief, timeout }) {
  const briefPath = path.join(outDir, 'brief.md');
  fs.writeFileSync(briefPath, brief);
  const log = fs.openSync(`${outDir}.log`, 'w');
  const args = [relay, '--brief', briefPath, '--cd', workDir, '--read-only', '--out-dir', outDir, '--timeout', timeout, ...laneArgs];
  const started = Date.now();
  return new Promise(resolve => {
    const child = spawn('node', args, { stdio: ['ignore', log, log] });
    child.on('error', () => resolve());
    child.on('close', code => {
      fs.closeSync(log);
      console.error(`${judge}: finished in ${Math.round((Date.now() - started) / 1000)}s (exit ${code})`);
      resolve();
    });
  });
}

function fingerprint(location) {
  const hash = createHash('sha256');
  function visit(file) {
    const stat = fs.lstatSync(file);
    if (stat.isDirectory()) {
      for (const name of fs.readdirSync(file).filter(entry => !isOsFile(entry)).sort()) visit(path.join(file, name));
    } else if (stat.isFile()) {
      hash.update(JSON.stringify([path.relative(location, file), stat.size])).update(fs.readFileSync(file));
    } else {
      throw new CouncilError(`evidence must contain only files and directories: ${file}`);
    }
  }
  if (!fs.existsSync(location) || !fs.lstatSync(location).isDirectory()) throw new CouncilError(`evidence directory not found: ${location}`);
  visit(location);
  return hash.digest('hex');
}

function savedCouncil(council) {
  const file = path.join(council, 'council.json');
  return fs.existsSync(file) ? readJson(file, 'council roster') : null;
}

function rosterFor({ council, judges, flags, lanes }) {
  const saved = savedCouncil(council);
  if (!saved && fs.readdirSync(council).some(name => name.startsWith('round-'))) {
    throw new CouncilError('Preserve legacy results and start in a fresh council directory.');
  }
  const names = saved ? Object.keys(saved.roster) : judges;
  const roster = Object.fromEntries(names.map(name => [name, flags.manual ? { manual: true } : lanes[name]]));
  const criteria = flags.criteria ? flags.criteria.split(',').map(k => k.trim()).sort() : saved?.criteria;
  if (criteria && (criteria.some(key => !key || key === 'overall') || new Set(criteria).size !== criteria.length)) {
    throw new CouncilError('Use unique criterion keys without overall.', 2);
  }
  const contract = { roster, criteria, briefs: saved?.briefs ?? {} };
  // Criteria are frozen by --criteria or by the first complete scoring pass; until then a retry may still name them.
  if (saved && (!isDeepStrictEqual(saved.roster, roster) || (saved.criteria && !isDeepStrictEqual(saved.criteria, criteria)))) {
    throw new CouncilError('Council settings or criteria changed. Start a fresh council directory and baseline.');
  }
  if (judges.some(j => !Object.hasOwn(roster, j))) throw new CouncilError('Judge outside the original council.');
  return contract;
}

const inputsFor = dir => fs.existsSync(path.join(dir, 'inputs.json'))
  ? readJson(path.join(dir, 'inputs.json'), 'round inputs') : null;

function bindInputs({ council, dir, contract, judges, mode, sources, brief }) {
  const names = Object.keys(contract.roster);
  const previous = inputsFor(dir);
  if (!previous && (fs.existsSync(dir) || names.length !== judges.length)) {
    throw new CouncilError('Start a fresh round with the full council. Existing legacy rounds are for reading only.');
  }
  const inputs = Object.fromEntries(Object.entries(sources).map(([key, folder]) => [key, fingerprint(folder)]));
  if (previous && !isDeepStrictEqual(previous, inputs)) throw new CouncilError('Evidence changed. Use a new round.');
  const briefHash = createHash('sha256').update(brief).digest('hex');
  if (contract.briefs[mode] && contract.briefs[mode] !== briefHash) {
    throw new CouncilError('Brief changed. Start a fresh council directory and baseline.');
  }
  const mappingPath = path.join(dir, 'mapping.json');
  let mapping;
  if (mode === 'compare') {
    const score = inputsFor(path.join(path.dirname(dir), 'score'));
    if (score && score.new !== inputs.new) throw new CouncilError('New evidence differs from the scored capture.');
    if (score) {
      const known = fs.readdirSync(council).filter(name => name.startsWith('round-'));
      if (!known.some(name => inputsFor(path.join(council, name, 'score'))?.new === inputs.kept)) {
        throw new CouncilError('Kept evidence does not match any scored capture.');
      }
    }
    mapping = previous ? readJson(mappingPath, 'mapping') : Object.fromEntries(names.map(judge =>
      [judge, Math.random() < 0.5 ? { A: 'kept', B: 'new' } : { A: 'new', B: 'kept' }]));
    checkKeys(names, Object.keys(mapping), 'blind assignments');
  }
  contract.briefs[mode] = briefHash;
  writeJson(path.join(council, 'council.json'), contract);
  writeJson(path.join(dir, 'inputs.json'), inputs);
  if (mapping && !previous) writeJson(mappingPath, mapping);
  return mapping;
}

async function runCouncil(request) {
  const { council, round, mode, sources, flags } = request;
  const judges = judgeList(flags);
  const dir = roundDir(council, round, mode);
  const brief = readBrief(council, mode === 'score' ? 'brief.md' : 'compare-brief.md');
  const lanes = flags.manual ? {} : loadLanes();
  const relays = new Map();
  if (!flags.manual) {
    for (const judge of judges) {
      const dispatch = relayFor(judge, lanes);
      if (dispatch.reason) throw new CouncilError(`"${judge}" cannot judge: ${dispatch.reason}.`);
      relays.set(judge, dispatch);
    }
  }
  const contract = rosterFor({ council, judges, flags, lanes });
  const mapping = bindInputs({ ...request, dir, contract, judges, brief });
  // Never authorize a decision from a stale summary while a retry is pending.
  fs.rmSync(path.join(dir, 'summary.json'), { force: true });
  const runs = judges.map(judge => {
    const workDir = path.join(dir, 'work', judge);
    const outDir = path.join(dir, 'results', judge);
    const copies = mapping ? ['A', 'B'].map(to => ({ from: sources[mapping[judge][to]], to }))
      : [{ from: sources.new, to: '.' }];
    prepare(workDir, copies, brief);
    fs.rmSync(path.join(dir, 'verdicts', judge + '.json'), { force: true });
    if (flags.manual) {
      fs.rmSync(path.join(outDir, 'final.txt'), { force: true });
    } else {
      fs.rmSync(outDir, { recursive: true, force: true });
    }
    fs.mkdirSync(outDir, { recursive: true });
    return { judge, ...relays.get(judge), workDir, outDir, brief, timeout: flags.timeout };
  });
  if (flags.manual) {
    for (const { judge, workDir, outDir } of runs) {
      console.log(`${judge}: give it ${workDir} (BRIEF.md is inside), save its whole reply as ${path.join(outDir, 'final.txt')}`);
    }
    console.log('then run: council.mjs collect <council-dir> <round> score|compare');
    return;
  }
  console.error(`council: ${judges.join(', ')} judging, each on a private copy`);
  await Promise.all(runs.map(runJudge));
  if (mode === 'score') collectScore(council, round);
  else collectCompare(council, round);
}

// ---------- reading replies ----------

function judgesWithResults(dir) {
  const results = path.join(dir, 'results');
  if (!fs.existsSync(results)) throw new CouncilError(`no results in ${dir}`);
  return fs.readdirSync(results, { withFileTypes: true }).filter(entry => entry.isDirectory()).map(entry => entry.name).sort();
}

/**
 * The last JSON block of one judge's reply that has `key`, or the reason there is no verdict.
 * A relay can report a run as unfinished after the judge already wrote its whole reply (a connection
 * dropped at the end), so a closed, parseable verdict block counts whatever status the relay gave.
 */
function readReply(dir, judge, key) {
  const out = path.join(dir, 'results', judge);
  const resultPath = path.join(out, 'result.json');
  const finalPath = path.join(out, 'final.txt');
  let result;
  try {
    if (fs.existsSync(resultPath)) result = JSON.parse(fs.readFileSync(resultPath, 'utf8'));
  } catch (error) {
    if (!(error instanceof SyntaxError)) throw error;
    return { reason: 'invalid relay result.json' };
  }
  if (result?.readOnlyViolation === true) return { reason: 'judge edited files' };
  const text = (fs.existsSync(finalPath) ? fs.readFileSync(finalPath, 'utf8') : '') || result?.finalMessage || '';
  if (typeof text !== 'string') return { reason: 'invalid reply' };
  const unfinished = result?.status && result.status !== 'completed' ? result.status : null;
  const blocks = [...text.matchAll(/```json\s*([\s\S]*?)```/g)].map(match => match[1]).reverse();
  for (const block of blocks) {
    let doc;
    try { doc = JSON.parse(block); } catch { continue; }
    if (!doc || typeof doc !== 'object' || !(key in doc)) continue;
    const list = key === 'scores' ? 'findings' : 'regressions';
    if (list in doc && (!Array.isArray(doc[list]) || doc[list].some(item => !item || typeof item !== 'object'))) {
      return { reason: `malformed ${list}` };
    }
    return { doc, warning: unfinished && `(its relay reported "${unfinished}" after the reply was whole)` };
  }
  if (unfinished) {
    const tail = [].concat(result.stderrTail ?? []).join('\n').split('\n').map(line => line.trim()).filter(Boolean);
    const said = tail.find(line => /error|quota|limit|denied|auth/i.test(line)) ?? tail.at(-1);
    return { reason: `the judge did not finish (status "${unfinished}")${said ? `: ${said.slice(0, 240)}` : ''}` };
  }
  if (!text) return { reason: 'no reply' };
  return { reason: `no json block with "${key}" in the reply` };
}

const isScore = value => Number.isInteger(value) && value >= 0 && value <= 10;

function criterionError(scores, criteria) {
  const keys = Object.keys(scores ?? {}).filter(key => key !== 'overall').sort();
  if (!keys.length) return 'missing criterion scores';
  if (criteria && !isDeepStrictEqual(keys, criteria)) return `expected ${criteria.join(', ')} but received ${keys.join(', ')}`;
  return null;
}

function scoreError(scores, criteria) {
  if (scores?.overall === undefined) return 'no overall score from 0 to 10';
  for (const [name, value] of Object.entries(scores)) {
    if (!isScore(value)) return `score "${name}" is not a whole number from 0 to 10`;
  }
  return criterionError(scores, criteria);
}

function checkKeys(expected, actual, label) {
  if (!isDeepStrictEqual([...expected].sort(), [...actual].sort())) {
    throw new CouncilError(`Incomplete ${label}: expected ${expected.join(', ')} but received ${actual.join(', ')}`);
  }
}

// ---------- tallies ----------

function collectScore(council, round) {
  const dir = roundDir(council, round, 'score');
  const summary = { mode: 'score', round, criteria: [], judges: {}, noVerdict: {} };
  const contract = savedCouncil(council);
  const judges = contract ? Object.keys(contract.roster) : judgesWithResults(dir);
  if (contract && !inputsFor(dir)) throw new CouncilError(`No score inputs for round ${round}`);
  for (const judge of judges) {
    const { doc, reason, warning } = readReply(dir, judge, 'scores');
    const error = reason ?? scoreError(doc.scores, contract?.criteria);
    if (error) {
      fs.rmSync(path.join(dir, 'verdicts', judge + '.json'), { force: true });
      summary.noVerdict[judge] = error;
      console.log(`${judge}: NO VERDICT (${summary.noVerdict[judge]})`);
      continue;
    }
    const findings = doc.findings ?? [];
    const high = findings.filter(finding => finding.severity === 'high').length;
    summary.judges[judge] = { scores: doc.scores, verdict: doc.verdict ?? '', findings: findings.length, high };
    writeJson(path.join(dir, 'verdicts', `${judge}.json`), doc);
    const criteria = Object.entries(doc.scores).filter(([name]) => name !== 'overall').map(([name, value]) => `${name} ${value}`).join(', ');
    console.log(`${judge}: overall ${doc.scores.overall} | ${criteria} | ${findings.length} findings (${high} high)${warning ? ` ${warning}` : ''}`);
    if (doc.verdict) console.log(`  "${doc.verdict}"`);
    const odd = [...new Set(findings.map(finding => String(finding.severity)).filter(severity => !['high', 'medium', 'low'].includes(severity)))];
    if (odd.length) console.log(`  warning: ${judge} marked findings "${odd.join('", "')}" instead of high, medium or low, so its count of high findings is unreliable; keep the template's Output block in brief.md`);
  }
  const keySets = Object.values(summary.judges).map(entry => Object.keys(entry.scores).filter(name => name !== 'overall').sort());
  summary.criteria = contract?.criteria ?? [...new Set(keySets.flat())].sort();
  for (const [judge, entry] of Object.entries(summary.judges)) {
    const missing = summary.criteria.filter(name => !(name in entry.scores));
    if (missing.length) console.log(`  warning: ${judge} gave no score for ${missing.join(', ')}; check the keys in brief.md`);
  }
  summary.complete = judges.length > 0 && !Object.keys(summary.noVerdict).length && keySets.every(keys => isDeepStrictEqual(keys, summary.criteria));
  if (contract && !contract.criteria && summary.complete) {
    contract.criteria = summary.criteria;
    writeJson(path.join(council, 'council.json'), contract);
  }
  writeJson(path.join(dir, 'summary.json'), summary);
  return summary;
}

function collectCompare(council, round) {
  const dir = roundDir(council, round, 'compare');
  const mapping = readJson(path.join(dir, 'mapping.json'), 'mapping.json');
  const judges = Object.keys(mapping).sort();
  const contract = savedCouncil(council);
  if (contract) checkKeys(Object.keys(contract.roster), judges, 'blind assignments');
  const summary = { mode: 'compare', round, judges: {}, noVerdict: {}, regressionsInNew: [] };
  const picks = { new: 0, kept: 0, same: 0 };
  for (const judge of judges) {
    const { doc, reason, warning } = readReply(dir, judge, 'better');
    const side = label => (label === 'same' ? 'same' : mapping[judge][label]);
    const overall = doc ? side(doc.better?.overall) : undefined;
    const mismatch = doc && criterionError(doc.better, contract?.criteria);
    if (!doc || !Object.hasOwn(picks, overall) || mismatch || Object.values(doc.better).some(label => !['A', 'B', 'same'].includes(label))) {
      fs.rmSync(path.join(dir, 'verdicts', judge + '.json'), { force: true });
      summary.noVerdict[judge] = reason || mismatch || `overall was "${doc.better?.overall}"`;
      console.log(`${judge}: NO VERDICT (${summary.noVerdict[judge]})`);
      continue;
    }
    picks[overall] += 1;
    const better = Object.fromEntries(Object.entries(doc.better).map(([name, label]) => [name, side(label)]));
    const regressions = (doc.regressions ?? []).filter(regression => mapping[judge][regression.worse_in] === 'new');
    summary.judges[judge] = { better, why: doc.why ?? '', saw: mapping[judge], regressionsInNew: regressions.length };
    for (const regression of regressions) summary.regressionsInNew.push({ judge, evidence: regression.evidence, what: regression.what });
    writeJson(path.join(dir, 'verdicts', `${judge}.json`), { ...doc, mapping: mapping[judge] });
    console.log(`${judge}: prefers ${overall}${regressions.length ? `, names ${regressions.length} regression(s) in new` : ''}${warning ? ` ${warning}` : ''}`);
    if (doc.why) console.log(`  "${doc.why}" (for this judge A was ${mapping[judge].A}, B was ${mapping[judge].B})`);
  }
  summary.picks = picks;
  summary.complete = judges.length > 0 && !Object.keys(summary.noVerdict).length;
  summary.preferred = !summary.complete ? 'incomplete' : picks.new > judges.length / 2 ? 'new' : picks.kept > judges.length / 2 ? 'kept' : 'no majority';
  writeJson(path.join(dir, 'summary.json'), summary);
  console.log(`blind pick: ${summary.preferred} (new ${picks.new}, kept ${picks.kept}, same ${picks.same}, of ${judges.length} judges)`);
  for (const regression of summary.regressionsInNew) console.log(`  check: ${regression.judge} says new is worse at ${regression.evidence}: ${regression.what}`);
  return summary;
}

function completeSummary(council, round, mode) {
  const dir = roundDir(council, round, mode);
  const summary = readJson(path.join(dir, 'summary.json'), `round ${round} ${mode} summary`);
  const contract = savedCouncil(council);
  if (contract && !inputsFor(dir)) throw new CouncilError(`Missing round ${round} ${mode} inputs`);
  const judges = Object.keys(summary.judges);
  const missing = Object.entries(summary.noVerdict ?? {});
  if (missing.length || !judges.length) {
    throw new CouncilError(`Incomplete round ${round} ${mode}: ${missing.map(([j, why]) => j + ': ' + why).join('; ') || 'no judges'}`);
  }
  if (contract) checkKeys(Object.keys(contract.roster), judges, 'council');
  if (mode === 'score') {
    for (const [judge, { scores }] of Object.entries(summary.judges)) {
      const issue = scoreError(scores, contract?.criteria ?? summary.criteria);
      if (issue) throw new CouncilError(`Incomplete round ${round} ${judge}: ${issue}`);
    }
  }
  if (summary.complete === false) throw new CouncilError(`Incomplete round ${round} ${mode}`);
  return summary;
}

function scoreChanges(council, roundA, roundB) {
  const a = completeSummary(council, roundA, 'score').judges;
  const b = completeSummary(council, roundB, 'score').judges;
  checkKeys(Object.keys(a), Object.keys(b), 'council');
  return Object.keys(a).sort().map(judge => {
    const from = a[judge].scores;
    const to = b[judge].scores;
    checkKeys(Object.keys(from), Object.keys(to), judge + ' scores');
    const changes = Object.keys(from).map(name => ({ name, from: from[name], to: to[name], delta: to[name] - from[name] }));
    return { judge, changes };
  });
}

const signed = value => (value > 0 ? `+${value}` : `${value}`);

function noise(council, roundA, roundB) {
  let [worst, worstOverall] = [0, 0];
  const scores = scoreChanges(council, roundA, roundB);
  const a = inputsFor(roundDir(council, roundA, 'score'));
  const b = inputsFor(roundDir(council, roundB, 'score'));
  if (a?.new !== b?.new) throw new CouncilError('Noise requires identical evidence.');
  for (const { judge, changes } of scores) {
    const moved = changes.filter(change => change.delta !== 0);
    for (const change of changes) {
      worst = Math.max(worst, Math.abs(change.delta));
      if (change.name === 'overall') worstOverall = Math.max(worstOverall, Math.abs(change.delta));
    }
    console.log(`${judge}: ${moved.length ? moved.map(change => `${change.name} ${change.from} to ${change.to}`).join(', ') : 'no score moved'}`);
  }
  console.log(`noise: ${worst} (the furthest any score moved on unchanged evidence; overall moved at most ${worstOverall})`);
}

function diff(council, keptRound, newRound, noiseLevel) {
  const fell = [];
  const scores = scoreChanges(council, keptRound, newRound);
  const compareDir = roundDir(council, newRound, 'compare');
  if (fs.existsSync(compareDir)) {
    const comparison = completeSummary(council, newRound, 'compare');
    checkKeys(scores.map(row => row.judge), Object.keys(comparison.judges), 'comparison council');
    const inputs = inputsFor(compareDir);
    if (inputs?.kept !== inputsFor(roundDir(council, keptRound, 'score'))?.new ||
        inputs?.new !== inputsFor(roundDir(council, newRound, 'score'))?.new) {
      throw new CouncilError('Blind comparison does not match the scored evidence.');
    }
  }
  for (const { judge, changes } of scores) {
    const overall = changes.find(change => change.name === 'overall');
    const rest = changes.filter(change => change.name !== 'overall' && change.delta !== 0).map(change => `${change.name} ${signed(change.delta)}`);
    console.log(`${judge}: overall ${overall.from} to ${overall.to} (${signed(overall.delta)})${rest.length ? ` | ${rest.join(', ')}` : ''}`);
    for (const change of changes) if (change.delta < -noiseLevel) fell.push(`${judge} ${change.name} ${signed(change.delta)}`);
  }
  console.log(fell.length ? `fell by more than the noise (${noiseLevel}): ${fell.join('; ')}` : `no score fell by more than the noise (${noiseLevel})`);
}

// ---------- commands ----------

function parse(argv) {
  const positional = [];
  const flags = { timeout: '45m', noise: '0' };
  for (let i = 0; i < argv.length; i += 1) {
    if (['--judges', '--timeout', '--noise', '--criteria'].includes(argv[i])) {
      if (!argv[i + 1]?.trim() || argv[i + 1].startsWith('--')) throw new CouncilError(`missing value for ${argv[i]}`, 2);
      flags[argv[i].slice(2)] = argv[++i];
    } else if (argv[i] === '--manual') flags.manual = true;
    else if (argv[i].startsWith('--')) throw new CouncilError(`unknown option ${argv[i]}`, 2);
    else positional.push(argv[i]);
  }
  return { positional, flags };
}

function judgeList(flags) {
  const judges = (flags.judges ?? '').split(',').map(judge => judge.trim()).filter(Boolean);
  if (judges.length === 0) throw new CouncilError('name the judges: --judges <a,b,c>', 2);
  const bad = judges.find(judge => !/^[\w-][\w.-]*$/.test(judge) || judge === '__proto__');
  if (bad) throw new CouncilError(`"${bad}" is not a judge name (letters, digits, dot, dash, underscore).`, 2);
  if (new Set(judges.map(judge => judge.toLowerCase())).size !== judges.length) throw new CouncilError('a judge can sit once only.', 2);
  return judges;
}

/** Positionals for one command; `dirs` are the indexes that are directories, made absolute. */
function need(positional, count, usage, dirs = [0]) {
  if (positional.length !== count) throw new CouncilError(`usage: council.mjs ${usage}`, 2);
  return positional.map((value, index) => (dirs.includes(index) ? path.resolve(value) : value));
}

const commands = {
  judges() {
    const lanes = loadLanes();
    const names = Object.keys(lanes).sort();
    if (names.length === 0) { console.log('no lanes configured. Run delegate-setup.'); return; }
    for (const name of names) {
      const { implementer, model, effort, variant } = lanes[name];
      const { reason } = relayFor(name, lanes);
      console.log(`${name}: ${implementer}${model ? ` ${model}` : ''}${effort ? ` effort=${effort}` : ''}${variant ? ` variant=${variant}` : ''}${reason ? ` (cannot judge: ${reason})` : ''}`);
    }
  },

  async score({ positional, flags }) {
    const [council, round, evidence] = need(positional, 3, 'score <council-dir> <round> <evidence-dir> --judges a,b,c', [0, 2]);
    await runCouncil({ council, round, mode: 'score', sources: { new: evidence }, flags });
  },

  async compare({ positional, flags }) {
    const [council, round, kept, next] = need(positional, 4, 'compare <council-dir> <round> <kept-evidence-dir> <new-evidence-dir> --judges a,b,c', [0, 2, 3]);
    await runCouncil({ council, round, mode: 'compare', sources: { kept, new: next }, flags });
  },

  noise({ positional }) {
    const [council, a, b] = need(positional, 3, 'noise <council-dir> <round-a> <round-b>');
    noise(council, a, b);
  },

  diff({ positional, flags }) {
    const [council, kept, next] = need(positional, 3, 'diff <council-dir> <kept-round> <new-round> [--noise n]');
    const level = Number(flags.noise);
    if (!Number.isFinite(level) || level < 0) throw new CouncilError('--noise takes the number "noise" printed.', 2);
    diff(council, kept, next, level);
  },

  collect({ positional }) {
    const [council, round, mode] = need(positional, 3, 'collect <council-dir> <round> score|compare');
    if (mode === 'score') collectScore(council, round);
    else if (mode === 'compare') collectCompare(council, round);
    else throw new CouncilError('collect takes score or compare.', 2);
  },
};

const [name, ...rest] = process.argv.slice(2);
try {
  if (!commands[name]) throw new CouncilError(`usage: council.mjs ${Object.keys(commands).join(' | ')} ... (see the header of this file)`, 2);
  await commands[name](parse(rest));
} catch (error) {
  if (!(error instanceof CouncilError)) throw error;
  console.error(`council: ${error.message}`);
  process.exit(error.code);
}
