// Preload for council.mjs: give each judge the opposite A/B order from a previous compare round.
import fs from 'node:fs';
const prev = JSON.parse(fs.readFileSync(process.env.FLIP_FROM, 'utf8'));
const queue = process.env.FLIP_JUDGES.split(',').map(j => (prev[j].A === 'new' ? 0.1 : 0.9)); // <0.5 puts kept in A
const real = Math.random;
Math.random = () => (queue.length ? queue.shift() : real());
