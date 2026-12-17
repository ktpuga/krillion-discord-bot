import test from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
const folder = new URL('./launch-week/', import.meta.url);
const puzzles = readdirSync(folder).filter(n => n.endsWith('.json')).sort().map(n => JSON.parse(readFileSync(new URL(n, folder), 'utf8')));
const normalize = s => s.normalize('NFKC').toLowerCase().trim().replace(/\s+/gu, ' ');
const prompts = new Map(puzzles.flatMap(p => p.prompts.map(q => [q.id,q])));
const values = id => prompts.get(id).answers.map(a => a.canonical);
const setEqual = (a,b) => assert.deepEqual([...a].sort(), [...b].sort());

test('launch week has seven consecutive dates and 49 unambiguous complete rounds', () => {
  assert.equal(puzzles.length,7);
  assert.equal(prompts.size,49);
  const ids = new Set();
  for (const [i,p] of puzzles.entries()) {
    assert.equal(p.schemaVersion,1);
    assert.equal(p.date,`2026-12-${16+i}`);
    assert.ok(!ids.has(p.id)); ids.add(p.id);
    assert.equal(p.prompts.length,7);
    for (const q of p.prompts) {
      const seen = new Set();
      assert.ok(q.answers.length >= 4, q.id);
      for (const a of q.answers) {
        assert.ok(['plankton','clever','schooler','rare','deep','krillion'].includes(a.tier));
        for (const label of [a.canonical,...a.aliases]) {
          const key = normalize(label);
          assert.ok(key && label.length <= 200, `${q.id}: invalid label`);
          assert.ok(!seen.has(key), `${q.id}: ambiguous alias ${label}`);
          seen.add(key);
        }
      }
    }
  }
});

test('mathematical answer banks have no false positives or missing members', () => {
  const prime = n => n >= 2 && !Array.from({length:n-2},(_,i)=>i+2).some(d=>n%d===0);
  const range = (a,b) => Array.from({length:b-a+1},(_,i)=>i+a);
  setEqual(values('small-primes').map(Number), range(2,19).filter(prime));
  setEqual(values('medium-primes').map(Number), range(20,50).filter(prime));
  setEqual(values('square-numbers').map(Number), range(1,10).map(n=>n*n));
  setEqual(values('cube-numbers').map(Number), range(1,10).map(n=>n*n*n));
  setEqual(values('dice-faces').map(Number),range(1,6));
});

test('month banks match Gregorian lengths and partitions', () => {
  const months = Array.from({length:12},(_,i)=>new Date(Date.UTC(2026,i,1)).toLocaleString('en-US',{month:'long',timeZone:'UTC'}));
  setEqual(values('long-months'), months.filter((_,i)=>new Date(Date.UTC(2026,i+1,0)).getUTCDate()===31));
  setEqual(values('short-months'), months.filter((_,i)=>new Date(Date.UTC(2026,i+1,0)).getUTCDate()===30));
  setEqual(values('first-half-months'),months.slice(0,6));
  setEqual(values('second-half-months'),months.slice(6));
});

test('Greek partitions cover the standard alphabet exactly once', () => {
  const expected = 'Alpha Beta Gamma Delta Epsilon Zeta Eta Theta Iota Kappa Lambda Mu Nu Xi Omicron Pi Rho Sigma Tau Upsilon Phi Chi Psi Omega'.split(' ');
  setEqual(values('greek-first'),expected.slice(0,8));
  setEqual(values('greek-middle'),expected.slice(8,16));
  setEqual(values('greek-last'),expected.slice(16));
});

test('known bounds and scoring fixtures stay intact', () => {
  const bounds = {'planets':8,'rocky-planets':4,'giant-planets':4,'dwarf-planets':5,'galilean-moons':4,'moonwalkers':12,'canadian-provinces':10,'australian-states':6,'south-america':12,'new-england':6,'card-ranks':13,'single-symbols':14};
  for (const [id,n] of Object.entries(bounds)) assert.equal(values(id).length,n,id);
  const points = {plankton:10,clever:15,schooler:30,rare:60,deep:85,krillion:100};
  for(const p of puzzles) assert.equal(p.prompts.reduce((n,q)=>n+Math.max(...q.answers.map(a=>points[a.tier])),0),700);
  assert.ok(prompts.get('nato-first').answers.some(a=>a.aliases.includes('alfa')));
  assert.ok(prompts.get('elements-eleven-twenty').answers.some(a=>a.aliases.includes('aluminum')));
});
