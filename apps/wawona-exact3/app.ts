// Wawona Exact 3 pure data module (zero top-level mutable state for web.static-required).
// Mirrors wawona-data (profiles, tags, fuzzy search, highlights, organization).
// Mutable catalog state lives in Contract `state catalogState = "" persist`.

type Machine = {
  id: string;
  name: string;
  subtitle: string;
  kind: string;
  scope: string;
  summary: string;
  icon: string;
  thumbnail: string;
  running: boolean;
  pinned: boolean;
  tag: string;
};

type Tag = {
  id: string;
  name: string;
  color: string;
};

type ProfileAck = {
  name: string;
};

type LinkEntry = {
  id: string;
  tags: string[];
};

type CatalogState = {
  profiles: Machine[];
  tags: Tag[];
  links: LinkEntry[];
  nextTag: number;
};

// Host-Wayland remotes (mirrors wawona-data profiles.rs; deeply frozen for web.static-required).
const seed: readonly Machine[] = Object.freeze([
  Object.freeze({
    id: 'apple-container',
    name: 'Apple Container',
    subtitle: 'Apple Container · bridge',
    kind: 'REMOTE',
    scope: 'CONTAINER',
    summary:
      'Linux Wayland apps in Apple Container. Guest agent publishes the bridge socket; host presents toplevels.',
    icon: 'symbol:shippingbox',
    thumbnail: 'assets/thumbs/vm.png',
    running: false,
    pinned: true,
    tag: 'Local',
  }),
  Object.freeze({
    id: 'desk',
    name: 'Desktop Linux',
    subtitle: 'pairing helper · bridge',
    kind: 'REMOTE',
    scope: 'HELPER',
    summary:
      'Trusted Linux desktop runs the pairing helper. Wayland guests stream over Wawona bridge.',
    icon: 'symbol:desktopcomputer',
    thumbnail: 'assets/thumbs/native.png',
    running: false,
    pinned: true,
    tag: 'Home',
  }),
  Object.freeze({
    id: 'laptop',
    name: 'Travel laptop',
    subtitle: 'wawona-bridge · socket',
    kind: 'REMOTE',
    scope: 'BRIDGE',
    summary: 'Direct bridge control socket on a remote host you already paired.',
    icon: 'symbol:laptopcomputer',
    thumbnail: 'assets/thumbs/vm.png',
    running: false,
    pinned: false,
    tag: 'Work',
  }),
  Object.freeze({
    id: 'lab',
    name: 'Lab box',
    subtitle: 'ssh · bridge advanced',
    kind: 'REMOTE',
    scope: 'SSH',
    summary: 'Advanced: SSH reachability then bridge tunnel. Power users only.',
    icon: 'symbol:link',
    thumbnail: 'assets/thumbs/term.png',
    running: false,
    pinned: false,
    tag: 'Remote',
  }),
]);

const palette: readonly string[] = Object.freeze([
  'Blue',
  'Green',
  'Orange',
  'Purple',
  'Red',
  'Yellow',
  'Gray',
]);

function ack(name: string): ProfileAck {
  return { name };
}

function ensureTag(state: CatalogState, raw: string, color: string): string {
  const name = raw.trim();
  const existing = state.tags.find((t) => t.name.toLowerCase() === name.toLowerCase());
  if (existing) return existing.id;
  state.nextTag += 1;
  const id = `tag-${state.nextTag}`;
  const chosen = color || palette.at((state.nextTag - 1) % palette.length) || 'Blue';
  state.tags.push({ id, name, color: chosen });
  return id;
}

function linkIdsFor(state: CatalogState, machineId: string): string[] {
  const hit = state.links.find((entry) => entry.id === machineId);
  return hit ? hit.tags : [];
}

function setLinkIds(state: CatalogState, machineId: string, ids: string[]): void {
  const next: LinkEntry[] = [];
  let replaced = false;
  for (const entry of state.links) {
    if (entry.id === machineId) {
      next.push({ id: entry.id, tags: ids });
      replaced = true;
    } else {
      next.push({ id: entry.id, tags: entry.tags });
    }
  }
  if (!replaced) next.push({ id: machineId, tags: ids });
  state.links = next;
}

function deleteLinkIds(state: CatalogState, machineId: string): void {
  state.links = state.links.filter((entry) => entry.id !== machineId);
}

function projectTags(state: CatalogState): void {
  const byId = new Map<string, string>();
  for (const t of state.tags) byId.set(t.id, t.name);
  for (const m of state.profiles) {
    const ids = linkIdsFor(state, m.id);
    m.tag = ids
      .map((id) => byId.get(id))
      .filter((name): name is string => Boolean(name))
      .join(', ');
  }
}

function registerTags(state: CatalogState, raw: string, color: string): string[] {
  const ids: string[] = [];
  for (const value of raw.split(',')) {
    const name = value.trim();
    if (!name) continue;
    const id = ensureTag(state, name, color);
    if (!ids.includes(id)) ids.push(id);
  }
  return ids;
}

function seedCatalog(): CatalogState {
  const state: CatalogState = {
    profiles: seed.map((m) => ({ ...m })),
    tags: [],
    links: [],
    nextTag: 0,
  };
  for (const profile of state.profiles) {
    const color = palette.at(state.tags.length % palette.length) || 'Blue';
    setLinkIds(state, profile.id, registerTags(state, profile.tag, color));
  }
  projectTags(state);
  return state;
}

function loadCatalog(raw: string): CatalogState {
  const text = String(raw ?? '').trim();
  if (!text) return seedCatalog();
  try {
    const parsed = JSON.parse(text) as Partial<CatalogState>;
    if (!Array.isArray(parsed.profiles) || !Array.isArray(parsed.tags)) {
      return seedCatalog();
    }
    const parsedLinks: LinkEntry[] = Array.isArray(parsed.links)
      ? parsed.links
          .filter((e): e is LinkEntry => typeof e === 'object' && e !== null && typeof e.id === 'string' && Array.isArray(e.tags))
          .map((e) => ({ id: e.id, tags: e.tags.map((x) => String(x)) }))
      : [];
    const state: CatalogState = {
      profiles: parsed.profiles.map((m) => ({ ...m })),
      tags: parsed.tags.map((t) => ({ ...t })),
      links: parsedLinks,
      nextTag: typeof parsed.nextTag === 'number' ? parsed.nextTag : parsed.tags.length,
    };
    projectTags(state);
    return state;
  } catch {
    return seedCatalog();
  }
}

function saveCatalog(state: CatalogState): ProfileAck {
  projectTags(state);
  return ack(JSON.stringify(state));
}

function fzfScore(pattern: string, candidate: string): number | null {
  if (!pattern) return 0;
  const p = Array.from(pattern.toLowerCase());
  const c = Array.from(candidate.toLowerCase());
  if (p.length > c.length) return null;
  const boundary = new Set([' ', '_', '-', '/', '.', ':']);
  let score = 0;
  let pi = 0;
  let ci = 0;
  let lastMatch = -1;
  while (pi < p.length && ci < c.length) {
    if (p.at(pi) === c.at(ci)) {
      score += 8;
      if (lastMatch >= 0) {
        const gap = ci - lastMatch - 1;
        score += gap === 0 ? 14 : -Math.min(gap, 10);
      }
      if (ci === 0) score += 10;
      else if (boundary.has(c.at(ci - 1) || '')) score += 9;
      lastMatch = ci;
      pi += 1;
    }
    ci += 1;
  }
  return pi === p.length ? score : null;
}

function splitWords(text: string): string[] {
  return text.toLowerCase().split(/[\s_/.,:·-]+/).filter(Boolean);
}

function tightSubsequenceScore(pattern: string, word: string): number | null {
  const p = Array.from(pattern.toLowerCase());
  const w = Array.from(word.toLowerCase());
  if (p.length < 2 || p.length > w.length) return null;
  let pi = 0;
  let wi = 0;
  let last = -1;
  let score = 0;
  while (pi < p.length && wi < w.length) {
    if (p.at(pi) === w.at(wi)) {
      if (last >= 0) {
        const gap = wi - last - 1;
        if (gap > 2) return null;
        score += gap === 0 ? 14 : -gap * 2;
      } else {
        score += wi === 0 ? 10 : 0;
      }
      score += 8;
      last = wi;
      pi += 1;
    }
    wi += 1;
  }
  return pi === p.length ? Math.min(score, 200) : null;
}

function scoreField(term: string, raw: string, weight: number, allowFuzzy: boolean): number | null {
  const value = raw.trim().toLowerCase();
  if (!value) return null;
  if (value === term) return weight + 1000;
  const words = splitWords(value);
  if (words.some((w) => w.startsWith(term))) return weight + 500;
  if (value.includes(term)) return weight + 250;
  if (!allowFuzzy) return null;
  let best: number | null = null;
  for (const w of words) {
    const s = tightSubsequenceScore(term, w);
    if (s !== null && (best === null || s > best)) best = s;
  }
  if (best === null) {
    const compact = words.join('');
    if (compact.length <= 24) best = tightSubsequenceScore(term, compact);
  }
  return best === null ? null : weight + best;
}

function machineScore(m: Machine, query: string): number | null {
  const trimmed = query.trim();
  if (!trimmed) return 0;
  const fields: readonly [string, number, boolean][] = [
    [m.name, 400, true],
    [m.tag, 260, true],
    [m.subtitle, 200, false],
    [m.kind, 120, false],
    [m.scope, 120, false],
    [m.summary, 60, false],
  ];
  let total = 0;
  for (const rawTerm of trimmed.split(/\s+/).filter(Boolean)) {
    const term = rawTerm.toLowerCase();
    let best: number | null = null;
    for (const [value, weight, allowFuzzy] of fields) {
      const s = scoreField(term, value, weight, allowFuzzy);
      if (s !== null && (best === null || s > best)) best = s;
    }
    if (best === null) return null;
    total += best;
  }
  return total;
}

function matchNameParts(name: string, query: string) {
  const needle = Array.from(query.trim().toLowerCase().replace(/\s+/g, ''));
  const parts: { i: number; ch: string; hit: boolean }[] = [];
  let needleIndex = 0;
  const chars = Array.from(name);
  for (let i = 0; i < chars.length; i += 1) {
    const ch = chars.at(i) || '';
    let hit = false;
    if (needleIndex < needle.length && ch.toLowerCase() === needle.at(needleIndex)) {
      hit = true;
      needleIndex += 1;
    }
    parts.push({ i, ch, hit });
  }
  return parts;
}

export function sidebarSnapshot(raw: string, query: string, filter: string, sorted: string) {
  const state = loadCatalog(raw);
  const q = String(query ?? '');
  const f = String(filter ?? '');
  const colorMatch = (id: string, color: string) =>
    state.tags.some((t) => t.id === id && t.color.toLowerCase() === color.toLowerCase());
  const visible = state.profiles
    .filter((m) => {
      if (!f) return true;
      const ids = linkIdsFor(state, m.id);
      return ids.some(
        (k) => k === f || (f.startsWith('color:') && colorMatch(k, f.slice('color:'.length))),
      );
    })
    .map((m) => {
      const ids = linkIdsFor(state, m.id);
      const color = (q.startsWith('color:') ? q.slice('color:'.length) : q).trim();
      if (color && ids.some((k) => colorMatch(k, color))) return { m, score: 0 };
      if (q.startsWith('tag:')) {
        const wanted = q.slice('tag:'.length).trim().toLowerCase();
        return m.tag.split(',').some((t) => t.trim().toLowerCase() === wanted)
          ? { m, score: 0 }
          : null;
      }
      if (q.startsWith('color:')) return null;
      const score = machineScore(m, q);
      return score === null ? null : { m, score };
    })
    .filter((entry): entry is { m: Machine; score: number } => entry !== null);
  if (sorted === 'yes') {
    visible.sort((a, b) => {
      const ta = a.m.tag ? a.m.tag.toLowerCase() : '~';
      const tb = b.m.tag ? b.m.tag.toLowerCase() : '~';
      return ta.localeCompare(tb) || a.m.name.toLowerCase().localeCompare(b.m.name.toLowerCase());
    });
  }
  if (q.trim()) visible.sort((a, b) => b.score - a.score);
  return {
    payload: JSON.stringify({
      machines: visible.map(({ m }) => ({
        id: m.id,
        name: m.name,
        icon: m.icon,
        kind: m.kind,
        pinned: m.pinned,
        tags: linkIdsFor(state, m.id),
      })),
      tags: state.tags,
      pins: state.profiles.filter((m) => m.pinned).length,
      filter: f,
      sorted: sorted === 'yes',
      searching: q.trim().length > 0,
    }),
  };
}

export function checkProfile(
  method: string,
  host: string,
  user: string,
  port: string,
  socket: string,
  names: string,
): ProfileAck {
  if ([host, user, port, socket, names].some((s) => /[|\r\n]/.test(s))) {
    return ack('Remove vertical bars and line breaks.');
  }
  if (method === 'ssh' && port && (!/^\d+$/.test(port) || +port < 1 || +port > 65535)) {
    return ack('Enter a port from 1 to 65535 or leave it blank.');
  }
  if (method === 'ssh' && [host, user].some((s) => /^-|\s/.test(s))) {
    return ack('Check the SSH host and username.');
  }
  if ((method === 'bridge' || method === 'container') && socket && !socket.startsWith('/')) {
    return ack('Enter an absolute socket path or leave it blank.');
  }
  return ack('');
}

export function machineTags(raw: string): Tag[] {
  return loadCatalog(raw).tags.map((t) => ({ ...t }));
}

function applyTagChange(
  state: CatalogState,
  op: string,
  id: string,
  name: string,
  color: string,
): void {
  const index = state.tags.findIndex((t) => t.id === id);
  const tag = state.tags.at(index);
  if (op === 'save' && !id) {
    ensureTag(state, name, color);
  } else if (tag) {
    if (op === 'up' || op === 'down') {
      const dest = Math.max(0, Math.min(state.tags.length - 1, index + (op === 'up' ? -1 : 1)));
      const [moved] = state.tags.splice(index, 1);
      if (moved) state.tags.splice(dest, 0, moved);
    } else if (op === 'save') {
      tag.name = name;
      tag.color = color;
    } else if (op === 'delete') {
      state.tags.splice(index, 1);
      state.links = state.links.map((entry) => ({
        id: entry.id,
        tags: entry.tags.filter((k) => k !== id),
      }));
    }
  }
}

export function tagChange(raw: string, op: string, id: string, name: string, color: string): ProfileAck {
  const state = loadCatalog(raw);
  applyTagChange(state, op, id, name, color);
  return saveCatalog(state);
}

export function organize(raw: string, value: string): ProfileAck {
  const state = loadCatalog(raw);
  const parts = String(value ?? '').split('|');
  const [op, a, b, c] = parts;
  if (op === 'create' && a && b && b.trim() && !b.includes(',')) {
    if (state.profiles.some((m) => m.id === a)) {
      const id = ensureTag(state, b, c ?? 'Blue');
      const ids = linkIdsFor(state, a).slice();
      if (!ids.includes(id)) ids.push(id);
      setLinkIds(state, a, ids);
    }
  } else if (op === 'assign' || op === 'toggle') {
    if (a && b && state.profiles.some((m) => m.id === a) && state.tags.some((t) => t.id === b)) {
      const ids = linkIdsFor(state, a).slice();
      if (op === 'toggle' && ids.includes(b)) {
        setLinkIds(state, a, ids.filter((k) => k !== b));
      } else {
        if (!ids.includes(b)) ids.push(b);
        setLinkIds(state, a, ids);
      }
    }
  } else if (op === 'move' && a && b) {
    const from = state.tags.findIndex((t) => t.id === a);
    const to = state.tags.findIndex((t) => t.id === b);
    if (from >= 0 && to >= 0) {
      const [moved] = state.tags.splice(from, 1);
      if (moved) state.tags.splice(to, 0, moved);
    }
  } else if (op === 'rename' && a && b) {
    applyTagChange(state, 'save', a, b, c ?? 'Blue');
  } else if ((op === 'up' || op === 'down' || op === 'delete') && a) {
    applyTagChange(state, op, a, '', '');
  }
  return saveCatalog(state);
}

export function machineProfiles(raw: string): Machine[] {
  return loadCatalog(raw).profiles.map((m) => ({ ...m }));
}

function codedError(message: string, code: string): Error {
  return Object.assign(new Error(message), { code });
}

export function machineProfilePut(
  raw: string,
  id: string,
  name: string,
  subtitle: string,
  kind: string,
  scope: string,
  summary: string,
  icon: string,
  thumbnail: string,
  running: boolean,
  pinned: boolean,
  tag: string,
  color: string,
): ProfileAck {
  const state = loadCatalog(raw);
  if (!id || !String(name).trim()) {
    throw codedError('Machine id and name are required.', 'E_PROFILE_REQUIRED');
  }
  if (pinned && state.profiles.filter((m) => m.pinned && m.id !== id).length >= 6) {
    throw codedError('Unpin a machine first. You can pin up to six.', 'E_PIN_LIMIT');
  }
  const tagIds = registerTags(state, String(tag), color);
  setLinkIds(state, String(id), tagIds);
  const i = state.profiles.findIndex((m) => m.id === String(id));
  const existing = i >= 0 ? state.profiles.at(i) : undefined;
  if (existing && existing.kind === 'PORT') {
    state.profiles.splice(i, 1, {
      ...existing,
      name: String(name),
      summary: String(summary),
      tag: '',
    });
  } else if (existing) {
    state.profiles.splice(i, 1, {
      ...existing,
      name: String(name),
      subtitle: String(subtitle),
      scope: String(scope),
      summary: String(summary),
      tag: '',
    });
  } else {
    state.profiles.push({
      id: String(id),
      name: String(name),
      subtitle: String(subtitle),
      kind: String(kind),
      scope: String(scope),
      summary: String(summary),
      icon: String(icon),
      thumbnail: String(thumbnail),
      running: Boolean(running),
      pinned: Boolean(pinned),
      tag: '',
    });
  }
  return saveCatalog(state);
}

export function machineProfileDelete(raw: string, id: string): ProfileAck {
  const state = loadCatalog(raw);
  const key = String(id);
  if (state.profiles.some((m) => m.id === key && m.kind === 'PORT')) {
    throw codedError('Built-in port profiles cannot be removed.', 'E_PORT_PROTECTED');
  }
  state.profiles = state.profiles.filter((m) => m.id !== key);
  deleteLinkIds(state, key);
  return saveCatalog(state);
}

export function machineProfilePatch(raw: string, id: string, field: string, value: string): ProfileAck {
  const state = loadCatalog(raw);
  const key = String(id);
  const f = String(field);
  const val = String(value);
  if (f === 'running' && key === '*') {
    const on = val === 'true';
    state.profiles = state.profiles.map((m) => ({ ...m, running: on }));
    return saveCatalog(state);
  }
  const i = state.profiles.findIndex((m) => m.id === key);
  const row = state.profiles.at(i);
  if (!row) throw codedError(`Unknown machine: ${key}`, 'E_NOT_FOUND');
  if (f === 'running') state.profiles.splice(i, 1, { ...row, running: val === 'true' });
  else if (
    f === 'pinned' &&
    val === 'true' &&
    state.profiles.filter((m) => m.pinned && m.id !== key).length >= 6
  ) {
    throw codedError('Unpin a machine first. You can pin up to six.', 'E_PIN_LIMIT');
  } else if (f === 'pinned') state.profiles.splice(i, 1, { ...row, pinned: val === 'true' });
  else if (f === 'tag') {
    setLinkIds(state, key, registerTags(state, val, 'Blue'));
  } else {
    throw codedError(`Unknown patch field: ${f}`, 'E_BAD_FIELD');
  }
  return saveCatalog(state);
}

export function machineSearchHits(raw: string, query: string) {
  const state = loadCatalog(raw);
  const q = String(query ?? '');
  if (!q.trim()) return [];
  return state.profiles
    .map((m) => {
      const score = machineScore(m, q);
      const field = [
        ['Tag', m.tag],
        ['Connection', m.subtitle],
        ['Notes', m.summary],
        ['Location', m.scope],
        ['Type', m.kind],
      ].find(([, v]) => v.toLowerCase().includes(q.trim().toLowerCase()));
      return score === null
        ? null
        : { id: m.id, score, profile: { ...m }, context: field ? field.join(': ') : m.subtitle };
    })
    .filter((h): h is { id: string; score: number; profile: Machine; context: string } => h !== null)
    .sort((a, b) => {
      if (b.score !== a.score) return b.score - a.score;
      const left = state.profiles.find((m) => m.id === a.id)?.name ?? '';
      const right = state.profiles.find((m) => m.id === b.id)?.name ?? '';
      return left.localeCompare(right, undefined, { sensitivity: 'base' });
    });
}

export function matchNameHighlights(raw: string, query: string) {
  const state = loadCatalog(raw);
  const q = String(query ?? '');
  if (!q.trim()) return [];
  return state.profiles.map((m) => ({ id: m.id, parts: matchNameParts(m.name, q) }));
}
