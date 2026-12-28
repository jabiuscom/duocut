'use strict';
// 촬영 화면: 화면·카메라·마이크를 골라 보면서 바로 녹화한다. 파일마다 따로 쓰고, 마치면 그 녹화가 편집으로 열린다.
// 장면은 찍으면서 숫자 글쇠로 바꾼다. 바꾼 시각만 적어 두었다가 편집의 화면 구성 제안이 된다(파일에는 아무것도 합치지 않는다).
// 사람만 쓴다. AI와 메신저에게 주는 도구에는 촬영이 없다.
/** 열려 있을 때만 값이 있다. setup: 고른 구성, live: 영상이 오는 것들, problems: 열지 못한 장치, rec: 찍는 중, plan: 소스의 번호와 기본 장면(앱이 정한다), scene: 지금 장면, pics: 소스마다 가장 새 장면 */
let cap = null;
const capBlank = s => ({ screens: s.screens.slice(0, 1).map(d => ({ id: d.id, fps: 30, cursor: true })), cameras: s.cameras.slice(0, 1).map(k => ({ id: k.id, name: '' })), mic: s.mics[0]?.id ?? null, system_audio: false, height: null, scenes: [], outputs: [] });
/** 저장된 구성에는 빈 목록이 적혀 있지 않다 */
const capFull = s => { s = JSON.parse(JSON.stringify(s)); for (const k of ['screens', 'cameras', 'scenes', 'outputs']) s[k] ||= []; return s; };
/** 찍으면서 쓸 장면들: 직접 짠 것, 없으면 기본 장면 */
const capScenes = c => c.setup.scenes.length ? c.setup.scenes : c.plan.scenes;
const capId = () => Math.random().toString(36).slice(2, 10).padEnd(8, '0');
async function openCapture() {
  if (cap || st.open) return;
  try {
    const r = await invoke('capture_sources');
    cap = { src: r.sources, setups: r.setups || [], setup: capFull(r.last || capBlank(r.sources)), picked: '', live: [], problems: [], rec: false, seq: {}, turn: 0, state: {}, busy: false, plan: { sources: [], scenes: [] }, scene: '', edit: '', pics: {}, due: {}, free: r.free };
  } catch (e) { return toast(String(e)); }
  draw(); capDraw(); capApply(); capFrames(cap); capWatch(cap);
}
/** 찍는 중에는 닫지 않는다. 먼저 마쳐야 파일이 온전하다 */
async function closeCapture() {
  if (!cap || cap.rec) return;
  cap = null; draw();
  await invoke('capture_close').catch(() => {});
  loadHome();
}
/** 고른 구성대로 장치를 다시 연다(장면만 바꿨으면 앱이 장치는 그대로 둔다). 그 사이에 또 바꿨으면 마지막 것만 남긴다 */
async function capApply() {
  const c = cap, turn = ++c.turn;
  try {
    const [r, plan] = await Promise.all([invoke('capture_open', { setup: c.setup }), invoke('capture_default_scenes', { setup: c.setup })]);
    if (cap !== c || turn !== c.turn) return;
    c.seq = {};   // 장치를 다시 열었으면 장면 번호가 처음부터다
    c.live = r.live; c.problems = r.problems; c.plan = plan;
    for (const id of Object.keys(c.pics)) if (!c.live.includes(id)) { c.pics[id].close(); delete c.pics[id]; }
    const all = capScenes(c);
    if (!all.some(x => x.id === c.scene)) c.scene = (all.find(x => x.layout === 'pip') || all[0])?.id || '';   // 앱(capture.rs의 first_scene)과 같은 규칙
    for (const o of c.setup.outputs) if (o.scene && !all.some(x => x.id === o.scene)) o.scene = null;   // 지운 장면을 쓰기로 했던 영상은 바꾼 대로 만든다
    if (c.scene) invoke('capture_scene', { id: c.scene }).catch(() => {});
  } catch (e) { if (cap === c) toast(String(e)); return; }
  capDraw();
}
const capSet = f => { f(cap.setup); cap.picked = ''; capDraw(); capApply(); };
/** 막대를 끄는 동안: 화면을 다시 그리지 않고 값만 보낸다 */
const capTouch = f => { f(cap.setup); cap.picked = ''; capProgram(); invoke('capture_open', { setup: cap.setup }).catch(() => {}); };
const capName = id => cap.src.cameras.find(k => k.id === id)?.name;
/** 장면을 고치기 전에: 기본 장면을 쓰고 있었으면 그것을 이 구성의 장면으로 적어 둔다(id는 그대로다) */
const capOwn = s => { if (!s.scenes.length) s.scenes = JSON.parse(JSON.stringify(cap.plan.scenes)); return s.scenes; };
const capSrc = n => cap.plan.sources.find(x => (x.number ?? null) === (n ?? null));
/** 장면을 바꾼다. 찍는 중이면 앱이 그 시각을 적는다. 여기 큰 그림은 바로 바뀐다(전환은 편집과 내보낸 영상에만 나온다) */
function capScene(i) {
  const c = cap, s = capScenes(c)[i]; if (!s) return;
  c.scene = s.id; if (!c.rec) c.edit = s.id;
  invoke('capture_scene', { id: s.id }).catch(e => toast(String(e)));
  if (c.rec) { capBar(); capProgram(); } else capDraw();
}
function capSceneMenu(e, s, i) {
  e.stopPropagation(); e.preventDefault();
  const c = cap, n = capScenes(c).length; if (c.rec) return;
  const move = d => capSet(x => { const l = capOwn(x), [k] = l.splice(i, 1); l.splice(i + d, 0, k); });
  menu(e.clientX, e.clientY, [[tx('이름 바꾸기…'), () => askText(tx('장면의 이름'), s.name, name => { if (name) capSet(x => capOwn(x)[i].name = name.trim().slice(0, 40)); })],
    '-', [tx('앞으로 옮기기'), () => move(-1), !i], [tx('뒤로 옮기기'), () => move(1), i === n - 1], '-', [tx('장면 지우기'), () => capSet(x => { capOwn(x).splice(i, 1); if (!x.scenes.length) x.scenes = []; })]]);
}
/** 장면에 작은 화면의 소스를 적지 않았으면 얼굴, 없으면 첫 소스다 */
const capLook = q => ({ ...q, cam: q.cam ?? (capSrc(0) ? 0 : 1) }), CAP_BASE = { pipScale: .36 };
const capWins = q => windowsAt(capLook(q), CAP_BASE).filter(w => capSrc(w.src));
/** 장면에서 소스 하나를 가득·작은 창·숨김으로. 앱(core의 Scene::with)과 같은 규칙이다: 채우는 것은 늘 하나고, 그것을 치우면 영상 자신이(영상 자신이면 첫 작은 창이) 대신 채운다 */
function capShow(x, n, show) {
  const full = fullOf(capLook(x)); let l = capWins(x);
  const next = show === 'full' ? n : full !== n ? full : n != null ? null : l[0]?.src ?? cap.plan.sources.find(m => m.number != null)?.number ?? null;
  l = l.filter(w => w.src !== next && (w.src !== n || show === 'window'));
  if (show === 'window' && !l.some(w => w.src === n)) { if (l.length >= 4) return toast(tx('작은 화면은 한 번에 4개까지 띄울 수 있습니다')); l.push({ src: n }); }
  capPut(x, next, windowsAt({ layout: 'screenOnly', main: next, windows: l }, CAP_BASE));
}
/** 채우는 소스와 작은 창들을 장면에 적는다. 카메라로 채우면 '얼굴 크게', 화면이면 main이고, 첫 작은 창은 예전부터 쓰던 자리(cam)에 적는다 */
function capPut(x, full, l) {
  for (const k of ['main', 'cam', 'place', 'scale', 'x', 'y', 'windows']) delete x[k];
  l = l.map(bareWin);
  if (full != null && !capSrc(full)?.screen) { x.layout = 'faceFull'; if (full) x.cam = full; }
  else { if (full != null) x.main = full; const w = l[0]?.src != null ? l.shift() : null; x.layout = w ? 'pip' : 'screenOnly'; if (w) { if (w.src) x.cam = w.src; for (const k of ['place', 'scale', 'x', 'y']) if (w[k] != null) x[k] = w[k]; } }
  if (l.length) x.windows = l;
}
/** 고른 장면의 속성: 구성, 큰 화면과 작은 화면, 그 자리와 크기, 바뀌는 모습. 편집의 화면 구성과 같은 값이다 */
function capSceneProps(c) {
  const all = capScenes(c), i = all.findIndex(x => x.id === c.edit), q = all[i]; if (!q) return null;
  const up = f => capSet(x => f(capOwn(x)[i])), srcs = c.plan.sources, wins = capWins(q), look = capLook(q);
  const move = (w, o) => { const l = wins.map(x => x === w ? { ...x, ...o } : x), f = x => capPut(capOwn(x)[i], fullOf(look), l); 'scale' in o ? capTouch(f) : capSet(f); };
  const [turn, time] = turnEdit(q, .35, o => up(x => { for (const k in o) if (o[k] == null) delete x[k]; else x[k] = o[k]; }), v => capTouch(x => capOwn(x)[i].fade = v));
  return el('div', { className: 'capedit' }, chips(LAYOUT, q.layout, l => up(x => { x.layout = l; delete x.windows; })),
    srcs.length > 1 ? srcList(srcs.map(m => ({ ...m, name: m.label })), n => fullOf(look) === n ? 'full' : wins.some(w => w.src === n) ? 'window' : 'hidden', (n, v) => up(x => capShow(x, n, v))) : null,
    ...wins.flatMap(w => winEdit(capSrc(w.src).label, { ...w, place: w.place || 'bottomRight' }, o => move(w, o))),
    line(tx('바뀔 때'), turn), time, hint(tx('바뀌는 모습은 편집과 내보낸 영상에 나옵니다. 여기 미리보기에서는 바로 바뀝니다.')));
}
const CAP_SHAPES = { wide: tx('가로'), tall: tx('세로'), square: tx('정사각'), original: tx('원본') };
/** 끝나면 만들 영상 하나 */
function capOutput(c, o, i) {
  const all = capScenes(c);
  return el('div', { className: 'capout' }, el('div', { className: 'capcam' }, el('input', { type: 'text', value: o.name, maxLength: 40, placeholder: tx('영상의 이름'), title: tx('파일 이름에 붙습니다'), onchange: e => capSet(x => x.outputs[i].name = e.target.value.trim() || o.name) }), tool('trash', tx('이 영상 빼기'), () => capSet(x => x.outputs.splice(i, 1)), { size: 12 })),
    chips(CAP_SHAPES, o.shape, v => capSet(x => x.outputs[i].shape = v)), chips({ 0: tx('모양대로'), 1080: '1080p', 2160: '4K' }, String(o.quality || 0), v => capSet(x => x.outputs[i].quality = +v || null)),
    el('select', { title: tx('처음부터 끝까지 한 장면으로 만들거나, 찍으면서 바꾼 대로 만듭니다'), onchange: e => capSet(x => x.outputs[i].scene = e.target.value || null) }, el('option', { value: '', textContent: tx('장면 전환대로'), selected: !o.scene }), all.map(s => el('option', { value: s.id, textContent: s.name, selected: s.id === o.scene }))));
}
/** 고른 것들을 1분 찍으면 드는 자리(MB). 화면은 그 크기와 장수로, 카메라는 1080p로 어림한다(쓰는 쪽의 화질과 같은 셈이다) */
function capSize(c) {
  const s = c.setup, bits = (w, h, k) => { const z = Math.min(1, 4096 / w, Math.min(s.height || 2304, 2304) / h); return Math.min(60e6, Math.max(1.5e6, w * z * h * z * 4 * k)); };
  let all = s.system_audio ? 160e3 : 0;
  for (const x of s.screens) { const d = c.src.screens.find(d => d.id === x.id); all += bits(d?.width || 1920, d?.height || 1080, x.fps === 60 ? 2 : 1); }
  all += s.cameras.length * bits(1920, 1080, 1) + (s.mic ? 96e3 * (s.screens.length + s.cameras.length) : 0);
  return all * 60 / 8 / 1e6;
}
const capRoom = c => { const mb = capSize(c), free = c.free; return [mb ? tx`예상 크기: 1분에 약 ${Math.round(mb)} MB` : '', free != null ? tx`빈 자리 ${(free / 2 ** 30).toFixed(1)} GB` + (mb ? ' · ' + tx`약 ${Math.floor(free / 2 ** 20 / mb)}분` : '') : ''].filter(Boolean).join(' · '); };
function capDraw() {
  if (!cap) return;
  const c = cap, s = c.setup, src = c.src, bad = id => c.problems.find(p => p.id === id), opt = (v, t, on) => el('option', { value: v, textContent: t, selected: on });
  const screens = [...s.screens.map(k => ({ ...k, on: true })), ...src.screens.filter(d => !s.screens.some(x => x.id === d.id)).map(d => ({ id: d.id, on: false }))];
  const cams = [...s.cameras.map(k => ({ ...k, on: true })), ...src.cameras.filter(k => !s.cameras.some(x => x.id === k.id)).map(k => ({ id: k.id, name: '', on: false }))];
  const move = (i, d) => capSet(x => { const [k] = x.cameras.splice(i, 1); x.cameras.splice(i + d, 0, k); });
  const fps = s.screens[0]?.fps || 30, cursor = s.screens[0]?.cursor ?? true, shot = id => ({ id, fps, cursor }), dname = id => { const d = src.screens.find(d => d.id === id); return d ? `${d.name} (${d.width}×${d.height})` : tx('연결되어 있지 않은 화면'); };
  const both = (all, none) => el('div', { className: 'two tiny' }, btn(tx('모두'), all), btn(tx('없음'), none));
  const all = capScenes(c);
  const left = el('fieldset', { className: 'capleft scroll', disabled: c.rec },
    section(tx('저장한 구성'), el('select', { onchange: e => { const f = c.setups.find(x => x.name === e.target.value); if (f) { c.setup = capFull(f.setup); c.picked = f.name; capDraw(); capApply(); } } }, opt('', c.setups.length ? tx('구성 고르기…') : tx('저장한 구성이 없습니다'), !c.picked), c.setups.map(x => opt(x.name, x.name, x.name === c.picked))),
      el('div', { className: 'two' }, btn(tx('이 구성 저장…'), () => askText(tx('구성의 이름'), c.picked, async name => { if (!name) return; try { c.setups = await invoke('capture_save_setup', { name, setup: c.setup }); c.picked = name; capDraw(); } catch (e) { toast(String(e)); } })), btn(tx('지우기'), async () => { try { c.setups = await invoke('capture_delete_setup', { name: c.picked }); c.picked = ''; capDraw(); } catch (e) { toast(String(e)); } }, '', !c.picked)),
      btn(tx('연결된 것 모두 고르기'), () => capSet(x => { x.screens = src.screens.slice(0, 4).map(d => x.screens.find(k => k.id === d.id) || shot(d.id)); x.cameras = [...x.cameras.filter(k => src.cameras.some(d => d.id === k.id)), ...src.cameras.filter(d => !x.cameras.some(k => k.id === d.id)).map(d => ({ id: d.id, name: '' }))].slice(0, x.screens.length ? 10 - x.screens.length : 9); x.mic ||= src.mics[0]?.id ?? null; }), 'wide'),
      hint(capRoom(c))),
    section(tx('화면'), screens.length ? screens.map((k, i) => el('label', { className: 'capcam' }, el('input', { type: 'checkbox', checked: k.on, onchange: e => capSet(x => e.target.checked ? x.screens.push(shot(k.id)) : x.screens.splice(i, 1)) }), k.on ? el('b', { textContent: String(i + 1) }) : null, el('span', { textContent: dname(k.id), title: dname(k.id) }))) : hint(tx('연결된 화면이 없습니다.')),
      src.screens.length > 1 ? both(() => capSet(x => x.screens = src.screens.slice(0, 4).map(d => x.screens.find(k => k.id === d.id) || shot(d.id))), () => capSet(x => x.screens = [])) : null,
      s.screens.length ? line(tx('1초에'), chips({ 30: tx('30장'), 60: tx('60장') }, String(fps), v => capSet(x => x.screens.forEach(k => k.fps = +v)))) : null, s.screens.length ? toggleBox(tx('마우스 커서 보이기'), cursor, v => capSet(x => x.screens.forEach(k => k.cursor = v))) : null,
      line(tx('파일 크기'), chips({ 0: tx('원본'), 1080: '1080p', 2160: '4K' }, String(s.height || 0), v => capSet(x => x.height = +v || null))),
      s.screens.length > 1 ? hint(tx('1번 화면이 중심 영상이 됩니다. 나머지 화면은 따로 저장되어 편집에서 소스로 붙습니다. 화면은 네 개까지 고를 수 있습니다.')) : null),
    section(tx('카메라'), cams.length ? cams.map((k, i) => el('div', { className: 'capcam' }, el('input', { type: 'checkbox', checked: k.on, title: capName(k.id) || tx('연결되어 있지 않은 카메라'), onchange: e => capSet(x => e.target.checked ? x.cameras.push({ id: k.id, name: '' }) : x.cameras.splice(i, 1)) }),
        k.on ? el('b', { textContent: String(i + 1) }) : null, k.on ? el('input', { type: 'text', value: k.name, maxLength: 30, placeholder: capName(k.id) || tx('연결되어 있지 않은 카메라'), title: tx('이 카메라의 이름'), onchange: e => capSet(x => x.cameras[i].name = e.target.value.trim()) }) : el('span', { textContent: capName(k.id) }),
        k.on ? tool('up', tx('앞 번호로'), () => move(i, -1), { size: 12, off: !i }) : null, k.on ? tool('down', tx('뒤 번호로'), () => move(i, 1), { size: 12, off: i >= s.cameras.length - 1 }) : null)) : hint(tx('연결된 카메라가 없습니다.')),
      src.cameras.length > 1 ? both(() => capSet(x => x.cameras = [...x.cameras, ...src.cameras.filter(d => !x.cameras.some(k => k.id === d.id)).map(d => ({ id: d.id, name: '' }))].slice(0, x.screens.length ? 10 - x.screens.length : 9)), () => capSet(x => x.cameras = [])) : null,
      s.cameras.length > 1 || s.screens.length && s.cameras.length ? hint(s.screens.length ? tx('1번 카메라가 얼굴 영상이 됩니다. 나머지는 편집할 때 구간마다 바꿔 보여 줄 수 있습니다.') : tx('화면을 찍지 않으면 1번 카메라가 중심 영상이 됩니다.')) : null),
    section(tx('소리'), line(tx('마이크'), el('select', { onchange: e => capSet(x => x.mic = e.target.value || null) }, opt('', tx('쓰지 않음'), !s.mic), src.mics.map(d => opt(d.id, d.name, s.mic === d.id)), s.mic && !src.mics.some(d => d.id === s.mic) ? opt(s.mic, tx('연결되어 있지 않은 마이크'), true) : null)),
      bad(s.mic) ? capWhy(bad(s.mic)) : null, toggleBox(tx('컴퓨터 소리도 녹음'), s.system_audio, v => capSet(x => x.system_audio = v)), bad('system') ? capWhy(bad('system')) : null),
    all.length ? section(tx('장면'), el('div', { className: 'caplist' }, all.map((x, i) => sceneBtn(x, i, x.id === c.edit, x.name, () => { c.edit = c.edit === x.id ? '' : x.id; c.scene = x.id; invoke('capture_scene', { id: x.id }).catch(() => {}); capDraw(); }, e => capSceneMenu(e, x, i)))),
      capSceneProps(c),
      el('div', { className: 'two' }, btn(tx('장면 추가'), () => capSet(x => { const l = capOwn(x), n = { id: capId(), name: tx`장면 ${l.length + 1}`, layout: c.plan.sources.length > 1 ? 'pip' : 'screenOnly' }; l.push(n); c.edit = c.scene = n.id; }), '', all.length >= 30), btn(tx('기본 장면으로'), () => capSet(x => { x.scenes = []; c.edit = ''; }), '', !s.scenes.length)),
      hint(tx('찍으면서 숫자 글쇠 1~9로 장면을 바꿉니다. 바꾼 시각이 편집에 제안으로 들어가 한 번에 적용할 수 있고, 원본 파일은 소스마다 그대로 남아 나중에 얼마든지 고칠 수 있습니다.'))) : null,
    section(tx('끝나면 만들 영상'), s.outputs.map((o, i) => capOutput(c, o, i)), btn(tx('영상 추가'), () => capSet(x => x.outputs.push({ name: tx`영상 ${x.outputs.length + 1}`, shape: 'wide', quality: null, scene: null })), '', s.outputs.length >= 8),
      hint(s.outputs.length ? tx('촬영을 마치면 뒤에서 하나씩 만들어 내보낸 영상 폴더에 둡니다. 만드는 동안에도 편집할 수 있고, 직접 내보내기는 이 영상들이 다 된 뒤에 할 수 있습니다. 원본 파일은 그대로 남습니다.') : tx('비워 두면 촬영을 마친 뒤 아무것도 내보내지 않습니다. 원본 파일은 언제나 소스마다 따로 저장됩니다.'))));
  // 가운데: 지금 장면을 합쳐 본 그림이 크게, 소스들은 그 아래 작은 칸으로.
  const label = id => c.plan.sources.find(x => x.id === id)?.label || capName(id) || dname(id);
  const tile = (id, i) => { const p = bad(id), cv = el('canvas', { width: 16, height: 9 }), t = el('div', { className: 'tile', title: label(id) }, p ? el('div', { className: 'why' }, capWhy(p)) : cv, el('span', { className: 'tag', textContent: `${i + 1} · ${label(id)}` }), el('span', { className: 'drop', hidden: true, title: tx('이 소스가 장면을 놓치고 있습니다') })); cv.dataset.id = t.dataset.id = id; return t; };
  const ids = [...s.screens, ...s.cameras].map(k => k.id), rows = Math.ceil(ids.length / 5) || 1;
  const prog = el('div', { className: 'capprog' }, ids.length ? el('canvas', { id: 'capprog', width: 1280, height: 720 }) : el('div', { className: 'why' }, hint(tx('왼쪽에서 찍을 화면이나 카메라를 고르세요.'))), ids.length ? el('span', { className: 'tag', id: 'capnow' }) : null);
  const tiles = el('div', { className: 'captiles' }, ids.map(tile));
  tiles.style.setProperty('--n', Math.min(5, Math.ceil(ids.length / rows)) || 1); tiles.style.height = `min(${rows * 124}px, 45%)`;
  const main = el('div', { className: 'capmain' }, prog, el('div', { id: 'capscenes', className: 'capscenes' }), ids.length ? tiles : null, ids.length ? hint(tx('큰 그림은 지금 장면을 미리 본 것입니다. 파일에는 합쳐지지 않고 소스마다 따로 저장되며, 얼굴의 배경 지우기는 여기서 보이지 않습니다.')) : null);
  const bar = el('div', { className: 'capbar' }, btn(tx('닫기'), closeCapture, '', c.rec), el('span', { className: 'gap' }), el('span', { id: 'capwarn', className: 'warn' }), el('progress', { id: 'caplevel', max: 1, value: 0, title: tx('마이크 소리 크기') }), el('span', { id: 'captime', textContent: mmss(0, 0) }),
    Object.assign(btn(c.rec ? tx('촬영 마치기') : tx('촬영 시작'), capToggle, 'recbtn' + (c.rec ? ' on' : ''), c.busy || !c.rec && !c.live.length), { id: 'capgo', title: `${showKey('Space')} · ${showKey('Mod+R')}` }), el('span', { className: 'gap' }), btn(tx('녹화 폴더 열기'), () => reveal('recordings')));
  const top = $('capture').querySelector('.capleft')?.scrollTop || 0;
  $('capture').replaceChildren(left, main, bar);
  left.scrollTop = top;
  capBar(); capPaint();
}
/** 가운데의 장면 단추들. 누르거나 숫자 글쇠로 바꾼다 */
function capBar() {
  const c = cap, box = $('capscenes'); if (!c || !box) return;
  const all = capScenes(c), now = all.find(x => x.id === c.scene);
  box.replaceChildren(...all.map((x, i) => sceneBtn(x, i, x.id === c.scene, i < 9 ? `${x.name} (${keyName('scene' + (i + 1)) || i + 1})` : x.name, () => capScene(i), c.rec ? null : e => capSceneMenu(e, x, i))));
  if ($('capnow')) $('capnow').textContent = now ? now.name : tx('미리보기');
}
/** 지금 장면을 합쳐 그린다: 큰 화면은 칸에 맞추고, 작은 화면은 그 자리와 크기에 둥근 모서리로. 미리보기일 뿐이다 */
function capProgram() {
  const c = cap, cv = $('capprog'); if (!c || !cv) return;
  const g = cv.getContext('2d'), W = cv.width, H = cv.height, q = capScenes(c).find(x => x.id === c.scene);
  const pic = n => c.pics[capSrc(n)?.id], fit = b => { if (!b) return; const k = Math.min(W / b.width, H / b.height); g.drawImage(b, (W - b.width * k) / 2, (H - b.height * k) / 2, b.width * k, b.height * k); };
  g.fillStyle = '#000'; g.fillRect(0, 0, W, H);
  if (!q) return fit(c.pics[c.live[0]]);
  const wins = capWins(q), main = fullOf(capLook(q));
  fit(pic(main) || pic(null));
  for (const o of wins) {
    const b = pic(o.src); if (!b) continue;
    const h = (o.scale ?? .36) * H, w = Math.min(W, h * b.width / b.height), m = H * .04, p = o.place || 'bottomRight';
    const x = o.x != null ? o.x * W - w / 2 : /Left/.test(p) ? m : /Right/.test(p) ? W - w - m : (W - w) / 2, y = o.y != null ? o.y * H - h / 2 : /^top/.test(p) ? m : /^bottom/.test(p) ? H - h - m : (H - h) / 2;
    g.save(); g.beginPath(); g.roundRect ? g.roundRect(x, y, w, h, h * .08) : g.rect(x, y, w, h); g.clip(); g.drawImage(b, x, y, w, h); g.restore();
  }
}
/** 칸마다 가장 새 장면을 다시 그린다(화면을 새로 그린 뒤) */
function capPaint() {
  const c = cap; if (!c) return;
  for (const cv of document.querySelectorAll('#capture .tile canvas')) { const b = c.pics[cv.dataset.id]; if (!b) continue; if (cv.width !== b.width || cv.height !== b.height) { cv.width = b.width; cv.height = b.height; } cv.getContext('2d').drawImage(b, 0, 0); }
  capProgram();
}
/** 열지 못한 까닭. 허락되지 않은 것이면 시스템 설정의 그 자리를 여는 단추를 함께 보인다 */
const capWhy = p => el('div', { className: 'capwhy' }, hint(told(p.text)), el('div', { className: 'two' }, p.why === 'denied' ? btn(tx('시스템 설정 열기'), () => visit(p.kind)) : null, btn(tx('다시 열어 보기'), capApply)));
async function capToggle() {
  const c = cap; if (!c || c.busy) return;
  c.busy = true; capDraw();
  try {
    if (!c.rec) { await invoke('capture_start'); c.rec = true; }
    else { const r = await invoke('capture_stop'); c.rec = false; c.busy = false; return capDone(r); }
  } catch (e) { toast(String(e)); }
  c.busy = false; if (cap === c) capDraw();
}
/** 다 찍었다: 저장한 파일을 알리고 편집으로 넘어간다. 편집으로 열지 못했으면 촬영 화면에 남는다 */
async function capDone(r, why) {
  const names = (r.files || []).map(base).join(', ');
  if (r.error) { toast(told(r.error)); if (cap) { cap.rec = false; capDraw(); } return; }
  toast([why && told(why), tx`저장했습니다: ${names}`, ...(r.notes || []).map(told), !r.opened && told(r.note), r.outputs ? tx`영상 ${r.outputs}개를 뒤에서 만들기 시작했습니다. 하나씩 될 때마다 알려 드립니다.` : ''].filter(Boolean).join('\n'), tx('폴더에서 보기'), () => reveal(r.files[0]), true);
  if (!r.opened) { if (cap) { cap.rec = false; capDraw(); } return; }
  for (const b of Object.values(cap?.pics || {})) b.close();
  cap = null; invoke('capture_close').catch(() => {});
  await refresh(); draw();
}
/** 미리보기: 소스마다 새 장면을 물어 그린다. 지금 장면에 보이는 소스는 1초에 여덟 번쯤, 나머지는 두 번쯤(소스가 셋까지면 모두 자주). 화면을 닫으면 그친다 */
async function capFrames(c) {
  while (cap === c) {
    if (!document.hidden) {
      const q = capScenes(c).find(x => x.id === c.scene), hot = new Set(c.live.length <= 3 || !q ? c.live : [capSrc(fullOf(capLook(q)))?.id, ...capWins(q).map(w => capSrc(w.src)?.id)]);
      let fresh = false;
      for (const id of c.live) {
        const t = performance.now();
        if (t - (c.due[id] || 0) < (hot.has(id) ? 110 : 480)) continue;
        c.due[id] = t;
        try {
          const buf = bytes(await invoke('capture_frame', { id, after: c.seq[id] || 0 }));
          if (cap !== c || !(buf?.byteLength > 8)) continue;
          c.seq[id] = new DataView(buf).getFloat64(0, true);
          const bmp = await createImageBitmap(new Blob([new Uint8Array(buf, 8)], { type: 'image/jpeg' }));
          if (cap !== c) { bmp.close(); return; }
          c.pics[id]?.close(); c.pics[id] = bmp; fresh ||= hot.has(id);
          const cv = [...document.querySelectorAll('#capture .tile canvas')].find(v => v.dataset.id === id);
          if (cv) { if (cv.width !== bmp.width || cv.height !== bmp.height) { cv.width = bmp.width; cv.height = bmp.height; } cv.getContext('2d').drawImage(bmp, 0, 0); }
        } catch { }
      }
      if (fresh && cap === c) capProgram();
    }
    await new Promise(f => setTimeout(f, 60));
  }
}
/** 시간, 마이크 소리 크기, 놓친 장면(어느 소스인지도), 빈 자리. 빈 자리가 없어 앱이 스스로 멈췄으면 그 결과를 받는다 */
async function capWatch(c) {
  while (cap === c) {
    try {
      const s = await invoke('capture_state'); if (cap !== c) return;
      c.free = s.free ?? c.free;
      if ($('captime')) { $('captime').textContent = mmss(s.seconds, 0); $('captime').className = s.recording ? 'on' : ''; $('caplevel').value = s.level; $('capwarn').textContent = s.dropped ? tx`장면 ${s.dropped}개를 놓쳤습니다. 다른 프로그램을 닫거나 파일 크기를 줄여 보세요` : ''; }
      for (const t of document.querySelectorAll('#capture .tile')) { const n = s.drops?.[t.dataset.id] || 0, b = t.querySelector('.drop'); if (b) { b.hidden = !n; b.textContent = n ? `⚠ ${n}` : ''; } }
      if (s.stopped) { await capDone(s.stopped, s.stopped.why || tx('촬영이 멈췄습니다')); continue; }
      if (c.rec !== s.recording && !c.busy) { c.rec = s.recording; capDraw(); }
    } catch { }
    await new Promise(f => setTimeout(f, 250));
  }
}
/** 촬영 화면의 글쇠: 스페이스와 ⌘R(바꿀 수 있는 것은 '촬영')로 시작하고 마친다. 숫자 1~9(바꿀 수 있는 것은 '장면')는 장면을 바꾼다. Esc는 찍고 있지 않을 때 닫는다 */
function capKey(e) {
  const k = comboOf(e);
  if (e.key === 'Escape') return void closeCapture();
  const n = [1, 2, 3, 4, 5, 6, 7, 8, 9].find(n => keysOf('scene' + n).includes(k));
  if (n) { e.preventDefault(); if (!e.repeat) capScene(n - 1); return; }
  if (k === 'Space' || k === 'Mod+R' || keysOf('record').includes(k)) { e.preventDefault(); if (!e.repeat && !$('capgo')?.disabled) capToggle(); }
}
