'use strict';
// 장면과 소스. 미리보기 아래의 띠(장면 단추, 소스의 작은 그림)와, 고른 화면 구성 구간의 속성.
// 소스 번호는 도구와 같다: 없음 = 영상 자신(화면 1), 0 = 얼굴 영상, 1부터 = 함께 찍은 카메라와 다른 모니터.
const clipAt = t => st.clips?.find(c => t >= c.start && t < c.end) || null, segAt = t => st.segments?.find(s => t >= s.start && t < s.end) || null, scenes = () => proj()?.scenes || [];
const srcName = (c, n) => n == null ? tx('화면 1') : told(c?.cameras.find(m => m.number === n)?.label || '') || tx`소스 ${n}`;
const near = (a, b) => a == null || b == null ? a == b : Math.abs(a - b) < 1e-4;
/** 지금 쓰이는 제안인가. 촬영 중에 바꾼 장면(live)은 승인해야 쓰인다(core의 Proposal::active) */
const inUse = q => q.status === 'accepted' || q.status === 'pending' && q.origin !== 'live';
/** 이 시각의 화면 구성 구간: 직접 정한 것이 먼저, 그다음은 나중 것 */
const layoutAt = t => { const l = proj().proposals.filter(q => q.kind === 'layout' && inUse(q) && t >= q.start && t < q.end); return l.findLast(q => q.origin === 'manual') || l.at(-1); };
/** 소스를 보이는 세 가지. 이름은 도구 set_source의 show와 같다 */
const SHOW = { full: tx('가득'), window: tx('작은 창'), hidden: tx('숨김') };
/** 화면을 채우는 소스(null은 영상 자신) */
const fullOf = g => g.layout === 'faceFull' ? g.cam || 0 : g.main ?? null;
/** 작은 창들. 빈 자리와 크기까지 앱(core의 windows_of)과 같은 규칙으로 채운다: cam의 것이 먼저고, 나머지는 빈 구석(오른쪽 아래, 왼쪽 아래, 오른쪽 위, 왼쪽 위)에 첫 창의 크기로. */
function windowsAt(g, s = conf()) {
  const f = fullOf(g), cam = g.cam || 0, l = g.layout === 'pip' && f !== cam ? [{ src: cam, place: g.place, scale: g.scale, x: g.x, y: g.y }] : [], old = l.length;
  for (const w of g.windows || []) { const n = w.src ?? null; if (l.length < 4 && n !== f && !l.some(x => x.src === n)) l.push({ ...w, src: n }); }
  const corner = (w, i) => {
    const own = i < old && !w.place, x = w.x ?? (own ? s.pipX : null), y = w.y ?? (own ? s.pipY : null), named = /^(top|bottom)(Left|Right)$/.test(w.place || '');
    if (!named && (x == null || y == null) && !own) return null;
    const left = x != null ? x < .5 : named ? /Left/.test(w.place) : !!s.pipLeft, top = y != null ? y < .5 : named && /^top/.test(w.place);
    return (top ? 'top' : 'bottom') + (left ? 'Left' : 'Right');
  };
  const used = l.map(corner).filter(Boolean), size = l[0]?.scale ?? s.pipScale;
  for (const w of l.slice(old)) { w.scale ??= size; if (!w.place && (w.x == null || w.y == null)) used.push(w.place = ['bottomRight', 'bottomLeft', 'topRight', 'topLeft'].find(p => !used.includes(p)) || 'bottomRight'); }
  return l;
}
const showOf = (g, n) => fullOf(g) === n ? 'full' : windowsAt(g).some(w => w.src === n) ? 'window' : 'hidden';
const winKey = l => JSON.stringify((l || []).map(w => [w.src ?? null, w.place ?? null, ...['scale', 'x', 'y'].map(k => w[k] == null ? null : +w[k].toFixed(4))]));
/** 장면이 이 구간의 모습과 같은가. 작은 화면의 자리는 화면+얼굴일 때만, 카메라는 얼굴이 보일 때만 본다. */
const sameLook = (s, g) => s.layout === g.layout && (s.layout === 'faceFull' || (s.main ?? null) === (g.main ?? null)) && (s.layout === 'screenOnly' || (s.cam || 0) === (g.cam || 0)) && (s.layout !== 'pip' || (s.place ?? null) === (g.place ?? null) && near(s.scale, g.scale) && near(s.x, g.x) && near(s.y, g.y)) && winKey(s.windows) === winKey(g.windows);
const sceneOf = g => g && scenes().find(s => sameLook(s, g));
/** 타임라인의 얼굴 줄에 적는 글: 장면의 이름, 없으면 구성과 고른 소스 */
function segLabel(g) {
  const s = sceneOf(g); if (s) return s.name;
  const c = clipAt(g.start), l = [g.main != null && g.layout !== 'faceFull' ? srcName(c, g.main) : null, g.layout !== 'screenOnly' && (g.cam > 0 || g.main != null) ? srcName(c, g.cam || 0) : null, ...(g.windows || []).map(w => srcName(c, w.src ?? null))].filter(Boolean);
  return LAYOUT[g.layout] + (l.length ? ' · ' + l.join(' + ') : '');
}
/** 지금 구간의 모습을 장면이나 화면 구성의 값으로 */
const lookOf = g => { const o = { layout: g.layout }; if (g.main != null && g.layout !== 'faceFull') o.main = g.main; if (g.cam > 0 && g.layout !== 'screenOnly') o.cam = g.cam; if (g.layout === 'pip') for (const k of ['place', 'scale', 'x', 'y']) if (g[k] != null) o[k] = g[k]; for (const k of ['fade', 'transition']) if (g[k] != null) o[k] = g[k]; if (g.windows?.length) o.windows = g.windows; return o; };
/** 바뀌는 모습: 이름은 도구의 transition과 같다. all은 아무것도 정하지 않은 것, smooth는 시간만 정한 것, 시간이 0이면 모습과 상관없이 끊긴다 */
const TURNS = { all: tx('전체 설정'), smooth: tx('부드럽게'), cross: tx('겹치기'), dip: tx('검게'), slide: tx('밀기'), cut: tx('끊어서') };
const turnOf = q => q.transition === 'cut' || q.fade === 0 ? 'cut' : q.transition || (q.fade > 0 ? 'smooth' : 'all');
/** 고른 모습의 값들(null은 지운다). base는 전체 설정의 시간이다. 그것이 0이면 모습을 골라도 끊기므로 시간을 함께 정한다 */
const turnTo = (v, q, base) => v === 'all' ? { fade: null, transition: null } : v === 'cut' ? { fade: q.fade || null, transition: 'cut' } : v === 'smooth' ? { fade: q.fade || base || .35, transition: null } : { fade: q.fade || (base > 0 ? null : .35), transition: v };
/** 바뀌는 모습의 단추와 시간. set은 고른 값들을, slide는 막대의 초를 받는다. 편집의 화면 구성과 촬영의 장면이 함께 쓴다 */
const turnEdit = (q, base, set, slide) => [chips(TURNS, turnOf(q), v => set(turnTo(v, q, base))), ['all', 'cut'].includes(turnOf(q)) ? null : slider(tx('걸리는 시간'), q.fade ?? base, .05, 2, .05, slide, v => v.toFixed(2) + tx('초'))];
/** 넣을 구간: 표시한 구간이 있으면 거기, 아니면 재생 위치부터(끝은 앱이 정한다: 다음 구성이나 그 영상의 끝) */
const sceneSpan = here => { const m = !here && marked(); return m ? { start: m[0], end: m[1] } : { start: now }; };
/** n번째 장면을 넣는다. 숫자 글쇠는 늘 재생 위치부터 넣고, 재생은 멈추지 않는다. */
function applyScene(i, here) { const s = scenes()[i]; if (s && st.outputDuration) run('apply_scene', { id: s.id, ...sceneSpan(here) }, true); }
function saveScene() {
  const g = segAt(now); if (!g) return;
  askText(tx('장면의 이름'), segLabel(g), name => { if (name) run('save_scene', { name, ...lookOf(g) }, true); });
}
function sceneMenu(e, s, i) {
  e.stopPropagation(); e.preventDefault();
  const g = segAt(now), n = scenes().length;
  menu(e.clientX, e.clientY, [[tx('이름 바꾸기…'), () => askText(tx('장면의 이름'), s.name, name => { if (name) run('save_scene', { id: s.id, name }, true); })],
    [tx('지금 화면으로 바꾸기'), () => run('save_scene', { id: s.id, ...lookOf(g), clear: ['main', 'cam', 'place', 'scale', 'position', 'fade', 'transition', 'windows'].filter(k => (k === 'position' ? lookOf(g).x : lookOf(g)[k]) == null) }, true), !g],
    '-', [tx('앞으로 옮기기'), () => run('save_scene', { id: s.id, number: i }, true), !i], [tx('뒤로 옮기기'), () => run('save_scene', { id: s.id, number: i + 2 }, true), i === n - 1], '-', [tx('장면 지우기'), () => run('remove_scene', { id: s.id }, true)]]);
}

// ── 소스의 작은 그림. 재생 위치의 모습을 보여 주되, 멈춰 있을 때와 재생 중 2초마다만 새로 읽는다.
const srcPics = new Map(), srcWait = new Set();
function srcPic(img, path, t) {
  const key = path + '|' + (Math.round(t * 2) / 2).toFixed(1), got = srcPics.get(key);
  if (got) { if (img.src !== got) img.src = got; return; }
  img.want = key;
  if (srcWait.has(key)) return;
  srcWait.add(key);
  invoke('source_thumb', { path, at: Math.max(0, Math.round(t * 2) / 2) }).then(d => { if (srcPics.size > 240) srcPics.clear(); srcPics.set(key, d); for (const i of document.querySelectorAll('#sources img')) if (i.want === key) i.src = d; }).catch(() => {}).finally(() => srcWait.delete(key));
}
/** 재생 위치의 영상이 가진 소스들: 영상 자신과, 붙여 둔 것들 */
const sourcesAt = c => !c || c.blank || !c.cameras.length ? [] : [{ number: null, path: c.path, offset: 0, screen: true }, ...c.cameras];
/** 이 시각에서 소스를 바꿀 구간: 표시한 구간, 아니면 그 시각 앞뒤로 모습이 같은 데까지(그 영상 안에서). 화면 구성을 골랐으면 그 안으로 줄인다. 그 위를 다른 장면이 덮은 곳은 모습이 달라서 빠진다. */
function srcSpan(t = now) {
  const m = marked(), c = clipAt(t), l = st.segments; if (m) return { start: m[0], end: m[1] };
  let a = c ? l.findIndex(s => t < s.end) : -1, b = a; if (a < 0 || l[a].start >= c.end) return null;
  const key = JSON.stringify(lookOf(l[a])), same = s => s && s.start < c.end && s.end > c.start && JSON.stringify(lookOf(s)) === key;
  while (same(l[a - 1])) a--; while (same(l[b + 1])) b++;
  const s = { start: l[a - 1]?.start >= c.start ? l[a].start : c.start, end: l[b + 1]?.start < c.end ? l[b].end : c.end }, q = item();
  return q?.kind === 'layout' && inUse(q) && t >= q.start && t < q.end ? { start: Math.max(s.start, q.start), end: Math.min(s.end, q.end) } : s;
}
/** 소스 하나를 가득·작은 창·숨김으로. 고른 화면 구성이 새것으로 바뀌면 그것을 이어서 고른다 */
async function setShow(n, show, s = srcSpan(), more = {}) {
  if (!s) return;
  const was = item()?.kind === 'layout';
  if (await run('set_source', { ...s, src: n, show, ...more }, true) && was) { await refresh(); if (!item()) { const q = layoutAt((s.start + s.end) / 2); if (q) select({ item: q.id }); } }
}
/** 소스마다 세 가지를 고르는 줄들. 오른쪽 패널과 촬영의 장면이 함께 쓴다 */
const srcList = (l, show, set) => el('div', { className: 'srclist' }, l.map(m => el('div', { className: 'srcshow' }, icon(srcIcon(m), 13), el('span', { textContent: m.name, title: m.name }), chips(SHOW, show(m.number ?? null), v => set(m.number ?? null, v)))));
const srcIcon = m => m.number === 0 ? 'face' : m.number == null || m.screen ? 'pc' : 'camera';
const named = c => sourcesAt(c).map(m => ({ ...m, name: srcName(c, m.number) }));
/** 재생 위치(고른 구간이 있으면 그 구간)의 소스들 */
function srcSection(q) {
  // 고른 구간이 지금 자리에서 보이지 않으면(다른 장면이 덮었으면) 그것이 보이는 첫 자리를 본다
  const mine = t => layoutAt(t) === q, t = !q || mine(now) ? now : st.segments.filter(s => s.start < q.end && s.end > q.start).map(s => (Math.max(s.start, q.start) + Math.min(s.end, q.end)) / 2).find(mine) ?? q.start + .001;
  const c = clipAt(t), g = segAt(t), l = named(c), s = srcSpan(t);
  return l.length && g && s ? section(tx('소스'), srcList(l, n => showOf(g, n), (n, v) => setShow(n, v, s)), hint(tx`${mmss(s.start)} ~ ${mmss(s.end)}에 적용됩니다. 화면을 채우는 소스는 늘 하나입니다.`)) : null;
}
/** 소스 줄이나 소스 그림에서 여는 작은 목록 */
function srcMenu(x, y, n, t) {
  const g = segAt(t), s = srcSpan(t); if (!g || !s) return;
  const on = showOf(g, n), when = `${mmss(s.start)} ~ ${mmss(s.end)}`;
  menu(x, y, Object.entries(SHOW).map(([k, v]) => [(k === on ? '✓ ' : '') + v, () => setShow(n, k, s), false, when]));
}
/** 촬영 중에 바꾼 장면들 가운데 아직 고르지 않은 것 */
const liveWait = () => proj().proposals.filter(q => q.kind === 'layout' && q.origin === 'live' && q.status === 'pending');
const takeLive = cls => { const l = liveWait(); return l.length ? Object.assign(btn(tx`촬영 중에 바꾼 장면 ${l.length}개 적용`, () => run('review_proposals', { action: 'accept', ids: l.map(q => q.id) }, true), cls), { title: tx('찍으면서 장면을 바꾼 시각마다 그 장면을 넣습니다. 되돌릴 수 있습니다') }) : null; };
/** 소스를 누르면 여기부터 화면 가득, ⌥(Alt)와 함께 누르면 지금 화면 위의 작은 창으로 */
const showSource = (m, small) => run('set_source', { ...sceneSpan(), src: m.number ?? null, show: small ? 'window' : 'full' }, true);
/** 장면 단추 하나: 번호, 이름, 더 보기(more가 있을 때). 편집의 장면 띠와 촬영 화면이 함께 쓴다 */
function sceneBtn(s, i, on, title, pick, more) {
  const b = el('button', { className: 'scene' + (on ? ' on' : ''), title, onclick: pick, oncontextmenu: more }, el('b', { textContent: i < 9 ? i + 1 : '·' }), el('span', { textContent: s.name }), more ? el('i', { textContent: '⋯', title: tx('이름 바꾸기 · 옮기기 · 지우기'), onclick: more }) : null);
  b.setAttribute('aria-pressed', !!on); return b;
}
let sceneKey = '', srcAt = 0;
function drawScenes() {
  const bar = $('scenebar'); if (!bar || !st.open) return;
  const c = clipAt(now), g = segAt(now), l = scenes(), srcs = sourcesAt(c), on = sceneOf(g), m = marked();
  const was = bar.hidden;
  bar.hidden = !l.length && !st.clips?.some(c => c.cameras.length);
  if (was !== bar.hidden) place();   // 띠가 생기거나 사라지면 미리보기의 자리도 바뀐다
  if (bar.hidden) { sceneKey = ''; return; }
  const key = JSON.stringify([l, on?.id, srcs.map(s => [s.number, s.path, s.label, s.screen]), g && lookOf(g), m, liveWait().length]);
  if (key !== sceneKey) {
    sceneKey = key; calm(drawRight);   // 오른쪽 패널의 소스 목록도 재생 위치를 따른다
    const tip = m ? tx('표시한 구간에 넣습니다') : tx('재생 위치부터 넣습니다'), alt = MAC ? '⌥' : 'Alt';
    swap(bar, ...[takeLive('main livebtn')].filter(Boolean), el('div', { id: 'scenes' }, l.map((s, i) => sceneBtn(s, i, s === on, i < 9 ? `${s.name} (${keyName('scene' + (i + 1)) || i + 1}) · ${tip}` : `${s.name} · ${tip}`, () => applyScene(i), e => sceneMenu(e, s, i))),
        tool('plus', tx('지금 화면을 장면으로 저장'), saveScene, { size: 14, off: !g }), !l.length && srcs.length ? btn(tx('기본 장면 만들기'), () => run('default_scenes', {}, true)) : null),
      el('div', { id: 'sources' }, srcs.map(s => { const name = srcName(c, s.number), b = el('button', { className: 'src' + (g ? { full: ' on', window: ' in', hidden: '' }[showOf(g, s.number)] : ''), title: tx`${name} · 누르면 화면 가득, ${alt}와 함께 누르면 작은 화면으로`, onclick: e => showSource(s, e.altKey), oncontextmenu: e => { e.preventDefault(); srcMenu(e.clientX, e.clientY, s.number, now); } }, el('img', { alt: '', draggable: false }), el('small', { textContent: name })); b.of = s; b.setAttribute('aria-label', name); return b; })));
    srcAt = 0;
  }
  if (!c || playing && performance.now() - srcAt < 2000) return;
  srcAt = performance.now();
  for (const b of bar.querySelectorAll('.src')) srcPic(b.firstChild, b.of.path, c.fileStart + now - c.start + (b.of.offset || 0));
}
/** 재생 중에 구간이 바뀌면 띠를 다시 그리고, 작은 그림은 가끔만 새로 읽는다. */
function sceneTick() { drawScenes(); }

/** 작은 창 하나의 자리와 크기 */
const bareWin = w => Object.fromEntries(Object.entries(w).filter(([k, v]) => v != null && !(k === 'src' && v === null)));
const winEdit = (name, w, set) => [line(name, el('select', { title: tx('자리'), onchange: e => e.target.value && set({ place: e.target.value, x: null, y: null }) }, w.x != null || w.y != null ? el('option', { value: '', textContent: tx('끌어 놓은 자리'), selected: true }) : null, Object.entries(PLACES).map(([k, v]) => el('option', { value: k, textContent: v, selected: w.x == null && w.y == null && k === w.place })))), slider(tx('크기'), w.scale ?? conf().pipScale ?? .36, .1, .9, .01, v => set({ scale: v }))];
/** 고른 화면 구성 구간의 속성: 구성, 화면을 채울 소스와 작은 화면, 그 자리와 크기, 바뀌는 모습 */
function layoutProps(q, up) {
  const c = st.clips.find(c => q.start < c.end && q.end > c.start && !c.blank && c.cameras.length), cams = c?.cameras || [], lay = q.layout || conf().defaultLayout, out = [];
  const wins = windowsAt({ ...q, layout: lay, cam: q.cam ?? cams[0]?.number }), more = wins.filter((w, i) => i || lay !== 'pip');
  if (inUse(q)) out.push(srcSection(q));
  out.push(section(tx('화면 구성'), chips(LAYOUT, lay, l => up({ layout: l, clear: ['windows'] })),
    cams.length ? btn(tx('이 모습을 장면으로 저장…'), () => askText(tx('장면의 이름'), segLabel({ ...q, layout: lay, start: Math.max(q.start, c.start) }), name => { if (name) run('save_scene', { name, ...lookOf({ ...q, layout: lay }) }, true); })) : null));
  if (lay === 'pip') {
    const own = q.place != null || q.scale != null || q.x != null || q.y != null;
    const spot = el('div', { className: 'spots' }, ['topLeft', 'top', 'topRight', null, 'center', null, 'bottomLeft', 'bottom', 'bottomRight'].map(k => { if (!k) return el('i'); const b = el('button', { title: PLACES[k], className: q.x == null && q.y == null && k === q.place ? 'on' : '', onclick: () => up({ place: k }) }); b.setAttribute('aria-label', PLACES[k]); return b; }));
    out.push(section(tx('작은 화면의 자리와 크기'), spot, slider(tx('크기'), q.scale ?? conf().pipScale, .1, .9, .01, v => up({ scale: v })), own ? btn(tx('전체 설정대로'), () => up({ clear: ['place', 'scale', 'position'] })) : null, hint(own ? tx('이 구간에만 적용됩니다. 미리보기에서 작은 화면을 끌어도 이 구간만 바뀝니다.') : tx('정하지 않으면 프로젝트의 얼굴 설정을 따릅니다. 이 구간을 고른 채 미리보기에서 작은 화면을 끌면 이 구간만 바뀝니다.'))));
  }
  if (more.length) out.push(section(tx('더 띄운 작은 창'), ...more.flatMap(w => winEdit(srcName(c, w.src), w, o => up({ windows: more.map(x => bareWin(x === w ? { ...x, ...o } : x)) })))));
  out.push(section(tx('이 구간으로 바뀔 때'), ...turnEdit(q, conf().layoutTransition, o => { const k = Object.keys(o); up({ ...Object.fromEntries(k.filter(k => o[k] != null).map(k => [k, o[k]])), clear: k.filter(k => o[k] == null) }); }, v => up({ fade: v })), hint(tx('소스가 바뀌는 곳은 겹치며 넘어가고, 자리와 크기만 바뀌는 곳은 부드럽게 움직입니다. 겹치기·검게·밀기를 고르면 언제나 그 모습으로 넘어갑니다. 시간은 이웃한 두 구간 중 짧은 쪽의 절반까지이고, 영상을 자른 바로 뒤에서는 넘어가지 않습니다.'))));
  return out;
}
