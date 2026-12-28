import { expect, test } from 'bun:test';
import { machineProfiles, machineSearchHits } from '../app.ts';

const EMPTY = '';

test('Lab matches only Lab box, not cross-field subsequences', () => {
  const hits = machineSearchHits(EMPTY, 'Lab');
  expect(hits.map((h) => h.id)).toEqual(['lab']);
});

test('mixed case Lab matches only Lab box', () => {
  const hits = machineSearchHits(EMPTY, 'lAb');
  expect(hits.map((h) => h.id)).toEqual(['lab']);
});

test('nonsense query returns zero results', () => {
  expect(machineSearchHits(EMPTY, 'zzzznotfound')).toEqual([]);
});

test('field matches: tag, subtitle, notes, real fuzzy abbreviation', () => {
  expect(machineSearchHits(EMPTY, 'work').map((h) => h.id)).toEqual(['laptop']);
  expect(machineSearchHits(EMPTY, 'ssh').map((h) => h.id)).toEqual(['lab']);
  expect(machineSearchHits(EMPTY, 'trusted').map((h) => h.id)).toEqual(['desk']);
  expect(machineSearchHits(EMPTY, 'dsk').map((h) => h.id)).toContain('desk');
  expect(machineSearchHits(EMPTY, 'dsk').map((h) => h.id)).not.toContain('lab');
});

test('exact, word prefix, and substring outrank fuzzy match', () => {
  const profiles = [
    { id: 'fuzzy', name: 'l_a_b', subtitle: '', kind: 'REMOTE', scope: 'BRIDGE', summary: '', icon: '', thumbnail: '', running: false, pinned: false, tag: '' },
    { id: 'sub', name: 'prelabbox', subtitle: '', kind: 'REMOTE', scope: 'BRIDGE', summary: '', icon: '', thumbnail: '', running: false, pinned: false, tag: '' },
    { id: 'word', name: 'Lab box', subtitle: '', kind: 'REMOTE', scope: 'BRIDGE', summary: '', icon: '', thumbnail: '', running: false, pinned: false, tag: '' },
    { id: 'exact', name: 'lab', subtitle: '', kind: 'REMOTE', scope: 'BRIDGE', summary: '', icon: '', thumbnail: '', running: false, pinned: false, tag: '' },
  ];
  const raw = JSON.stringify({
    profiles,
    tags: [
      { id: 't-special', name: 'Special', color: 'Blue' },
      { id: 't-general', name: 'General', color: 'Gray' },
    ],
    links: profiles.map((p) => ({
      id: p.id,
      tags: [p.id === 'm-37' ? 't-special' : 't-general'],
    })),
    nextTag: 2,
  });
  const hits = machineSearchHits(raw, 'lab');
  expect(hits.map((h) => h.id)).toEqual(['exact', 'word', 'sub', 'fuzzy']);
});

test('search handles >32 rows cleanly without dropping matches', () => {
  const profiles = Array.from({ length: 40 }, (_, i) => ({
    id: `m-${i}`,
    name: i === 37 ? 'Target Workstation' : `Remote Node ${i}`,
    subtitle: 'wawona-bridge · socket',
    kind: 'REMOTE',
    scope: 'BRIDGE',
    summary: 'Synthetic profile',
    icon: '',
    thumbnail: '',
    running: false,
    pinned: false,
    tag: i === 37 ? 'Special' : 'General',
  }));
  const raw = JSON.stringify({
    profiles,
    tags: [
      { id: 't-special', name: 'Special', color: 'Blue' },
      { id: 't-general', name: 'General', color: 'Gray' },
    ],
    links: profiles.map((p) => ({
      id: p.id,
      tags: [p.id === 'm-37' ? 't-special' : 't-general'],
    })),
    nextTag: 2,
  });
  expect(machineProfiles(raw).length).toBe(40);
  expect(machineSearchHits(raw, 'Target').map((h) => h.id)).toEqual(['m-37']);
  expect(machineSearchHits(raw, 'Special').map((h) => h.id)).toEqual(['m-37']);
  expect(machineSearchHits(raw, 'Node 39').map((h) => h.id)).toEqual(['m-39']);
});
