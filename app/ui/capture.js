'use strict';
// 촬영 화면: 화면·카메라·마이크를 골라 보면서 바로 녹화한다. 파일마다 따로 쓰고, 마치면 그 녹화가 편집으로 열린다.
// 사람만 쓴다. AI와 메신저에게 주는 도구에는 촬영이 없다.
/** 열려 있을 때만 값이 있다. setup: 고른 구성, live: 영상이 오는 것들, problems: 열지 못한 장치, rec: 찍는 중 */
let cap = null;
const capBlank = s => ({ screen: s.screens[0] ? { id: s.screens[0].id, fps: 30, cursor: true } : null, cameras: s.cameras.slice(0, 1).map(k => ({ id: k.id, name: '' })), mic: s.mics[0]?.id ?? null, system_audio: false, height: null });
async function openCapture() {
  if (cap || st.open) return;
  try {
    const r = await invoke('capture_sources');
    cap = { src: r.sources, setups: r.setups || [], setup: r.last || capBlank(r.sources), picked: '', live: [], problems: [], rec: false, seq: {}, turn: 0, state: {}, busy: false };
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
/** 고른 구성대로 장치를 다시 연다. 그 사이에 또 바꿨으면 마지막 것만 남긴다 */
async function capApply() {
  const c = cap, turn = ++c.turn;
  try { const r = await invoke('capture_open', { setup: c.setup }); if (cap !== c || turn !== c.turn) return; c.live = r.live; c.problems = r.problems; c.seq = {}; }
  catch (e) { if (cap === c) toast(String(e)); return; }
  capDraw();
}
const capSet = f => { f(cap.setup); cap.picked = ''; capDraw(); capApply(); };
const capName = id => cap.src.cameras.find(k => k.id === id)?.name;
function capDraw() {
  if (!cap) return;
  const c = cap, s = c.setup, src = c.src, bad = id => c.problems.find(p => p.id === id), opt = (v, t, on) => el('option', { value: v, textContent: t, selected: on });
  const cams = [...s.cameras.map(k => ({ ...k, on: true })), ...src.cameras.filter(k => !s.cameras.some(x => x.id === k.id)).map(k => ({ id: k.id, name: '', on: false }))];
  const move = (i, d) => capSet(x => { const [k] = x.cameras.splice(i, 1); x.cameras.splice(i + d, 0, k); });
  const left = el('fieldset', { className: 'capleft scroll', disabled: c.rec },
    section(tx('저장한 구성'), el('select', { onchange: e => { const f = c.setups.find(x => x.name === e.target.value); if (f) { c.setup = JSON.parse(JSON.stringify(f.setup)); c.picked = f.name; capDraw(); capApply(); } } }, opt('', c.setups.length ? tx('구성 고르기…') : tx('저장한 구성이 없습니다'), !c.picked), c.setups.map(x => opt(x.name, x.name, x.name === c.picked))),
      el('div', { className: 'two' }, btn(tx('이 구성 저장…'), () => askText(tx('구성의 이름'), c.picked, async name => { if (!name) return; try { c.setups = await invoke('capture_save_setup', { name, setup: c.setup }); c.picked = name; capDraw(); } catch (e) { toast(String(e)); } })), btn(tx('지우기'), async () => { try { c.setups = await invoke('capture_delete_setup', { name: c.picked }); c.picked = ''; capDraw(); } catch (e) { toast(String(e)); } }, '', !c.picked))),
    section(tx('화면'), el('select', { onchange: e => capSet(x => x.screen = e.target.value ? { id: e.target.value, fps: x.screen?.fps || 30, cursor: x.screen?.cursor ?? true } : null) }, opt('', tx('찍지 않음'), !s.screen), src.screens.map(d => opt(d.id, `${d.name} (${d.width}×${d.height})`, s.screen?.id === d.id)), s.screen && !src.screens.some(d => d.id === s.screen.id) ? opt(s.screen.id, tx('연결되어 있지 않은 화면'), true) : null),
      s.screen ? line(tx('1초에'), chips({ 30: tx('30장'), 60: tx('60장') }, String(s.screen.fps), v => capSet(x => x.screen.fps = +v))) : null, s.screen ? toggleBox(tx('마우스 커서 보이기'), s.screen.cursor, v => capSet(x => x.screen.cursor = v)) : null,
      line(tx('파일 크기'), chips({ 0: tx('원본'), 1080: '1080p', 2160: '4K' }, String(s.height || 0), v => capSet(x => x.height = +v || null)))),
    section(tx('카메라'), cams.length ? cams.map((k, i) => el('div', { className: 'capcam' }, el('input', { type: 'checkbox', checked: k.on, title: capName(k.id) || tx('연결되어 있지 않은 카메라'), onchange: e => capSet(x => e.target.checked ? x.cameras.push({ id: k.id, name: '' }) : x.cameras.splice(i, 1)) }),
        k.on ? el('b', { textContent: String(i + 1) }) : null, k.on ? el('input', { type: 'text', value: k.name, maxLength: 30, placeholder: capName(k.id) || tx('연결되어 있지 않은 카메라'), title: tx('이 카메라의 이름'), onchange: e => capSet(x => x.cameras[i].name = e.target.value.trim()) }) : el('span', { textContent: capName(k.id) }),
        k.on ? tool('up', tx('앞 번호로'), () => move(i, -1), { size: 12, off: !i }) : null, k.on ? tool('down', tx('뒤 번호로'), () => move(i, 1), { size: 12, off: i >= s.cameras.length - 1 }) : null)) : hint(tx('연결된 카메라가 없습니다.')),
      s.cameras.length > 1 || s.screen && s.cameras.length ? hint(s.screen ? tx('1번 카메라가 얼굴 영상이 됩니다. 나머지는 편집할 때 구간마다 바꿔 보여 줄 수 있습니다.') : tx('화면을 찍지 않으면 1번 카메라가 중심 영상이 됩니다.')) : null),
    section(tx('소리'), line(tx('마이크'), el('select', { onchange: e => capSet(x => x.mic = e.target.value || null) }, opt('', tx('쓰지 않음'), !s.mic), src.mics.map(d => opt(d.id, d.name, s.mic === d.id)), s.mic && !src.mics.some(d => d.id === s.mic) ? opt(s.mic, tx('연결되어 있지 않은 마이크'), true) : null)),
      bad(s.mic) ? capWhy(bad(s.mic)) : null, toggleBox(tx('컴퓨터 소리도 녹음'), s.system_audio, v => capSet(x => x.system_audio = v)), bad('system') ? capWhy(bad('system')) : null));
  // 가운데: 화면은 크게, 카메라는 옆에. 화면을 찍지 않으면 카메라만 나란히.
  const tile = (id, label, big) => { const p = bad(id), cv = el('canvas', { width: 16, height: 9 }); cv.dataset.id = id; return el('div', { className: 'tile' + (big ? ' big' : '') }, p ? el('div', { className: 'why' }, capWhy(p)) : cv, el('span', { className: 'tag', textContent: label })); };
  const side = s.cameras.map((k, i) => tile(k.id, `${i + 1} · ${k.name || capName(k.id) || tx('카메라')}`));
  const main = el('div', { className: 'capmain' + (s.screen ? '' : ' flat') }, s.screen ? tile(s.screen.id, tx('화면'), true) : null, side.length ? el('div', { className: 'capside' }, side) : null, !s.screen && !side.length ? el('div', { className: 'tile big' }, el('div', { className: 'why' }, hint(tx('왼쪽에서 찍을 화면이나 카메라를 고르세요.')))) : null);
  const bar = el('div', { className: 'capbar' }, btn(tx('닫기'), closeCapture, '', c.rec), el('span', { className: 'gap' }), el('span', { id: 'capwarn', className: 'warn' }), el('progress', { id: 'caplevel', max: 1, value: 0, title: tx('마이크 소리 크기') }), el('span', { id: 'captime', textContent: mmss(0, 0) }),
    Object.assign(btn(c.rec ? tx('촬영 마치기') : tx('촬영 시작'), capToggle, 'recbtn' + (c.rec ? ' on' : ''), c.busy || !c.rec && !c.live.length), { id: 'capgo', title: `${showKey('Space')} · ${showKey('Mod+R')}` }), el('span', { className: 'gap' }), btn(tx('녹화 폴더 열기'), () => reveal('recordings')));
  $('capture').replaceChildren(left, main, bar);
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
  toast([why && told(why), tx`저장했습니다: ${names}`, ...(r.notes || []).map(told), !r.opened && told(r.note)].filter(Boolean).join('\n'), tx('폴더에서 보기'), () => reveal(r.files[0]), true);
  if (!r.opened) { if (cap) { cap.rec = false; capDraw(); } return; }
  cap = null; invoke('capture_close').catch(() => {});
  await refresh(); draw();
}
/** 미리보기: 보이는 칸마다 새 장면을 물어 그린다(1초에 여덟 번쯤). 화면을 닫으면 그친다 */
async function capFrames(c) {
  while (cap === c) {
    if (!document.hidden) for (const cv of document.querySelectorAll('#capture canvas')) {
      const id = cv.dataset.id;
      try {
        const buf = bytes(await invoke('capture_frame', { id, after: c.seq[id] || 0 }));
        if (cap !== c || !cv.isConnected || !(buf?.byteLength > 8)) continue;
        c.seq[id] = new DataView(buf).getFloat64(0, true);
        const bmp = await createImageBitmap(new Blob([new Uint8Array(buf, 8)], { type: 'image/jpeg' }));
        if (cv.width !== bmp.width || cv.height !== bmp.height) { cv.width = bmp.width; cv.height = bmp.height; }
        cv.getContext('2d').drawImage(bmp, 0, 0); bmp.close();
      } catch { }
    }
    await new Promise(f => setTimeout(f, 120));
  }
}
/** 시간, 마이크 소리 크기, 놓친 장면. 빈 자리가 없어 앱이 스스로 멈췄으면 그 결과를 받는다 */
async function capWatch(c) {
  while (cap === c) {
    try {
      const s = await invoke('capture_state'); if (cap !== c) return;
      if ($('captime')) { $('captime').textContent = mmss(s.seconds, 0); $('captime').className = s.recording ? 'on' : ''; $('caplevel').value = s.level; $('capwarn').textContent = s.dropped ? tx`장면 ${s.dropped}개를 놓쳤습니다. 다른 프로그램을 닫거나 파일 크기를 줄여 보세요` : ''; }
      if (s.stopped) { await capDone(s.stopped, s.stopped.why || tx('촬영이 멈췄습니다')); continue; }
      if (c.rec !== s.recording && !c.busy) { c.rec = s.recording; capDraw(); }
    } catch { }
    await new Promise(f => setTimeout(f, 250));
  }
}
/** 촬영 화면의 글쇠: 스페이스와 ⌘R(바꿀 수 있는 것은 '촬영')로 시작하고 마친다. Esc는 찍고 있지 않을 때 닫는다 */
function capKey(e) {
  const k = comboOf(e);
  if (e.key === 'Escape') return void closeCapture();
  if (k === 'Space' || k === 'Mod+R' || keysOf('record').includes(k)) { e.preventDefault(); if (!e.repeat && !$('capgo')?.disabled) capToggle(); }
}
