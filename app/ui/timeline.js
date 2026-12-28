'use strict';
// 타임라인. 보이는 만큼만 그려서 길게 늘여도 느려지지 않는다.
const LANES = {
  text: { name: tx('제목'), icon: 'text', h: 24, kind: 'text', color: '#db664d' }, caption: { name: tx('자막'), icon: 'caption', h: 24, kind: 'caption', color: '#cc8038' }, effect: { name: tx('효과'), icon: 'effect', h: 24, kind: 'effect', color: '#8f6be6' }, speed: { name: tx('속도'), icon: 'speed', h: 24, kind: 'speed', color: '#a8508f' },
  image: { name: tx('이미지'), icon: 'image', h: 24, kind: 'image', color: '#3da87a' }, face: { name: tx('얼굴'), icon: 'face', h: 24 }, clip: { name: tx('영상'), icon: 'clip', h: 24, color: '#3a6ea8' }, video: { name: tx('화면'), icon: 'media', h: 52 },
  mic: { name: tx('마이크'), icon: 'mic', h: 30 }, system: { name: tx('컴퓨터'), icon: 'pc', h: 30 }, sound: { name: tx('소리'), icon: 'sound', h: 24, kind: 'sound', color: '#408cdb' }, music: { name: tx('음악'), icon: 'music', h: 24 },
};
const cv = $('tl'), g = cv.getContext('2d'), GUT = 78, RULER = 22, GAP = 4, pics = new Map();
let zoom = 1, media = null, mediaKey = '', mediaPath = '', drag = null;

function loadMedia() {
  const key = JSON.stringify([proj().screenPath, st.clips.map(c => [c.path, c.fileStart, c.fileEnd]), conf().swapAudio]);
  if (key === mediaKey) return;
  mediaKey = key;
  if (mediaPath !== proj().screenPath) { mediaPath = proj().screenPath; media = null; }   // 앞 프로젝트의 소리 모양이 남아 보이지 않게
  if (!st.clips.length) { media = null; return tl(); }
  invoke('media').then(m => { if (mediaKey === key) { media = m; tl(); if (tab === 'audio') calm(drawLeft); } }).catch(() => {});
}
/** 소스마다 한 줄. 화면과 얼굴뿐인 편집은 예전처럼 '얼굴' 한 줄로 둔다. 줄의 이름은 src:own(영상 자신), src:0(얼굴), src:1… */
const laneSrc = k => k?.startsWith('src:') ? k === 'src:own' ? null : +k.slice(4) : undefined;
const srcLanes = () => st.clips?.some(c => c.cameras.length > 1) ? ['src:own', ...[...new Set(st.clips.flatMap(c => c.cameras.map(m => m.number)))].sort((a, b) => a - b).map(n => 'src:' + n)] : null;
function laneOf(k) {
  const n = laneSrc(k); if (n === undefined) return LANES[k];
  const has = c => c && !c.blank && (n == null || c.cameras.some(m => m.number === n)), c = [clipAt(now), ...(st.clips || [])].find(has);
  return { name: srcName(c, n), icon: srcIcon({ ...c?.cameras.find(m => m.number === n), number: n }), h: 20, src: n };
}
/** 한 소스의 줄에 놓을 막대들: 잇달아 같은 모습인 조각은 하나로 잇는다 */
function srcBars(n) {
  const out = [];
  for (const s of st.segments) {
    const c = clipAt(s.start); if (!c || n != null && !c.cameras.some(m => m.number === n)) continue;
    const show = showOf(s, n), p = out.at(-1); if (show === 'hidden') continue;
    if (p && p.show === show && p.clip === c && Math.abs(p.end - s.start) < .001) { p.end = s.end; p.last = s; } else out.push({ start: s.start, end: s.end, show, clip: c, src: n, first: s, last: s });
  }
  return out;
}
const lanes = () => Object.keys(LANES).flatMap(k => k === 'face' && srcLanes() || [k]).filter(k => ({ face: st.clips?.some(c => c.cameras.length), sound: proj()?.proposals.some(p => p.kind === 'sound'), speed: proj()?.proposals.some(p => p.kind === 'speed'), music: !!conf().musicPath, system: !!media?.wave2?.length })[k] ?? true);
/** 직접 만드는 프로젝트는 끝 뒤에도 놓을 수 있게 빈 자리를 둔다 */
const viewLen = () => { const d = proj()?.duration || 0; return st.standalone ? Math.max(10, d * 1.15) : Math.max(d, 0.1); };
/** 가장 크게 늘이면 20초쯤이 화면에 가득 찬다(짧은 영상은 12배) */
const most = () => Math.max(12, viewLen() / 20);
const scale = () => Math.max(0.01, ($('tlbox').clientWidth - GUT - 14) / viewLen() * Math.min(zoom, most()));
const X = t => GUT + t * scale(), T = x => (x + $('tlbox').scrollLeft - GUT) / scale();
function tl() { if (!tl.wait) { tl.wait = true; requestAnimationFrame(() => { tl.wait = false; if (st.open) paintTl(); }); } }
function pic(src) { let i = pics.get(src); if (!i) { i = new Image(); i.onload = tl; i.src = src; pics.set(src, i); } return i.complete && i.naturalWidth ? i : null; }
const iconPaths = {};
function paintIcon(name, x, y, color) { g.save(); g.translate(x, y); g.scale(12 / 24, 12 / 24); g.strokeStyle = color; g.lineWidth = 2; g.lineJoin = g.lineCap = 'round'; g.stroke(iconPaths[name] ||= new Path2D(ICONS[name])); g.restore(); }
/** 자리마다 세로 위치 */
function rows() { let y = RULER; const used = new Set(proj().proposals.map(q => q.kind)); return lanes().map(k => { const r = { k, y, h: laneOf(k).kind && !used.has(laneOf(k).kind) ? 16 : laneOf(k).h }; y += r.h + GAP; return r; }); }   // 빈 줄은 얇게

function paintTl() {
  const box = $('tlbox'), w = box.clientWidth, h = box.clientHeight, d = devicePixelRatio, rs = rows(), full = rs.at(-1).y + rs.at(-1).h + 6;
  if (!box.spacer) box.append(box.spacer = el('div'));
  Object.assign(box.spacer.style, { width: GUT + viewLen() * scale() + 12 + 'px', height: Math.max(0, full - h) + 'px' });
  // 음악·소리 줄은 아래쪽이라 창이 낮으면 넣어도 안 보인다. 새로 생기면 보이는 데까지 내린다
  const was = box.lanes, of = proj().screenPath, born = rs.findLast(r => (r.k === 'music' || r.k === 'sound') && was?.of === of && !was.keys.includes(r.k)); box.lanes = { of, keys: rs.map(r => r.k) };
  if (born && born.y + born.h + 6 > box.scrollTop + h) box.scrollTo({ top: born.y + born.h + 6 - h, behavior: 'smooth' });
  if (cv.width !== Math.round(w * d) || cv.height !== Math.round(h * d)) { cv.width = Math.round(w * d); cv.height = Math.round(h * d); cv.style.width = w + 'px'; cv.style.height = h + 'px'; }
  const left = box.scrollLeft, top = box.scrollTop, k = scale(), dur = proj().duration, x = t => X(t) - left, see = (a, b) => x(b) > GUT && x(a) < w, m = marked();
  g.setTransform(d, 0, 0, d, 0, 0); g.clearRect(0, 0, w, h);
  g.font = '11px -apple-system, "Segoe UI", sans-serif'; g.textBaseline = 'middle';
  const bar = (a, b, y, hh, c, o = {}) => {   // 막대 하나: 색, 글자, 고른 테두리
    const l = x(a), ww = Math.max(3, (b - a) * k - 1);
    g.globalAlpha = o.dim ? .4 : 1; g.fillStyle = c; g.beginPath(); g.roundRect(l, y, ww, hh, 4); g.fill();
    if (o.text) { g.save(); g.beginPath(); g.rect(Math.max(l, GUT), y, Math.min(l + ww - 4, o.until ? x(o.until) - 2 : Infinity) - Math.max(l, GUT), hh); g.clip(); g.fillStyle = '#fff'; g.fillText(o.text, Math.max(l, GUT) + 6, y + hh / 2 + .5); g.restore(); }
    if (o.on) { g.strokeStyle = '#fff'; g.lineWidth = 2; g.beginPath(); g.roundRect(l + 1, y + 1, ww - 2, hh - 2, 4); g.stroke(); g.fillStyle = '#fff'; if (ww > 18) { g.fillRect(l + 4, y + 6, 2, hh - 12); g.fillRect(l + ww - 6, y + 6, 2, hh - 12); } }
    g.globalAlpha = 1;
  };
  g.save(); g.beginPath(); g.rect(GUT, RULER, w, h); g.clip();
  for (const r of rs) {
    const L = laneOf(r.k), y = r.y - top; if (y > h || y + r.h < RULER) continue;
    g.fillStyle = sel.lane === r.k ? 'rgba(33,204,214,.10)' : 'rgba(255,255,255,.025)'; g.fillRect(GUT, y, w, r.h);
    if (L.kind) { const row = proj().proposals.filter(q => q.kind === L.kind).map(q => [q, live(q)]), at = row.map(o => o[1].start).sort((a, b) => a - b); for (const [q, e] of row) if (see(e.start, e.end)) bar(e.start, e.end, y, r.h, L.color, { on: q.id === sel.item, until: at.find(s => s > e.start + .01) /* 겹친 막대에 가려 글자가 토막 나지 않게 다음 막대 앞까지만 쓴다 */, text: q.kind === 'effect' ? EFFECT[q.effect] : q.kind === 'speed' ? paceName(q) : q.text?.replace(/\*([^*]+)\*/g, '$1') ?? called(q.path), dim: q.status === 'rejected' || q.gone }); }
    if (r.k === 'face') for (const s of st.segments) if (see(s.start, s.end)) bar(s.start, s.end, y, r.h, { pip: '#2f6a6e', screenOnly: '#3c3c42', faceFull: '#6a4c8c' }[s.layout], { text: (s.end - s.start) * k > 50 ? segLabel(s) : '' });
    if (L.src !== undefined) for (const b of srcBars(L.src)) { const e = drag?.moved && drag.bar && drag.bar.src === b.src && drag.bar.start === b.start ? drag : b; if (see(e.start, e.end)) bar(e.start, e.end, y, r.h, b.show === 'full' ? '#2b7f86' : '#6a4c8c', { text: (e.end - e.start) * k > 44 ? SHOW[b.show] : '' }); }
    if (r.k === 'clip') st.clips.forEach(c => { const e = live(c); if (see(e.start, e.end)) bar(e.start, e.end, y, r.h, c.blank ? '#55555c' : L.color, { on: c.id === sel.clip, text: c.name }); });
    if (r.k === 'video') for (const c of st.clips) {
      if (!see(c.start, c.end)) continue;
      const P = media?.pics[c.path]; g.save(); g.beginPath(); g.roundRect(x(c.start), y, (c.end - c.start) * k - 1, r.h, 4); g.clip(); g.fillStyle = c.blank || '#27272b'; g.fillRect(x(c.start), y, (c.end - c.start) * k, r.h);
      if (P?.length) { const cw = r.h * 16 / 9, a = x(c.start); for (let i = Math.max(0, Math.floor((GUT - a) / cw)); a + i * cw < Math.min(w, x(c.end)); i++) { const t = c.fileStart + (i + .5) * cw / k, im = pic(P[clamp(Math.floor(t / c.fileLength * P.length), 0, P.length - 1)]); if (im) { const s = Math.max(cw / im.naturalWidth, r.h / im.naturalHeight), sw = cw / s, sh = r.h / s; g.drawImage(im, (im.naturalWidth - sw) / 2, (im.naturalHeight - sh) / 2, sw, sh, a + i * cw, y, cw + .5, r.h); } } }
      g.restore();
    }
    if (r.k === 'mic' || r.k === 'system') {
      const v = r.k === 'mic' ? media?.wave : media?.wave2, s = (r.k === 'mic' ? media?.waveStep : media?.wave2Step) || 1, vol = r.k === 'mic' ? conf().micVolume : conf().systemVolume;
      g.fillStyle = r.k === 'mic' ? 'rgba(33,204,214,.65)' : 'rgba(120,150,230,.65)'; g.globalAlpha = vol > 0 ? 1 : .25;
      if (v) for (let i = Math.max(0, Math.floor((GUT - x(0)) / k / s)), px = -1, big = 0; i < v.length; i++) { const p = Math.floor(x(i * s)); if (p > w) break; big = Math.max(big, v[i]); if (p > px) { const hh = Math.max(1, big * r.h * clamp(vol, .3, 1)); g.fillRect(p, y + (r.h - hh) / 2, Math.max(1, s * k - .5), hh); px = p; big = 0; } }
      g.globalAlpha = 1;
    }
    if (r.k === 'music') bar(0, dur, y, r.h, '#4b7f4f', { text: '♪ ' + called(conf().musicPath) });
    if (['video', 'mic', 'system'].includes(r.k)) { g.fillStyle = 'rgba(14,14,16,.76)'; let t = 0; for (const s of [...st.segments, { start: dur, end: dur }]) { if (s.start - t > .01) g.fillRect(x(t), y, (s.start - t) * k, r.h); t = s.end; } }
  }
  const q = item(), at = rs.find(r => r.k === 'video');
  if (q && ['cut', 'layout'].includes(q.kind) && at) { g.strokeStyle = q.kind === 'cut' ? '#fa5c66' : '#21ccd6'; g.lineWidth = 2; g.strokeRect(x(q.start), at.y - top, (q.end - q.start) * k, at.h); }
  if (m) { g.fillStyle = 'rgba(33,204,214,.14)'; g.fillRect(x(m[0]), RULER, (m[1] - m[0]) * k, h); g.fillStyle = '#21ccd6'; g.fillRect(x(m[0]) - 1, RULER, 2, h); g.fillRect(x(m[1]) - 1, RULER, 2, h); }
  if (drag?.slot != null) { g.fillStyle = '#fff'; g.fillRect(x(drag.slot) - 1.5, RULER, 3, h); }
  if (drag?.snap != null) { g.fillStyle = '#ffdb1a'; g.fillRect(x(drag.snap) - .5, RULER, 1, h); }
  g.restore();
  // 눈금자
  g.save(); g.beginPath(); g.rect(GUT, 0, w, h); g.clip();
  g.fillStyle = '#1a1a1d'; g.fillRect(GUT, 0, w, RULER); if (m) { g.fillStyle = 'rgba(33,204,214,.35)'; g.fillRect(x(m[0]), 0, (m[1] - m[0]) * k, RULER); }
  const gap = [.1, .5, 1, 2, 5, 10, 30, 60, 120, 300, 600].find(v => v * k > 62) || 1200;
  for (let i = Math.max(0, Math.floor((left) / k / gap)); x(i * gap) < w; i++) { g.fillStyle = 'rgba(255,255,255,.2)'; g.fillRect(x(i * gap), 13, 1, 9); g.fillStyle = 'rgba(255,255,255,.5)'; g.fillText(mmss(i * gap, gap < 1 ? 1 : 0), x(i * gap) + 4, 10); }
  g.fillStyle = '#fff'; g.fillRect(x(now) - .75, 6, 1.5, h); g.beginPath(); g.roundRect(x(now) - 5, 3, 10, 11, 3); g.fill();
  g.restore();
  // 줄 이름
  g.fillStyle = '#1a1a1d'; g.fillRect(0, 0, GUT - 4, h); g.save(); g.beginPath(); g.rect(0, RULER, GUT, h); g.clip();
  for (const r of rs) { const on = sel.lane === r.k, y = r.y - top, c = on ? '#21ccd6' : 'rgba(255,255,255,.6)'; if (on) { g.fillStyle = 'rgba(33,204,214,.14)'; g.beginPath(); g.roundRect(4, y, GUT - 12, r.h, 4); g.fill(); } paintIcon(laneOf(r.k).icon, 9, y + r.h / 2 - 6, c); g.fillStyle = c; g.fillText(laneOf(r.k).name, 27, y + r.h / 2 + .5, GUT - 29); }
  g.restore();
}
/** 끄는 동안에는 아직 저장하지 않은 자리를 그린다 */
const live = o => drag?.moved && drag.id === o.id && drag.start != null ? { start: drag.start, end: drag.end } : o;
function follow() { const b = $('tlbox'), x = X(now) - b.scrollLeft; if (x < GUT || x > b.clientWidth - 40) b.scrollLeft += x - GUT - 40; }

function hitTl(e) {
  const r = cv.getBoundingClientRect(), px = e.clientX - r.left, py = e.clientY - r.top, t = T(px), row = py < RULER ? null : rows().find(o => { const y = py + $('tlbox').scrollTop; return y >= o.y && y < o.y + o.h; });
  if (px < GUT - 4) return { px, t, lane: row?.k, name: true };
  if (py < RULER) return { px, t, ruler: true };
  if (!row) return { px, t };
  const L = laneOf(row.k), near = 6 / scale(), list = L.kind ? proj().proposals.filter(q => q.kind === L.kind) : row.k === 'clip' ? st.clips : [];
  if (L.src !== undefined) { const b = srcBars(L.src).find(b => t >= b.start && t <= b.end), z = b && Math.min(near, (b.end - b.start) / 4); return { px, t, lane: row.k, src: L.src, bar: b, edge: b && (b.end - b.start) * scale() > 12 ? t < b.start + z ? 'start' : t > b.end - z ? 'end' : null : null }; }
  // 고른 것을 먼저 본다. 겹쳐 있어도 끝을 잡을 수 있다.
  const inside = o => t >= o.start - (o.id === (sel.item || sel.clip) ? near : 0) && t <= o.end + (o.id === (sel.item || sel.clip) ? near : 0), on = list.find(o => o.id === (sel.item || sel.clip) && inside(o)) || [...list].reverse().find(inside);
  if (!on) return { px, t, lane: row.k };
  const wide = (on.end - on.start) * scale(), z = Math.min(near, (on.end - on.start) / 4);
  return { px, t, lane: row.k, on, edge: wide > 12 && t < on.start + z ? 'start' : wide > 12 && t > on.end - z ? 'end' : wide <= 12 && on.id === (sel.item || sel.clip) && t > on.end ? 'end' : null };
}
/** 가까운 곳(재생 위치, 다른 막대의 끝, 영상 경계)에 붙인다 */
function snap(t, skip) {
  if (drag.free) return null;
  const near = 7 / scale(); let best = null;
  for (const v of [0, now, proj().duration, ...st.clips.flatMap(c => [c.start, c.end]), ...proj().proposals.filter(q => !['sync', 'cut', 'layout'].includes(q.kind) && q.id !== skip).flatMap(q => [q.start, q.end])]) if (Math.abs(v - t) < near && (best == null || Math.abs(v - t) < Math.abs(best - t))) best = v;
  return best;
}
cv.onpointerdown = e => {
  if (!st.open) return;
  document.activeElement?.blur?.(); getSelection()?.removeAllRanges();
  const h = hitTl(e);
  if (h.name) { if (h.lane) select(sel.lane === h.lane ? {} : { lane: h.lane }); return; }
  if (e.button === 2) { if (h.on) select(h.lane === 'clip' ? { clip: h.on.id } : { item: h.on.id }); return; }
  cv.setPointerCapture(e.pointerId);
  drag = { x0: e.clientX, t0: h.t, moved: false, mode: h.ruler ? 'range' : h.on ? (h.edge || 'move') : 'scrub', clip: h.lane === 'clip', o: h.on, id: h.on?.id, lane: h.lane, free: e.metaKey || e.ctrlKey };
  if (h.src !== undefined && !e.shiftKey) { Object.assign(drag, { src: h.src, bar: h.edge ? h.bar : null, mode: h.edge ? 'src' + h.edge : 'scrub' }); return tl(); }
  if (e.shiftKey && !h.on) drag.mode = 'range';
  if (h.on) select(drag.clip ? { clip: h.on.id } : { item: h.on.id });
  else if (drag.mode === 'scrub') { const q = h.lane === 'face' ? layoutAt(h.t) : ['video', 'mic', 'system'].includes(h.lane) && proj().proposals.find(p => p.kind === 'cut' && p.status !== 'rejected' && h.t >= p.start && h.t < p.end); if (q) select({ item: q.id }); else if (sel.item || sel.clip || sel.lane) select({}); }
  if (drag.mode === 'scrub' || drag.mode === 'range') seek(h.t);
  tl();
};
cv.onpointermove = e => {
  if (!st.open) return;
  if (!drag) { const h = hitTl(e); cv.style.cursor = h.edge ? 'ew-resize' : h.on ? 'grab' : 'default'; return; }
  if (!drag.moved && Math.abs(e.clientX - drag.x0) < 4) return;
  drag.moved = true; drag.free = e.metaKey || e.ctrlKey;
  const t = T(e.clientX - cv.getBoundingClientRect().left), by = t - drag.t0, o = drag.o, max = st.standalone ? 7200 : proj().duration;
  if (drag.mode === 'scrub') return seek(t);
  if (drag.mode === 'range') { mark = [clamp(drag.t0, 0, proj().duration), clamp(t, 0, proj().duration)]; seek(t); drawTools(); return; }
  drag.snap = null;
  if (drag.bar) {   // 소스 막대의 끝: 그 영상 안에서만 움직인다
    const b = drag.bar, a = snap(t); let v = a != null ? drag.snap = a : t;
    v = drag.mode === 'srcstart' ? clamp(v, b.clip.start, b.end - .1) : clamp(v, b.start + .1, b.clip.end);
    drag.start = drag.mode === 'srcstart' ? v : b.start; drag.end = drag.mode === 'srcend' ? v : b.end; return tl();
  }
  if (drag.mode === 'move' && drag.clip) {   // 영상은 순서를 바꾼다
    const rest = st.clips.filter(c => c.id !== o.id); drag.index = rest.filter(c => t > (c.start + c.end) / 2).length;
    drag.slot = drag.index < rest.length ? rest[drag.index].start : rest.at(-1)?.end ?? 0; cv.style.cursor = 'grabbing'; return tl();
  }
  if (drag.mode === 'move') {
    const len = o.end - o.start; let s = clamp(o.start + by, 0, Math.max(0, max - len)); const a = snap(s, o.id), b = snap(s + len, o.id);
    if (a != null) s = drag.snap = a; else if (b != null && b - len >= 0) { s = b - len; drag.snap = b; }
    drag.start = s; drag.end = s + len; cv.style.cursor = 'grabbing';
  } else {
    let v = clamp((drag.mode === 'start' ? o.start : o.end) + by, drag.clip ? -1e6 : 0, drag.clip ? 1e6 : max); const a = snap(v, o.id); if (a != null) v = drag.snap = a;
    if (drag.clip) { const lo = o.start - o.fileStart, hi = o.start + (o.fileLength - o.fileStart); v = drag.mode === 'start' ? clamp(v, lo, o.end - .1) : clamp(v, o.start + .1, o.blank ? 1e6 : hi); }
    drag.start = drag.mode === 'start' ? Math.min(v, o.end - .1) : o.start; drag.end = drag.mode === 'end' ? Math.max(v, o.start + .1) : o.end;
  }
  tl();
};
cv.onpointerup = async e => {
  const d = drag; if (!d) return;
  if (!d.moved && d.src !== undefined) { drag = null; seek(d.t0); const q = [item()].find(q => q?.kind === 'layout' && inUse(q) && now >= q.start && now < q.end) || layoutAt(now); if (!marked()) select(q ? { item: q.id } : { lane: d.lane }); return srcMenu(e.clientX, e.clientY, d.src, now); }
  if (!d.moved) { drag = null; if (d.mode === 'range') { if (marked() && !e.shiftKey) setMark(null, null); } else if (d.o) seek(clamp(d.t0, d.o.start, d.o.end - .02)); return tl(); }
  if (d.mode === 'range') { drag = null; return setMark(...(marked() || [null, null])); }
  if (d.start == null && d.index == null) { drag = null; return tl(); }
  if (d.bar) { await moveEdge(d); await refresh(); if (drag === d) drag = null; return tl(); }
  if (d.clip && d.mode === 'move') { if (d.index !== d.o.index) await run('move_clip', { id: d.id, index: d.index }, true); }
  else if (d.clip) await run('edit_clip', { id: d.id, ...(d.mode === 'start' ? { fileStart: Math.max(0, d.o.fileStart + d.start - d.o.start) } : { fileEnd: d.o.fileEnd + d.end - d.o.end }) }, true);
  else await run('update_layer', { id: d.id, start: d.start, end: d.end }, true);
  await refresh(); if (drag === d) drag = null; tl();
};
/** 소스 막대의 끝을 옮긴다. 늘린 곳에는 그 막대의 모습을, 줄인 곳에는 바로 옆 구간의 모습을 넣는다(옆이 없으면 숨긴다). */
async function moveEdge(d) {
  const b = d.bar, first = d.mode === 'srcstart', was = first ? b.start : b.end, v = first ? d.start : d.end, s = { start: Math.min(was, v), end: Math.max(was, v) };
  if (s.end - s.start < .05) return;
  const put = (n, show, g) => { const w = show === 'window' && windowsAt(g).find(w => w.src === n), more = w ? Object.fromEntries(['place', 'scale', 'x', 'y'].filter(k => w[k] != null).map(k => [k, w[k]])) : {}; return run('set_source', { ...s, src: n, show, ...more }, true); };
  if (first ? v < was : v > was) return put(b.src, b.show, first ? b.first : b.last);
  const t = first ? was - .01 : was + .01, g = clipAt(t) === b.clip && segAt(t), next = g ? showOf(g, b.src) : 'hidden';
  if (b.show === 'full' && g && fullOf(g) !== b.src) { await put(fullOf(g), 'full', g); if (next === 'window') await put(b.src, 'window', g); } else await put(b.src, next, g || b.first);
}
cv.onpointercancel = () => { drag = null; tl(); };
cv.ondblclick = e => { const h = hitTl(e); if (h.on?.text != null) $('right').querySelector('textarea')?.focus(); };
cv.oncontextmenu = e => {
  e.preventDefault(); if (!st.open) return; const h = hitTl(e); if (h.name) return;
  if (h.src !== undefined) return srcMenu(e.clientX, e.clientY, h.src, h.t);
  const some = !!(sel.item || sel.clip || marked());
  menu(e.clientX, e.clientY, [[tx('여기서 영상 나누기'), () => run('split_clip', { at: h.t }, true), !st.clips.length, keyName('split')], '-', [tx('잘라내기'), cutOut, !some, keyName('cutout')], [tx('복사'), copySel, !some, keyName('copy')], [tx('여기에 붙여넣기'), () => run('paste', { at: h.t }, true), !canPaste(), keyName('paste')], [tx('복제'), dupSel, !some, keyName('dup')], '-', [tx('지우기'), removeSel, !some && !pick, keyName('trash')]]);
};
$('tlbox').onscroll = tl;
$('tlbox').addEventListener('wheel', e => { if (!(e.metaKey || e.ctrlKey)) return; e.preventDefault(); setZoom(zoom * Math.exp(-e.deltaY / 200), e.clientX - cv.getBoundingClientRect().left); }, { passive: false });
function setZoom(z, px) {   // 손이 있는 곳(없으면 재생 위치)을 그대로 두고 늘인다
  px ??= clamp(X(now) - $('tlbox').scrollLeft, GUT, cv.clientWidth); const t = T(px); zoom = clamp(z, 1, most());
  paintTl(); $('tlbox').scrollLeft = X(t) - px; const i = $('tools').querySelector('input'); if (i) i.value = Math.log(zoom) / Math.log(most()); tl();
}

// ── 고른 것에 하는 일 ──
const chosen = () => { const q = item(); return { item: q && !['sync', 'cut', 'layout'].includes(q.kind) ? sel.item : undefined, clip: sel.clip, range: marked() || undefined }; };
const canPaste = () => st.clipboard && st.clipboard.clips + st.clipboard.items > 0;
const copySel = () => run('copy', chosen()), dupSel = () => run('duplicate', chosen(), true), pasteNow = () => run('paste', { at: now }, true);
const cutOut = async () => { if (await run('cut_out', chosen()) && !sel.item && !sel.clip) setMark(null, null); };
async function removeSel() {
  if (sel.item) return run('remove_proposal', { id: sel.item }, true);
  if (sel.clip) return run('remove_clip', { id: sel.clip }, true);
  if (pick) return cutWords();
  if (marked()) return cutMarked();
}
const cutMarked = async () => { const m = marked(); if (!m) return toast(tx('먼저 구간을 정하세요. 눈금자를 끌거나 타임라인 위의 단추를 누르세요.')); if (await run('add_cut', { start: m[0], end: m[1] })) setMark(null, null); };
// 속도: 표시한 구간, 고른 영상, 고른 속도 막대의 차례로 본다
const PACES = [.5, .75, 1, 1.25, 1.5, 2, 4, 8], times = v => +(+v).toFixed(2) + '×', paceName = q => times(q.scale ?? 1) + (q.volume === 0 ? ' · ' + tx('소리 끔') : '');
const paceSpan = () => { const m = marked(), q = item(), c = clip(); return m ? { start: m[0], end: m[1] } : c ? { start: c.start, end: c.end } : q?.kind === 'speed' ? { start: q.start, end: q.end } : null; };
const paceAt = t => proj().proposals.findLast(q => q.kind === 'speed' && q.status !== 'rejected' && t >= q.start && t < q.end);
async function setPace(v) {
  const s = paceSpan(); if (!s) return toast(tx('먼저 구간을 표시하거나 타임라인의 영상을 고르세요.'));
  const id = idOf(await run('set_speed', { ...s, speed: v, mute: paceAt((s.start + s.end) / 2)?.volume === 0 && v !== 1 }, true));
  await refresh(); if (id && !sel.clip) select({ item: id });
}
const paceMenu = e => { const r = e.currentTarget.getBoundingClientRect(); if (!paceSpan()) return setPace(1); menu(r.left, r.bottom + 4, PACES.map(v => [times(v), () => setPace(v)])); };
const paceChips = now => { const o = Object.fromEntries(PACES.map(v => ['x' + v, times(v)])); return chips(o, 'x' + now, k => setPace(+k.slice(1))); };
const selectAll = () => { const m = marked(), d = proj().duration; if (m && m[0] < .05 && m[1] > d - .05) setMark(null, null); else setMark(0, d); };
const addText = async kind => { const id = idOf(await run('add_text', { kind, text: kind === 'title' ? tx('제목') : tx('자막'), ...span() }, true)); if (id) { await refresh(); select({ item: id }); setTimeout(() => $('right').querySelector('textarea')?.select(), 30); } };
const splitNow = () => run('split_clip', { at: now }, true);
function drawTools() {
  if (!st.open) return;
  const m = marked(), some = !!(sel.item || sel.clip || m), z = el('input', { type: 'range', min: 0, max: 1, step: .01, value: Math.log(zoom) / Math.log(most()), oninput: e => setZoom(most() ** e.target.value) }); z.setAttribute('aria-label', tx('타임라인 크기'));
  const sep = () => el('i', { className: 'sep' });
  swap($('tools'),
    tool('all', withKey(tx('전체 구간'), 'all'), selectAll, { off: !proj().duration }), tool('markin', withKey(tx('여기부터'), 'markin'), () => setMark(now, mark[1]), { cls: mark[0] != null ? 'on' : '' }), tool('markout', withKey(tx('여기까지'), 'markout'), () => setMark(mark[0], now), { cls: mark[1] != null ? 'on' : '' }),
    ...(m ? [el('span', { className: 'range', textContent: `${mmss(m[0])} ~ ${mmss(m[1])}` }), tool('cut', withKey(tx('구간 자르기'), 'cut'), cutMarked, { label: tx('구간 자르기') }), tool('close', tx('구간 표시 지우기 (Esc)'), () => setMark(null, null))] : mark.some(x => x != null) ? [el('span', { className: 'range', textContent: mark[0] != null ? `${mmss(mark[0])} ~` : `~ ${mmss(mark[1])}` })] : []), sep(),
    tool('split', withKey(tx('재생 위치에서 나누기'), 'split'), splitNow, { off: !st.clips.length }), tool('copy', withKey(tx('복사'), 'copy'), copySel, { off: !some }), tool('paste', withKey(tx('붙여넣기'), 'paste'), pasteNow, { off: !canPaste() }), tool('dup', withKey(tx('복제'), 'dup'), dupSel, { off: !some }), tool('trash', withKey(tx('지우기'), 'trash'), removeSel, { off: !some && !pick }), tool('speed', tx('빠르게·느리게'), paceMenu, { label: tx('속도'), off: !st.clips.length }), sep(),
    tool('caption', withKey(tx('자막 넣기'), 'caption'), () => addText('caption'), { label: tx('자막') }), tool('text', withKey(tx('제목 넣기'), 'title'), () => addText('title'), { label: tx('제목') }), el('span', { className: 'gap' }),
    tool('minus', withKey(tx('줄이기'), 'smaller'), () => setZoom(zoom / 1.4)), z, tool('plus', withKey(tx('늘이기'), 'bigger'), () => setZoom(zoom * 1.4)));
}
