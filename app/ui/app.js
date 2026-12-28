'use strict';
// 모든 화면이 함께 쓰는 것: 앱과 주고받기, 지금 상태, 고른 것, 작은 부품.
const { listen } = window.__TAURI__.event;
/** 앱이 만든 글이 들어 있는 답. 화면의 말로 옮겨서 받는다 */
const WORDY = new Set(['make_options', 'voice_options', 'ai_view', 'ai_check', 'remote_view', 'youtube_view', 'insta_view', 'maker_ping', 'make_cost', 'look']);
const invoke = (n, a) => window.__TAURI__.core.invoke(n, a).then(r => FOREIGN && WORDY.has(n) ? inside(r) : r, e => { throw FOREIGN ? told(String(e)) : e; });
const $ = id => document.getElementById(id);
const el = (tag, props = {}, ...kids) => { const e = Object.assign(document.createElement(tag), props); e.append(...kids.flat().filter(k => k != null && k !== false)); return e; };
const mmss = (t, n = 1) => { const u = 10 ** n; t = Math.round(Math.max(0, t || 0) * u) / u; return `${Math.floor(t / 60)}:${(t % 60).toFixed(n).padStart(n ? 3 + n : 2, '0')}`; };
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const base = p => (p || '').split(/[\\/]/).pop();
/** 앱이 만든 파일은 이름 끝에 번호가 있다. 보여 줄 때는 종류와 내용만 적는다: 배경 음악_밝은_1a2b3c4d.wav → 배경 음악 · 밝은 */
const MADE = { Motion: '모션 그래픽', Image: '이미지', Video: '영상', Voice: '음성', SFX: '효과음', Music: '배경 음악' };
const called = p => { const m = /^(모션 그래픽|이미지|영상|음성|효과음|배경 음악|Motion|Image|Video|Voice|SFX|Music)_(.*)_[0-9a-f]{8}\.\w+$/.exec(base(p)); return m ? [told(MADE[m[1]] || m[1]), m[2].replace(/-/g, ' ')].filter(Boolean).join(' · ') : base(p); };
const MAC = navigator.platform.startsWith('Mac'), CMD = MAC ? '⌘' : 'Ctrl+', SHIFT = MAC ? '⇧' : 'Shift+', VAULT = MAC ? tx('이 맥의 키체인') : tx('이 컴퓨터의 자격 증명 관리자');

const KIND = { sync: tx('싱크'), cut: tx('자르기'), layout: tx('화면 구성'), caption: tx('자막'), text: tx('제목'), effect: tx('효과'), image: tx('이미지'), sound: tx('소리'), speed: tx('속도') };
const LAYOUT = { pip: tx('화면+얼굴'), screenOnly: tx('화면만'), faceFull: tx('얼굴 크게') };
/** 카메라를 고르는 단추들. 이름을 붙이지 않은 카메라는 번호로 부른다(0번인 얼굴 영상이 카메라 1) */
const camName = m => m.name || tx`카메라 ${m.number + 1}`, camChips = (cams, now, f) => chips(Object.fromEntries(cams.map(m => [m.number, camName(m)])), String(now ?? cams[0].number), n => f(+n));
const EFFECT = { zoom: tx('확대'), mono: tx('흑백'), vivid: tx('선명하게'), warm: tx('따뜻하게'), blur: tx('흐리게') };
const STYLES = { box: tx('상자'), plain: tx('그림자'), outline: tx('외곽선'), color: tx('색 글자'), bar: tx('밝은 상자'), neon: tx('네온'), karaoke: tx('따라 칠하기'), word: tx('말하는 단어'), pop: tx('한 단어씩') };
const COLORS = { yellow: [tx('노랑'), '#ffdb1a'], teal: [tx('청록'), '#21ccd6'], pink: [tx('분홍'), '#ff5c9e'], green: [tx('초록'), '#61f26b'], orange: [tx('주황'), '#ff8f1f'], white: [tx('흰색'), '#ffffff'] };
const PLACES = { topLeft: tx('왼쪽 위'), top: tx('위'), topRight: tx('오른쪽 위'), center: tx('가운데'), bottomLeft: tx('왼쪽 아래'), bottom: tx('아래'), bottomRight: tx('오른쪽 아래') };
const BLANKS = { '#101014': tx('검정'), '#FFFFFF': tx('흰색'), '#14213D': tx('남색'), '#0B3D3A': tx('청록'), '#3A1430': tx('자주') };
const SHAPES = { wide: tx('가로'), square: tx('정사각'), tall: tx('세로') };

const ICONS = {
  speed: 'M4 18a9 9 0 1116 0M12 15l4-6M12 15h.01M4 18h2M18 18h2', rank: 'M3 21V12h6v9M9 21V5h6v16M15 21v-6h6v6M2 21h20', grip: 'M9 6h.01M15 6h.01M9 12h.01M15 12h.01M9 18h.01M15 18h.01', mute: 'M4 9v6h4l5 4V5L8 9zM17 9l5 6M22 9l-5 6',
  undo: 'M4 9h10a6 6 0 010 12H8M4 9l5-5M4 9l5 5', redo: 'M20 9H10a6 6 0 000 12h6M20 9l-5-5M20 9l-5 5', play: 'M8.5 5.5v13L19 12z', pause: 'M7 4v16M17 4v16', back: 'M12 6l-6 6 6 6M19 6l-6 6 6 6', fwd: 'M12 6l6 6-6 6M5 6l6 6-6 6',
  media: 'M4 5h16v14H4zM4 9h16M4 15h16M9 5v4M15 5v4M9 15v4M15 15v4', asset: 'M12 3l9 5-9 5-9-5zM3 13l9 5 9-5', text: 'M5 6V4h14v2M12 4v16M9 20h6', caption: 'M3 5h18v14H3zM7 14h5M15 14h2M7 10h3', effect: 'M12 3l2.4 6.6L21 12l-6.6 2.4L12 21l-2.4-6.6L3 12l6.6-2.4z', trans: 'M3 6l8 6-8 6zM21 6l-8 6 8 6z',
  audio: 'M9 18V6l11-2v12M9 18a3 3 0 11-6 0 3 3 0 016 0zM20 16a3 3 0 11-6 0 3 3 0 016 0z', script: 'M5 3h14v18H5zM9 8h6M9 12h6M9 16h4', make: 'M4 20L15 9M13 4l1 3 3 1-3 1-1 3-1-3-3-1 3-1zM19 12l.7 1.8 1.8.7-1.8.7L19 17l-.7-1.8-1.8-.7 1.8-.7z', fix: 'M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4', ai: 'M4 5h16v11H11l-5 4v-4H4zM9 10h.01M12 10h.01M15 10h.01',
  image: 'M3 5h18v14H3zM3 16l5-5 4 4 3-3 6 5M15.5 9h.01', face: 'M12 11a4 4 0 100-8 4 4 0 000 8zM4 21c0-4 3.5-7 8-7s8 3 8 7', camera: 'M3 7h12v10H3zM15 11l6-3v8l-6-3M7 10.5h.01', clip: 'M3 5h18v14H3zM8 5v14M16 5v14M3 12h5M16 12h5', mic: 'M12 3a3 3 0 013 3v5a3 3 0 01-6 0V6a3 3 0 013-3zM5 11a7 7 0 0014 0M12 18v3', pc: 'M3 4h18v12H3zM8 20h8M12 16v4', sound: 'M4 9v6h4l5 4V5L8 9zM17 9a4 4 0 010 6', music: 'M9 18V5l10-2v13M9 18a2.5 2.5 0 11-5 0 2.5 2.5 0 015 0zM19 16a2.5 2.5 0 11-5 0 2.5 2.5 0 015 0z',
  split: 'M12 3v18M8 8L4 12l4 4M16 8l4 4-4 4', cut: 'M6 9a3 3 0 100-6 3 3 0 000 6zM6 21a3 3 0 100-6 3 3 0 000 6zM8.5 7.5L20 18M8.5 16.5L20 6', copy: 'M9 9h11v11H9zM5 15H4V4h11v1', paste: 'M8 4h8v3H8zM8 5H5v16h14V5h-3', dup: 'M4 4h11v11H4zM9 18v2h11V9h-2', trash: 'M4 7h16M9 7V4h6v3M6 7l1 14h10l1-14M10 11v6M14 11v6', all: 'M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4M8 12h8', markin: 'M8 4H5v16h3M20 12H10M13 9l-3 3 3 3', markout: 'M16 4h3v16h-3M4 12h10M11 9l3 3-3 3', close: 'M6 6l12 12M18 6L6 18', plus: 'M12 5v14M5 12h14', minus: 'M5 12h14', here: 'M12 4v11M7 10l5 5 5-5M5 20h14', gear: 'M12 15a3 3 0 100-6 3 3 0 000 6zM12 2v4M12 18v4M4.9 4.9l2.8 2.8M16.3 16.3l2.8 2.8M2 12h4M18 12h4M4.9 19.1l2.8-2.8M16.3 7.7l2.8-2.8', home: 'M4 11l8-7 8 7v9H4zM10 20v-6h4v6', folder: 'M4 19V5h6l2 3h8v11z', out: 'M12 15V4M8 8l4-4 4 4M4 15v5h16v-5', mute: 'M4 9v6h4l5 4V5L8 9zM17 10l4 4M21 10l-4 4', dots: 'M5 12h.01M12 12h.01M19 12h.01', check: 'M5 12l5 5 9-10', up: 'M12 19V5M6 11l6-6 6 6', down: 'M12 5v14M6 13l6 6 6-6',
};
function icon(name, size = 16) {
  const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg'), p = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  for (const [k, v] of Object.entries({ viewBox: '0 0 24 24', width: size, height: size, fill: name === 'play' ? 'currentColor' : 'none', stroke: 'currentColor', 'stroke-width': 1.8, 'stroke-linecap': 'round', 'stroke-linejoin': 'round', 'aria-hidden': 'true' })) s.setAttribute(k, v);
  p.setAttribute('d', ICONS[name] || ''); s.append(p); return s;
}
/** 그림 단추 */
const tool = (name, title, onclick, o = {}) => { const b = el('button', { className: 'ico ' + (o.cls || ''), title, onclick, disabled: !!o.off }, icon(name, o.size || 16), o.label ? el('span', { textContent: o.label }) : null); b.setAttribute('aria-label', title); return b; };
const btn = (text, onclick, cls = '', off = false) => el('button', { textContent: text, onclick, className: cls, disabled: off });
/** 하나만 고르는 단추 묶음 */
const chips = (o, now, f) => el('div', { className: 'chips' }, Object.entries(o).map(([k, v]) => { const b = btn(v, () => f(k), k === now ? 'on' : ''); b.setAttribute('aria-pressed', k === now); return b; }));
const row = (label, ...kids) => el('label', { className: 'set' }, el('span', { textContent: label }), ...kids);
const line = (label, ...kids) => el('div', { className: 'set' }, el('span', { textContent: label }), ...kids);
/** 끄는 동안 값을 보여 주고, 앱에는 차례로 마지막 값만 보낸다 */
function slider(label, v, lo, hi, step, f, show = x => Math.round(x * 100) + '%') {
  const n = el('small', { textContent: show(v) }), send = pump(f);
  const i = el('input', { type: 'range', min: lo, max: hi, step, value: v, oninput: () => { n.textContent = show(+i.value); send(+i.value); } });
  i.setAttribute('aria-label', label);
  return row(label, i, n);
}
const toggleBox = (label, v, f) => row(label, el('input', { type: 'checkbox', className: 'switch', checked: v, onchange: e => f(e.target.checked) }));
const hint = t => el('p', { className: 'hint', textContent: t });
/** 이 운영체제의 엔진이 아직 못 하는 것인지 ('matte' = 배경 지우기) */
const lacks = k => (st.lacks || []).includes(k);
const section = (title, ...kids) => el('div', { className: 'sec' }, title ? el('h3', { textContent: title }) : null, ...kids);
/** 상자의 내용을 새로 그린다. Tab으로 옮겨 다니던 자리는 그대로 둔다 */
function swap(box, ...kids) {
  const all = () => [...box.querySelectorAll('button,input,select,textarea')], i = hand ? -1 : all().indexOf(document.activeElement);
  box.replaceChildren(...kids.filter(k => k != null && k !== false)); if (i >= 0) all()[i]?.focus();   // 빈 값은 건너뛴다(그대로 넣으면 'null'이라는 글자가 찍힌다)
}
/** 여러 번 불러도 한 번에 하나씩, 밀린 것은 마지막 것만 보낸다 */
function pump(f) { let busy = false, next; return async v => { next = { v }; if (busy) return; busy = true; while (next) { const n = next; next = null; try { await f(n.v); } catch (e) { toast(String(e)); } } busy = false; }; }

// 누르고 있는 동안(held)에는 화면을 새로 그리지 않는다. 그 단추가 사라져서 눌리지 않기 때문이다. 손을 뗀 다음에 그린다.
// hand: 지금 초점이 마우스로 온 것인지(Tab으로 옮겼으면 false)
let held = false, hand = false;
const later = new Set(), calm = f => held || later.size ? later.add(f) : f();
const letGo = () => { held = false; setTimeout(() => { if (held) return; const l = [...later]; later.clear(); l.forEach(f => f()); }, 0); };
addEventListener('pointerdown', () => { held = hand = true; }, true);
addEventListener('pointerup', letGo, true); addEventListener('pointercancel', letGo, true); addEventListener('blur', letGo);
addEventListener('pointermove', e => { if (held && !e.buttons) letGo(); }, true);   // 고르는 목록이 뜨면 맥은 손을 뗀 것을 알려 주지 않는다
addEventListener('keydown', e => { if (e.key === 'Tab') hand = false; }, true);

// 화면에서 난 오류는 앱의 기록에 남긴다.
const report = t => invoke('note', { text: String(t).slice(0, 600) }).catch(() => {});
addEventListener('error', e => report(`${e.message} (${(e.filename || '').split('/').pop()}:${e.lineno})`));
addEventListener('unhandledrejection', e => report('약속: ' + (e.reason?.stack || e.reason)));
let toastTimer, kept = '';
/** 아래에 잠깐 뜨는 글. 할 일을 함께 주면 단추를 붙이고 조금 더 오래 보인다. 긴 글은 다 읽을 만큼 보인다.
 *  keep: 앱이 알리는 일(저장하지 못했다, 다른 편집을 이어 열었다). 바로 뒤에 뜨는 결과가 지우지 못하게 그 위에 남겨 둔다. */
function toast(t, label, act, keep) { if (!t) return; t = told(String(t)); const box = $('toast'), shut = () => { box.hidden = true; kept = ''; }, all = kept.includes(t) ? kept : kept ? kept + '\n' + t : t; if (keep) kept = all; box.replaceChildren(el('span', { textContent: all }), ...(label ? [btn(label, () => { shut(); act(); })] : [])); box.hidden = false; clearTimeout(toastTimer); toastTimer = setTimeout(shut, Math.max(label ? 12000 : 5000, all.length * 90)); }
async function run(name, args = {}, quiet = false) { try { const r = await invoke('tool', { name, args }); if (!quiet) toast(r.replace(/ ?\(id \w+\)/g, '')); return r; } catch (e) { toast(String(e)); return null; } }
const idOf = r => r?.match(/id (\w+)/)?.[1];
/** 파일이나 폴더를 Finder(탐색기)에서 보여 준다 */
const reveal = path => invoke('reveal', { path }).catch(e => toast(String(e)));

// ── 상태 ──
/** 설정에서 정한 버릇. 바꾸면 화면의 글쇠 표시도 따라 바뀐다 */
let prefs = { keys: {}, jump: 1, length: 3, minutes: 5 };
const loadPrefs = async () => { try { prefs = await invoke('habits'); } catch (e) { toast(String(e)); } return prefs; };
let st = { open: false }, now = 0, playing = false, mark = [null, null], pick = null, tab = 'media';
/** 고른 것: { item } 레이어·제안, { clip } 영상, { lane } 줄 전체. 하나만 고른다. */
let sel = {};
const proj = () => st.project, conf = () => st.project?.settings || {}, item = () => proj()?.proposals.find(p => p.id === sel.item), clip = () => st.clips?.find(c => c.id === sel.clip);
const marked = () => mark[0] != null && mark[1] != null && Math.abs(mark[1] - mark[0]) > 0.05 ? [Math.min(...mark), Math.max(...mark)] : null;
/** 새 레이어를 놓을 구간: 표시한 구간, 없으면 재생 위치부터 정해 둔 길이(처음에는 3초) */
const span = (len = prefs.length) => { const m = marked(); return m ? { start: m[0], end: m[1] } : { start: now, end: now + len }; };
const setConf = (k, v) => run('update_settings', { [k]: v }, true);
/** 시작 화면으로 간다. 저장하지 못한 편집이 있으면 앱이 닫지 않고 까닭을 준다. 그때 버릴지는 사람이 정한다. */
const goHome = () => invoke('tool', { name: 'close_project', args: {} }).catch(e => confirmBox(tx('저장하지 못한 편집이 있습니다'), tx`${e}. 버리고 나가면 마지막으로 저장한 뒤에 고친 것이 사라집니다.`, tx('버리고 나가기'), () => run('close_project', { discard: true }, true)));
const exportNow = () => run('export', {}, true).then(r => r && toast(tx('내보내기를 시작했습니다. 끝나면 알려 드립니다.')));

function select(s, quiet) {
  sel = s || {}; if (sel.item || sel.clip || sel.lane) pick = null;
  tell(); if (!quiet) { drawRight(); tl(); drawTools(); paintWords(); if (st.open) drawLeft(); }
}
/** 지금 고른 것을 AI에게도 알린다 */
let lastPicked = '';
function tell() {
  const m = marked(), o = {}, c = clip(), q = item();
  if (q) o[tx('고른 항목')] = { id: q.id, 종류: KIND[q.kind], 시작: q.start, 끝: q.end, 글자: q.text };
  if (c) o[tx('고른 영상')] = { id: c.id, 차례: c.index, 시작: c.start, 끝: c.end };
  if (sel.lane) o[tx('고른 줄')] = laneOf(sel.lane)?.name;
  if (m) o[tx('표시한 구간')] = m;
  if (pick) o[tx('고른 대본 번호')] = [Math.min(...pick), Math.max(...pick)];
  const what = Object.keys(o).length ? o : null, s = JSON.stringify(what);
  if (s !== lastPicked) { lastPicked = s; invoke('picked', { what }); }
}
function setMark(a, b) { mark = [a, b]; tell(); drawTools(); tl(); drawLayouts(); if (tab === 'post' && st.open) drawLeft(); }

// sought: 상태를 읽는 사이에 다른 곳(AI, 메신저)이 옮긴 재생 위치
let reading = null, again = false, lastPath = null, sought = null;
const sameWord = t => t && `${t.word} ${t.text} ${(t.end - t.start).toFixed(2)}`;
/** 상태를 다시 읽고 그린다. 읽는 중에 또 부르면 한 번 더 읽고, 부른 곳들은 모두 그 끝을 기다린다. */
function refresh() {
  if (reading) { again = true; return reading; }
  sought = null;
  return reading = (async () => { try { do {
    again = false; const s = await invoke('view');
    if (pick?.some(i => sameWord(st.tokens?.[i]) !== sameWord(s.tokens?.[i]))) pick = null;   // 고른 단어는 번호로만 안다. 앞에 무엇이 들어와 번호가 밀렸으면 엉뚱한 말을 지우지 않게 푼다
    st = s;
  } while (again); } finally { reading = null; } settle(); })();
}
function settle() {
  const path = proj()?.screenPath ?? null;
  if (path !== lastPath) { lastPath = path; sel = {}; mark = [null, null]; pick = null; now = sought ?? st.playhead ?? 0; wordKey = null; mediaKey = ''; thumbs.clear(); if (!path) loadHome(); else if (tab === 'media' && !st.hasWords) tab = 'media'; }
  if (sel.item && !item()) sel = {};
  if (sel.clip && !clip()) sel = {};
  if (st.open && now > proj().duration) seek(proj().duration);   // 짧아졌으면 재생 위치와 표시한 구간도 끝 안으로 들인다
  if (st.open && mark.some(x => x > proj().duration + .01)) mark = [null, null];
  tell();
  if (!jobs.length && st.jobs?.length) jobs = st.jobs;
  if (st.open) tl();
  calm(draw);
}
function draw() {
  $('editor').hidden = $('bottom').hidden = !st.open || !!cap; $('home').hidden = st.open || !!cap; $('capture').hidden = !cap;
  document.body.classList.toggle('editing', st.open);
  drawTop(); drawAsks();
  if (st.open) { loadMedia(); drawLeft(); drawRight(); drawTools(); drawTransport(); place(); tl(); if (tab === 'asset') PANELS.asset.load?.(); }
  else place();
}
/** 내보내는 중에 단추에 적을 글. 촬영 뒤에 만들어 두는 영상이면 그 이름도 적는다 */
const outText = x => tx`내보내는 중 ${Math.round(x.progress * 100)}%` + (x.label ? ' · ' + x.label : '');
function drawTop() {
  const x = st.export || {}, going = x.progress != null;
  const title = st.open ? el('input', { type: 'text', id: 'title', value: st.name, title: tx('눌러서 이름 바꾸기'), of: proj().screenPath, oninput: (send => e => { if (e.target.of === proj()?.screenPath) send(e.target.value); })(pump(name => invoke('tool', { name: 'set_project', args: { name } }))), onblur: () => setTimeout(() => calm(drawTop), 0), onkeydown: e => { if (e.key === 'Enter' && !e.isComposing) e.target.blur(); } }) : el('b', { textContent: 'DuoCut' });
  if (document.activeElement?.id === 'title' && document.activeElement.of === proj()?.screenPath) {   // 이름을 고치는 중이면 그 칸은 두고 나머지만 고친다. 그 사이에 다른 편집이 열렸으면 새로 그린다
    $('busy').textContent = told(st.busy) || ''; $('export').disabled = going || !st.outputDuration;
    return void ($('export').textContent = going ? outText(x) : tx('내보내기'));
  }
  swap($('top'), ...[
    st.open && tool('home', withKey(tx('시작 화면으로'), 'home'), goHome), title, st.unsaved && Object.assign(btn(tx('저장 안 됨 · 다시 저장'), () => run('save_project'), 'bad'), { title: told(st.unsaved) }), el('span', { id: 'busy', textContent: told(st.busy) || '' }), el('span', { className: 'gap' }),
    st.open && tool('undo', withKey(tx('되돌리기'), 'undo'), () => run('undo', {}, true), { off: !st.canUndo }), st.open && tool('redo', withKey(tx('다시 하기'), 'redo'), () => run('redo', {}, true), { off: !st.canRedo }),
    btn(tx('설정'), () => settings()), st.open && btn(tx('자동 개선'), () => run('auto_improve'), '', !!st.busy),
    st.open && el('button', { id: 'export', className: 'main', disabled: going || !st.outputDuration, textContent: going ? outText(x) : tx('내보내기'), title: keyName('export'), onclick: exportNow })].filter(Boolean));
}

// ── 창: 영상이 웹 화면보다 위에 있어서, 창이 뜨면 미리보기를 잠깐 감춘다 ──
function modal(title, body, o = {}) {
  const born = performance.now(); let typed = false;
  const shut = () => { box.remove(); o.onclose?.(); place(); };
  // 옆을 누르면 닫는다. 막 뜬 창이 두 번째 누름에 닫히거나, 적던 것이 실수로 사라지지 않게 한다.
  const box = el('div', { className: 'modal', oninput: e => { typed ||= e.target.matches('textarea,input:not([type=checkbox],[type=range],[type=color])'); }, onpointerdown: e => { if (e.target === box && !o.stay && !typed && performance.now() - born > 400) shut(); } }, el('div', { className: 'sheet ' + (o.cls || '') }, el('header', {}, el('b', { textContent: title }), el('span', { className: 'gap' }), o.stay ? null : tool('close', tx('닫기'), shut)), body));
  box.shut = o.stay ? null : shut;
  box.firstChild.setAttribute('role', 'dialog'); box.firstChild.setAttribute('aria-label', title);
  $('modals').append(box); place();
  // 적을 칸이 있으면 바로 적게 한다. 설정처럼 긴 창은 창만 잡는다. 아래쪽 칸을 잡으면 화면이 거기까지 내려가 위의 안내가 가려진다.
  box.firstChild.tabIndex = -1; setTimeout(() => (box.querySelector('[autofocus]') || (o.cls !== 'big' && box.querySelector('input,textarea')) || box.firstChild).focus({ preventScroll: true }), 0);
  return { box, shut };
}
const confirmBox = (title, detail, yes, f) => { const m = modal(title, el('div', { className: 'pad' }, el('p', { textContent: detail }), el('div', { className: 'ends' }, btn(tx('취소'), () => m.shut()), btn(yes, () => { m.shut(); f(); }, 'bad')))); };
const askText = (title, value, f) => { const i = el('input', { type: 'text', value }), ok = () => { m.shut(); f(i.value.trim()); }; i.onkeydown = e => { if (e.key === 'Enter' && !e.isComposing) ok(); }; const m = modal(title, el('div', { className: 'pad' }, i, el('div', { className: 'ends' }, btn(tx('취소'), () => m.shut()), btn(tx('확인'), ok, 'main')))); setTimeout(() => i.select(), 0); };
/** 돈이 들거나 바깥으로 나가는 일의 허락. 글을 치다 누른 Enter로 허락되지 않게 단추에 초점을 두지 않고,
 *  앞 창을 누르던 손이 새 창까지 누르지 않게 단추를 잠깐 잠가 둔다 */
let asked = null;
function drawAsks() {
  const a = st.asks?.[0], n = st.asks?.length || 0;
  if (a?.id !== asked?.id) {
    asked?.m.box.remove(); asked = null;
    if (a) {
      const say = how => invoke('answer', { id: a.id, how }), all = btn('', () => say('none'));
      const act = [a.always && btn(tx('앱을 끌 때까지 허용'), () => say('always')), all, el('span', { className: 'gap' }), btn(tx('거절'), () => say('no')), btn(tx('이번만 허용'), () => say('once'), 'main')].filter(Boolean);
      act.forEach(b => b.disabled = true); setTimeout(() => act.forEach(b => b.disabled = false), 600);
      asked = { id: a.id, all, m: modal(told(a.title), el('div', { className: 'pad' }, el('pre', { textContent: told(a.detail) }), hint([told(a.covers), tx`${prefs.minutes}분 안에 답하지 않으면 거절한 것으로 봅니다.`].filter(Boolean).join('\n')), el('div', { className: 'ends' }, act)), { stay: true, cls: 'ask' }) };
    }
    place();
  }
  if (asked) { asked.all.hidden = n < 2; asked.all.textContent = tx`모두 거절 (${n}개)`; }
}
function menu(x, y, items) {
  document.querySelector('.menu')?.remove();
  const m = el('div', { className: 'menu', role: 'menu' }, items.filter(Boolean).map(i => i === '-' ? el('hr') : el('button', { onclick: () => { m.remove(); i[1](); }, disabled: !!i[2] }, el('span', { textContent: i[0] }), i[3] ? el('small', { textContent: i[3] }) : null)));
  document.body.append(m);
  let l = clamp(x, 4, innerWidth - m.offsetWidth - 4), t = clamp(y, 4, innerHeight - m.offsetHeight - 4);
  // 영상은 웹 화면보다 위에 그려진다. 메뉴가 그 밑에 깔리지 않게 옆으로 비킨다.
  const s = stageSeen();
  if (st.open && s.width && l < s.right && l + m.offsetWidth > s.left && t < s.bottom && t + m.offsetHeight > s.top) { if (s.left - m.offsetWidth - 4 >= 4) l = s.left - m.offsetWidth - 4; else if (s.bottom + 4 + m.offsetHeight <= innerHeight) t = s.bottom + 4; }
  m.style.left = l + 'px'; m.style.top = t + 'px';
  const shut = e => { if (!m.isConnected) return removeEventListener('pointerdown', shut, true); if (!m.contains(e.target)) { m.remove(); removeEventListener('pointerdown', shut, true); } };
  setTimeout(() => addEventListener('pointerdown', shut, true), 0);
}
const pickFiles = (title, kinds, many = false) => invoke('pick', { title, kinds, many }), pickFolder = title => invoke('pick_folder', { title });

// 작은 그림. 보일 때만 읽는다.
const thumbs = new Map(), seen = new IntersectionObserver(es => es.forEach(e => { if (e.isIntersecting) { seen.unobserve(e.target); e.target.load(); } }));
function thumb(path, cmd = 'thumb') {
  const i = el('img', { className: 'thumb', alt: '', draggable: false });
  const got = thumbs.get(path);
  if (got && cmd === 'thumb') i.src = got; else { i.load = () => invoke(cmd, { path }).then(d => { if (cmd === 'thumb') thumbs.set(path, d); i.src = d; }).catch(() => i.classList.add('none')); seen.observe(i); }
  return i;
}
