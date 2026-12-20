// Seeds a LOCAL Hearth server with sample data. Idempotent. Usage: node seed.mjs [baseUrl]
// Then (optionally) keeps the other users' presence alive: node seed.mjs --hold [baseUrl]  (see shots.sh)
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
const here = path.dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const hold = args.includes('--hold');
const BASE = args.find((a) => a.startsWith('http')) || 'http://localhost:8080';
const SERVER_DIR = process.env.HEARTH_SERVER_DIR || '/home/user/hearth-server/server';
const WS = createRequire(path.join(SERVER_DIR, 'package.json'))('ws');

const NAMES = ['bee', 'mira', 'jonas', 'priya', 'sam', 'lee', 'noor', 'kai'];
const DISPLAY = { bee: 'b', mira: 'Mira', jonas: 'Jonas', priya: 'Priya', sam: 'Sam', lee: 'Lee', noor: 'Noor', kai: 'Kai' };
const PRESENCE = { mira: ['online', 'Coffee first'], jonas: ['online', ''], sam: ['away', 'Back in 10'], priya: ['busy', 'In a meeting'] };

// passwords live in accounts.txt next to this script (local test accounts only)
const accFile = path.join(here, 'accounts.txt');
const pw = {};
if (fs.existsSync(accFile)) for (const l of fs.readFileSync(accFile, 'utf8').split('\n')) { const [u, p] = l.trim().split(/\s+/); if (u && p) pw[u] = p; }
for (const n of NAMES) pw[n] ??= 'hearth-' + Math.random().toString(36).slice(2, 10) + '9';
fs.writeFileSync(accFile, NAMES.map((n) => `${n} ${pw[n]}`).join('\n') + '\n');

async function call(cookie, method, url, body, form) {
  // the local server rate-limits sign-ups per IP (trustProxy is on), so give each request a distinct fake client IP
  const headers = { cookie: cookie || '', 'x-forwarded-for': `10.1.${Math.floor(Math.random() * 250)}.${Math.floor(Math.random() * 250) + 1}` };
  let payload;
  if (form) payload = form; else if (body !== undefined) { headers['content-type'] = 'application/json'; payload = JSON.stringify(body); }
  const r = await fetch(BASE + url, { method, headers, body: payload });
  const text = await r.text();
  let json; try { json = JSON.parse(text); } catch { json = text; }
  return { status: r.status, json, setCookie: r.headers.getSetCookie?.() ?? [] };
}
const cookieOf = (r) => r.setCookie.map((c) => c.split(';')[0]).join('; ');

async function ensure(name) {
  let r = await call('', 'POST', '/api/auth/login', { username: name, password: pw[name] });
  if (r.status !== 200) {
    r = await call('', 'POST', '/api/auth/register', { username: name, displayName: DISPLAY[name], password: pw[name], invite: process.env.HEARTH_INVITE || '' });
    if (r.status !== 200) throw new Error(`register ${name}: ${r.status} ${JSON.stringify(r.json)}`);
  }
  return { name, id: r.json.user.id, cookie: cookieOf(r) };
}

// Keep sockets open with the wanted presence (a user counts offline ~20 s after the last socket closes).
function openSocket(u, status, msg) {
  const ws = new WS(BASE.replace(/^http/, 'ws') + '/ws?device=seed', { headers: { cookie: u.cookie } });
  ws.on('open', () => { ws.send(JSON.stringify({ t: 'presence.set', status, statusMessage: msg })); setInterval(() => ws.readyState === 1 && ws.send(JSON.stringify({ t: 'ping' })), 20000); });
  ws.on('error', (e) => console.error('ws', u.name, e.message));
  ws.on('close', () => setTimeout(() => openSocket(u, status, msg), 3000));
  return ws;
}

const users = {};
for (const n of NAMES) users[n] = await ensure(n);
const b = users.bee;

if (hold) {
  for (const [n, [s, m]] of Object.entries(PRESENCE)) openSocket(users[n], s, m);
  console.log('holding presence for', Object.keys(PRESENCE).join(', '));
  setInterval(() => {}, 1 << 30);
} else {
  // profile of b
  await call(b.cookie, 'PATCH', '/api/auth/me', { displayName: 'b', statusMessage: 'Writing the new skin spec' });
  const avatar = path.join(here, 'avatar-b.png');
  if (fs.existsSync(avatar)) {
    const form = new FormData();
    form.append('file', new Blob([fs.readFileSync(avatar)], { type: 'image/png' }), 'avatar.png');
    const r = await call(b.cookie, 'POST', '/api/auth/avatar', undefined, form);
    if (r.status !== 200) console.error('avatar failed', r.status, r.json);
  }
  for (const [n, [, m]] of Object.entries(PRESENCE)) await call(users[n].cookie, 'PATCH', '/api/auth/me', { statusMessage: m });
  await call(users.lee.cookie, 'PATCH', '/api/auth/me', { statusMessage: 'Gone fishing' });

  // contacts: b adds everyone but kai; kai asks b (pending incoming)
  for (const n of ['mira', 'jonas', 'priya', 'sam', 'lee', 'noor']) {
    await call(b.cookie, 'POST', '/api/contacts', { username: n });
    await call(users[n].cookie, 'POST', `/api/contacts/${b.id}/accept`, {});
  }
  const c = await call(b.cookie, 'GET', '/api/contacts');
  if (!(c.json.incoming || []).some((p) => p.username === 'kai') && !(c.json.contacts || []).includes(users.kai.id)) {
    await call(users.kai.cookie, 'POST', '/api/contacts', { username: 'bee' });
  }
  // sam/mira/jonas know each other so group + DMs work
  for (const [x, y] of [['mira', 'jonas'], ['mira', 'sam'], ['jonas', 'sam']]) {
    await call(users[x].cookie, 'POST', '/api/contacts', { username: y });
    await call(users[y].cookie, 'POST', `/api/contacts/${users[x].id}/accept`, {});
  }

  const send = async (u, room, body, replyTo) => (await call(u.cookie, 'POST', `/api/rooms/${room}/messages`, { body, replyTo })).json.message;
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

  // 1:1 b <-> mira
  const dm = (await call(b.cookie, 'POST', `/api/users/${users.mira.id}/dm`, {})).json;
  const dmId = dm.room?.id ?? dm.id ?? dm.roomId;
  const existing = (await call(b.cookie, 'GET', `/api/rooms/${dmId}/messages?limit=5`)).json.messages || [];
  if (!existing.length) {
    const m1 = await send(users.mira, dmId, 'Hey! Did you get a chance to look at the new skin mockups?');
    await send(b, dmId, 'Just opened them. The glossy header looks great :)');
    const m3 = await send(users.mira, dmId, 'Phew. I was worried the gradient was too much.');
    await send(b, dmId, 'Not at all. Can you send the ember palette too?', m3.id);
    await send(users.mira, dmId, 'Sure, uploading it now. Give me five minutes.');
    const m6 = await send(b, dmId, 'Perfect. I will write up the spec while I wait.');
    await send(users.mira, dmId, 'You are the best. Lunch on Friday?');
    await send(b, dmId, 'Friday works. The usual place?');
    await call(users.mira.cookie, 'POST', `/api/messages/${m6.id}/reactions`, { emoji: '👍' });
    await call(b.cookie, 'POST', `/api/messages/${m1.id}/reactions`, { emoji: '❤️' });
  }
  // group
  let rooms = (await call(b.cookie, 'GET', '/api/rooms')).json;
  rooms = rooms.rooms || rooms;
  let grp = rooms.find((r) => r.name === 'Weekend plans');
  if (!grp) {
    const g = (await call(b.cookie, 'POST', '/api/rooms', { name: 'Weekend plans', memberIds: [users.mira.id, users.jonas.id, users.sam.id] })).json;
    grp = g.room || g;
  }
  const gm = (await call(b.cookie, 'GET', `/api/rooms/${grp.id}/messages?limit=5`)).json.messages || [];
  if (!gm.some((m) => m.body)) {
    await send(users.jonas, grp.id, 'Anyone up for a hike on Saturday?');
    await send(users.sam, grp.id, 'Count me in, as long as it does not rain');
    const q = await send(users.mira, grp.id, 'I can bring snacks!');
    await send(b, grp.id, 'Great, I will drive. Meet at 9?', q.id);
    await send(users.jonas, grp.id, '9 is perfect. See you all there.');
  }
  console.log('seeded. accounts in', accFile, '| dm', dmId, '| group', grp.id);
}
