'use strict';
// 미리보기. 영상은 운영체제가 직접 그려서 웹 화면 위에 올리고, 누르기는 여기서 받는다.
let placed = '', stageErr = '', boxes = [], outNow = 0, outLen = 0, marksKey = '', outAt = 0;
const aspect = () => st.canvas ? st.canvas[0] / st.canvas[1] : 16 / 9;
function place() {
  const box = $('stagebox').getBoundingClientRect(), W = box.width - 20, H = box.height - 20, w = Math.max(0, Math.min(W, H * aspect())), h = w / aspect();
  Object.assign($('stage').style, { left: (box.width - w) / 2 + 'px', top: (box.height - h) / 2 + 'px', width: w + 'px', height: h + 'px' });
  const show = st.open && !cap && !stageErr && !$('modals').childElementCount && st.outputDuration > 0, r = $('stage').getBoundingClientRect();
  $('stagemsg').textContent = !st.open ? '' : stageErr || (st.outputDuration ? '' : tx('왼쪽에서 영상·그림·글자를 넣거나 파일을 끌어다 놓으세요'));
  const to = show ? { x: r.x, y: r.y, width: r.width, height: r.height } : { x: 0, y: 0, width: 0, height: 0 };
  if (JSON.stringify(to) !== placed) { placed = JSON.stringify(to); invoke('place', to); }
  if (softView) softView.hidden = $('softmarks').hidden = !(st.open && !stageErr && st.outputDuration > 0);
}
function drawTransport() {
  const m = marked();
  swap($('transport'), el('span', { id: 'time', textContent: mmss(outNow) }), el('span', { className: 'dim', id: 'total', textContent: ' / ' + mmss(outLen || st.outputDuration) }), el('span', { className: 'gap' }),
    tool('back', tx('5초 뒤로'), () => seek(now - 5)), el('button', { id: 'play', title: tx('재생·멈춤 (스페이스)'), onclick: toggle }, icon(playing ? 'pause' : 'play', 18)), tool('fwd', tx('5초 앞으로'), () => seek(now + 5)), el('span', { className: 'gap' }), el('span', { id: 'layouts' }));
  $('play').setAttribute('aria-label', playing ? tx('멈춤') : tx('재생'));
  drawLayouts();
}
/** 화면 구성 바꾸기. 구간을 표시했으면 그 구간, 아니면 여기부터 끝까지 */
function drawLayouts() {
  if (!$('layouts') || !st.open) return;
  const p = proj(), face = st.clips?.some(c => c.cameras.length);
  if (!face) return $('layouts').replaceChildren();
  const m = marked(), all = m && m[0] < 0.05 && m[1] > p.duration - 0.05, seg = st.segments.find(s => now >= s.start && now < s.end);
  // 카메라가 여럿인 영상이면 어느 카메라를 보여 줄지도 여기서 고른다.
  const cams = st.clips.find(c => now >= c.start && now < c.end)?.cameras || [], set = (l, cam) => run('set_layout', { start: m ? m[0] : now, end: m ? m[1] : p.duration, layout: l, cam }, true);
  swap($('layouts'), el('small', { className: 'dim', textContent: all ? tx('전체에') : m ? tx('구간에') : tx('여기부터') }), chips(LAYOUT, seg?.layout, l => set(l, seg?.cam)), cams.length > 1 && seg && seg.layout !== 'screenOnly' ? camChips(cams, seg.cam, n => set(seg.layout, n)) : null);
}
const toggle = () => { if (st.open && st.outputDuration) { if (soft) softSound(); invoke('play', { on: !playing }); } };

// ── 그려서 보여 주는 미리보기(윈도우). 엔진이 그린 장면을 받아 캔버스에 그리고, 소리는 조금씩 받아 이어서 튼다.
let soft = false, softView = null, softSeq = 0, sound = null, soundOn = false, soundEnd = 0, soundOut = 0, soundBusy = false, soundGen = 0, soundNodes = [], soundSaid = 0;
function softStart() {
  soft = true;
  softView = el('canvas', { id: 'softview' });
  $('stage').prepend(softView, el('div', { id: 'softmarks' }));
  place(); softFrames();
  invoke('note', { text: tx('미리보기를 화면에 그려서 보여 줍니다') }).catch(() => {});
}
/** 엔진이 보낸 바이트 덩어리. 보통 ArrayBuffer로 오지만, 다른 길로 오면 숫자 배열일 수 있다. */
const bytes = x => x instanceof ArrayBuffer ? x : Array.isArray(x) ? new Uint8Array(x).buffer : ArrayBuffer.isView(x) ? x.buffer.slice(x.byteOffset, x.byteOffset + x.byteLength) : null;
async function softFrames() {
  try {
    if (st.open) {
      const buf = bytes(await invoke('stage_frame', { after: softSeq }));
      if (buf?.byteLength >= 8) {
        softSeq = new DataView(buf).getFloat64(0, true);
        const g = softView.getContext('2d');
        if (buf.byteLength === 8) g.clearRect(0, 0, softView.width, softView.height);
        else {
          const bmp = await createImageBitmap(new Blob([new Uint8Array(buf, 8)], { type: 'image/jpeg' }));
          if (softView.width !== bmp.width || softView.height !== bmp.height) { softView.width = bmp.width; softView.height = bmp.height; }
          g.drawImage(bmp, 0, 0); bmp.close();
        }
      }
    }
  } catch (e) { console.error(e); }
  setTimeout(softFrames, playing ? 12 : resting() ? 300 : 50);
}
/** 소리를 낼 준비. 누르는 동작 안에서 불러야 브라우저가 소리를 허락한다. */
function softSound() { sound ??= new AudioContext({ sampleRate: 48000 }); if (sound.state === 'suspended') sound.resume().catch(() => {}); }
function softQuiet() { soundGen++; soundOn = false; for (const n of soundNodes) { try { n.stop(); } catch {} } soundNodes = []; }
/**
 * 재생 중이면 앞으로 0.5초쯤의 소리를 받아 이어서 튼다.
 * soundOut(결과 영상의 시간)의 소리가 soundEnd(소리 장치의 시간)에 나오게 줄을 세운다. 미리보기의 시계와 0.09초 넘게
 * 어긋나면(찾아가기, 멈췄다 재생) 그 자리에서 다시 맞춘다. 소리가 늦게 도착하면 늦은 만큼 앞을 잘라 내고 틀어 박자를 지킨다.
 */
async function softPlay() {
  if (!playing) { if (soundOn) softQuiet(); return; }
  softSound();
  if (sound.state !== 'running') return;   // 아직 소리를 낼 수 없다(시계가 멈춰 있다)
  const t = sound.currentTime, out = outNow + (performance.now() - outAt) / 1000, off = soundOut - (soundEnd - t) - out;
  if (!soundOn || Math.abs(off) > 0.09) {
    const why = soundOn ? tx`${Math.round(off * 1000)}ms 어긋나서` : tx('재생을 시작해서');
    softQuiet(); soundOn = true; soundOut = out + 0.08; soundEnd = t + 0.08;
    if (performance.now() - soundSaid > 1000) { soundSaid = performance.now(); invoke('note', { text: tx`미리보기 소리를 ${mmss(out)}에 맞췄습니다 (${why}, 장치 ${sound.sampleRate}Hz)` }).catch(() => {}); }
  }
  if (soundBusy || soundEnd - t > 0.5) return;
  soundBusy = true;
  const gen = soundGen, from = soundOut;
  try {
    const buf = bytes(await invoke('stage_audio', { from, seconds: 0.4 }));
    if (gen === soundGen && buf?.byteLength >= 4) {
      const pcm = new Int16Array(buf, 0, buf.byteLength >> 1), n = pcm.length >> 1, len = n / 48000, ab = sound.createBuffer(2, n, 48000), L = ab.getChannelData(0), R = ab.getChannelData(1);
      for (let i = 0; i < n; i++) { L[i] = pcm[2 * i] / 32768; R[i] = pcm[2 * i + 1] / 32768; }
      const late = Math.max(0, sound.currentTime + 0.005 - soundEnd);
      if (late < len) {
        const node = sound.createBufferSource();
        node.buffer = ab; node.connect(sound.destination); node.start(soundEnd + late, late);
        node.onended = () => { soundNodes = soundNodes.filter(x => x !== node); };
        soundNodes.push(node);
      }
      soundEnd += len; soundOut = from + len;
    }
  } catch (e) { console.error(e); }
  soundBusy = false;
}
/** 고른 것의 테두리와 맞춤선을 화면(웹) 위에 그린다. */
function softMarks(m) {
  const box = $('softmarks');
  box.replaceChildren();
  if (!m) return;
  for (const g of m.guides || []) box.append(el('i', { className: 'guide ' + g }));
  if (!(m.w > 0 && m.h > 0)) return;
  const b = el('i', { className: 'sel' }, m.handles ? ['tl', 'tr', 'bl', 'br'].map(c => el('b', { className: c })) : []);
  Object.assign(b.style, { left: (m.x - m.w / 2) * 100 + '%', top: (m.y - m.h / 2) * 100 + '%', width: m.w * 100 + '%', height: m.h * 100 + '%' });
  box.append(b);
}

// 앱에 '지금 어디인지'를 묻는 간격. 아무도 손대지 않고 재생도 하지 않으면 드물게 물어서 컴퓨터를 쉬게 한다.
let used = 0, asking = 0;
const resting = () => !playing && performance.now() - used > 2000;
const wake = () => { const was = resting(); used = performance.now(); if (was && asking) { clearTimeout(asking); tick(); } };   // 쉬다가 손을 대면 바로 묻는다
for (const k of ['pointerdown', 'pointermove', 'keydown', 'wheel']) addEventListener(k, wake, { capture: true, passive: true });
async function tick() {
  asking = 0;
  try {
    if (st.open) {
      const s = await invoke('now');
      if (s.soft && !soft) softStart();
      outAt = performance.now();
      if (s.playing !== playing) { playing = s.playing; drawTransport(); }
      if (s.error !== stageErr) { stageErr = s.error; place(); }
      outNow = s.out; outLen = s.length || st.outputDuration;
      if (soft) softPlay();
      if ($('time')) { $('time').textContent = mmss(s.out); $('total').textContent = ' / ' + mmss(outLen); }
      if (s.boxes && !grab) boxes = s.boxes;
      if (playing && Math.abs(s.time - now) > 0.01) { now = s.time; tl(); nowWord(); follow(); }
      if (!grab) drawMarks();
    }
  } catch (e) { console.error(e); }
  asking = setTimeout(tick, playing ? 50 : resting() ? 600 : 120);
}
const sendSeek = pump(t => invoke('seek', { time: t }));
function seek(t) { now = clamp(t, 0, proj()?.duration || 0); tl(); nowWord(); sendSeek(now); clearTimeout(seek.t); seek.t = setTimeout(drawLayouts, 120); }

/** 고른 것의 테두리. 영상 위라서 운영체제 쪽에서 그린다 */
function drawMarks(b = boxes.find(b => sel.item ? b.id === sel.item : sel.lane === 'face' && b.kind === 'face'), guides = []) {
  const m = b && !playing ? { id: '', kind: '', x: b.x, y: b.y, w: b.w, h: b.h, handles: b.kind !== 'caption' || !!sel.item, guides } : guides.length ? { id: '', kind: '', x: 0, y: 0, w: 0, h: 0, handles: false, guides } : null, k = JSON.stringify(m);
  if (k !== marksKey) { marksKey = k; if (soft) softMarks(m); else invoke('mark', { what: m }); }
}

let grab = null;
const sendLayer = pump(a => invoke('tool', { name: 'update_layer', args: a })), sendPip = pump(a => invoke('tool', { name: 'update_settings', args: a }));
const at = e => { const r = $('stage').getBoundingClientRect(); return [(e.clientX - r.x) / r.width, (e.clientY - r.y) / r.height]; };
const corner = (b, x, y) => { const r = $('stage').getBoundingClientRect(); return Math.abs(Math.abs(x - b.x) - b.w / 2) * r.width < 12 && Math.abs(Math.abs(y - b.y) - b.h / 2) * r.height < 12; };
$('stage').onpointerdown = e => {
  if (!st.open || e.button) return;
  const [x, y] = at(e), chosen = boxes.find(b => sel.item ? b.id === sel.item : sel.lane === 'face' && b.kind === 'face');
  // 이미 고른 것의 모서리를 먼저 본다. 아니면 누른 곳에 있는 것 가운데 맨 위(나중에 그린 것).
  let b = chosen && corner(chosen, x, y) ? chosen : [...boxes].reverse().find(b => Math.abs(x - b.x) <= b.w / 2 + 0.01 && Math.abs(y - b.y) <= b.h / 2 + 0.01);
  if (!b) return select({});
  const size = b === chosen && corner(b, x, y), q = proj().proposals.find(p => p.id === b.id);
  select(b.kind === 'face' ? { lane: 'face' } : { item: b.id });
  grab = { b: { ...b }, x, y, size, moved: false, scale: b.kind === 'face' ? conf().pipScale : q?.scale ?? (b.kind === 'image' ? 0.15 : 1) };
  $('stage').setPointerCapture(e.pointerId);
};
$('stage').onpointermove = e => {
  const [x, y] = at(e);
  if (!grab || grab.up) { const c = boxes.find(b => sel.item ? b.id === sel.item : sel.lane === 'face' && b.kind === 'face'); $('stage').style.cursor = c && corner(c, x, y) ? 'nwse-resize' : boxes.some(b => Math.abs(x - b.x) <= b.w / 2 && Math.abs(y - b.y) <= b.h / 2) ? 'move' : 'default'; return; }
  const { b, size } = grab, r = $('stage').getBoundingClientRect(), face = b.kind === 'face';
  if (!grab.moved && Math.hypot((x - grab.x) * r.width, (y - grab.y) * r.height) < 3) return;
  grab.moved = true;
  if (size) {   // 가운데는 그대로 두고, 잡은 모서리가 손을 따라오게 크기를 바꾼다
    const far = (px, py) => Math.hypot((px - b.x) * r.width, (py - b.y) * r.height), k = far(x, y) / Math.max(4, far(grab.x, grab.y));
    const v = clamp(grab.scale * k, face ? 0.1 : 0.05, face ? 0.9 : 5), f = v / grab.scale;
    drawMarks({ ...b, w: b.w * f, h: b.h * f });
    if (face) sendPip({ pipX: b.x, pipY: b.y, pipScale: v }); else sendLayer({ id: b.id, scale: v, x: b.x, y: b.y });
    return;
  }
  let nx = b.x + x - grab.x, ny = b.y + y - grab.y; const guides = [];
  // 가운데와 가장자리 근처에서는 딱 붙는다. ⌘를 누르면 붙지 않는다.
  if (!e.metaKey && !e.ctrlKey) {
    if (Math.abs(nx - 0.5) < 0.012) { nx = 0.5; guides.push('x'); }
    if (Math.abs(ny - 0.5) < 0.015) { ny = 0.5; guides.push('y'); }
    for (const [d, s] of [[b.h / 2, 1], [1 - b.h / 2, 1]]) if (Math.abs(ny - d) < 0.015) ny = d;
    for (const d of [b.w / 2, 1 - b.w / 2]) if (Math.abs(nx - d) < 0.012) nx = d;
  }
  nx = clamp(nx, 0.02, 0.98); ny = clamp(ny, 0.02, 0.98);
  drawMarks({ ...b, x: nx, y: ny }, guides);
  if (face) sendPip({ pipX: nx, pipY: ny }); else sendLayer({ id: b.id, x: nx, y: ny });
};
$('stage').onpointerup = $('stage').onpointercancel = () => { const g = grab; if (!g) return; g.up = true; setTimeout(() => { if (grab === g) grab = null; }, g.moved ? 250 : 0); };
$('stage').ondblclick = () => { if (item()?.text != null) $('right').querySelector('textarea')?.focus(); };
new ResizeObserver(() => { place(); tl(); }).observe(document.body);
