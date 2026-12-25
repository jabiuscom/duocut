'use strict';
// 오른쪽 패널. 고른 것의 속성, 아무것도 고르지 않았으면 프로젝트 전체의 설정.
let rightKey = '';
function drawRight() {
  if (!st.open) return;
  const box = $('right'), who = JSON.stringify(sel), key = JSON.stringify([sel, item(), clip(), conf(), st.canvas, st.background, st.name, st.syncOffset, st.clips?.length, st.outputDuration, sel.lane && proj().proposals.length]);
  if (key === rightKey) return;
  // 글을 쓰거나 막대를 끄는 동안에는 다시 그리지 않는다. 다른 것을 골랐으면 그린다.
  if (who === box.dataset.who && box.contains(document.activeElement) && document.activeElement.matches('textarea,input:not([type=checkbox])')) return;
  const same = who === box.dataset.who, top = same ? box.scrollTop : 0;
  rightKey = key; box.dataset.who = who;
  const body = item() ? itemProps(item()) : clip() ? clipProps(clip()) : sel.lane ? laneProps(sel.lane) : projectProps();
  const name = item() ? KIND[item().kind] : clip() ? '영상' : sel.lane ? LANES[sel.lane].name : '프로젝트';
  swap(box, el('div', { className: 'who' }, el('b', { textContent: name }), el('span', { className: 'gap' }), Object.keys(sel).length ? tool('close', '선택 풀기 (Esc)', () => select({})) : null), ...body.filter(Boolean));
  box.scrollTop = top;
}
const freshRight = () => { rightKey = ''; drawRight(); };
$('right').addEventListener('focusout', e => { if (e.target.matches('textarea,input')) setTimeout(() => calm(freshRight), 0); });

/** here: 재생 위치를 그 값의 시간으로 (영상이 쓰는 구간은 파일 안의 시간이다) */
const nudge = (label, t, f, here = () => now, step = .1) => line(label, el('span', { className: 'num', textContent: mmss(t) }), tool('minus', step + '초 앞으로', () => f(t - step), { size: 12 }), tool('plus', step + '초 뒤로', () => f(t + step), { size: 12 }), tool('here', '재생 위치로 맞춤', () => f(here()), { size: 12 }));
function itemProps(q) {
  const up = a => run('update_layer', { id: q.id, ...a }, true), rev = ['sync', 'cut', 'layout'].includes(q.kind), out = [];
  if (rev) out.push(section('제안', hint(q.note || '직접 넣은 것입니다.'), chips({ accepted: '승인', pending: '대기', rejected: '거절' }, q.status, v => run('review_proposals', { action: { accepted: 'accept', pending: 'pending', rejected: 'reject' }[v], ids: [q.id] }, true))));
  if (q.kind === 'sync') out.push(syncProps());
  else out.push(section('시간', nudge('시작', q.start, v => up({ start: v })), nudge('끝', q.end, v => up({ end: v })), line('길이', el('span', { className: 'num', textContent: (q.end - q.start).toFixed(1) + '초' })),
    rev || q.kind === 'sound' ? null : slider('나타남·사라짐', q.fade ?? (q.kind === 'image' ? .2 : q.effect === 'zoom' ? .4 : .25), 0, 2, .05, v => up({ fade: v }), v => v ? v.toFixed(2) + '초' : '바로')));
  if (q.text != null) out.push(section('글자', el('textarea', { rows: 3, value: q.text, maxLength: 300, oninput: (send => e => { if (e.target.value.trim()) send({ text: e.target.value }); })(pump(a => invoke('tool', { name: 'update_layer', args: { id: q.id, ...a } }))) }), hint('강조할 말은 *별표*로 감싸세요. 예: 오늘은 *무료*입니다')));
  if (q.kind === 'caption' || q.kind === 'text') out.push(section('모양', styleSwatches(q.style, conf().captionAccent, v => up({ style: v }), '전체 설정'), slider('크기', q.scale ?? 1, .3, 3, .05, v => up({ scale: v }))));
  if (q.kind === 'effect') out.push(section('효과', chips(EFFECT, q.effect, v => up({ effect: v })), q.effect === 'zoom' ? slider('배율', q.scale ?? 1.3, 1.05, 3, .05, v => up({ scale: v }), v => v.toFixed(2) + '배') : null));
  if (q.kind === 'image') out.push(section('그림', el('div', { className: 'file' }, thumb(q.path), el('div', { title: base(q.path) }, called(q.path))), slider('크기', q.scale ?? .15, .05, 1, .01, v => up({ scale: v })), btn('다른 파일로 바꾸기…', async () => { const f = await pickFiles('바꿀 파일을 고르세요', ['image', 'video']); if (f[0]) up({ path: f[0] }); })));
  if (q.kind === 'sound') out.push(section('소리', el('div', { className: 'file' }, icon('sound', 18), el('div', { title: base(q.path) }, called(q.path))), slider('크기', q.volume ?? 1, 0, 2, .05, v => up({ volume: v })), hint('시작한 자리부터 끊기지 않고 나옵니다. 뒤에 잘린 구간이 있어도 소리는 이어집니다.')), voiceMore());
  if (['caption', 'text', 'image'].includes(q.kind)) {
    const spot = el('div', { className: 'spots' }, ['topLeft', 'top', 'topRight', null, 'center', null, 'bottomLeft', 'bottom', 'bottomRight'].map(k => { if (!k) return el('i'); const b = el('button', { title: PLACES[k], className: q.x == null && q.y == null && k === (q.place || { caption: conf().captionPlace, text: 'center', image: 'topRight' }[q.kind]) ? 'on' : '', onclick: () => up({ place: k, resetPosition: true }) }); b.setAttribute('aria-label', PLACES[k]); return b; }));
    out.push(section('자리', spot, q.x != null || q.y != null ? btn('기본 위치로', () => up({ resetPosition: true })) : hint('미리보기에서 직접 끌어 옮길 수도 있습니다.')));
  }
  out.push(section(null, el('div', { className: 'two' }, rev ? null : btn('복제', dupSel), btn('지우기', removeSel, 'bad'))));
  return out;
}
function clipProps(c) {
  const up = a => run('edit_clip', { id: c.id, ...a }, true), n = st.clips.length, inFile = () => c.fileStart + now - c.start;
  return [section('영상', el('div', { className: 'file' }, c.blank ? null : thumb(c.path), el('div', {}, c.name, el('small', { textContent: `${c.index + 1}번째 · ${(c.end - c.start).toFixed(1)}초` }))), el('div', { className: 'two' }, btn('◀ 앞으로', () => run('move_clip', { id: c.id, index: c.index - 1 }, true), '', !c.index), btn('뒤로 ▶', () => run('move_clip', { id: c.id, index: c.index + 1 }, true), '', c.index === n - 1))),
    section('파일에서 쓰는 구간', nudge('시작', c.fileStart, v => up({ fileStart: clamp(v, 0, c.fileEnd - .1) }), inFile), nudge('끝', c.fileEnd, v => up({ fileEnd: v }), inFile), hint('타임라인의 영상 막대 양 끝을 끌어도 됩니다. 막대 가운데를 끌면 순서가 바뀝니다.')),
    c.blank ? null : section('소리', slider('크기', c.volume, 0, 2, .05, v => up({ volume: v })), voiceMore()),
    c.face ? section('얼굴 영상', el('div', { className: 'file' }, thumb(c.face), el('div', {}, base(c.face))), offset('싱크', c.faceOffset, v => up({ faceOffset: v })), btn('얼굴 빼기', () => run('drop_face', { path: c.face }))) : null,
    section(null, el('div', { className: 'two' }, btn('다른 파일로 바꾸기…', async () => { const f = await pickFiles('바꿀 영상을 고르세요', ['video']); if (f[0]) run('replace_clip', { id: c.id, path: f[0] }, true); }), btn('복제', dupSel), btn('지우기', removeSel, 'bad')))];
}
/** 목소리 다듬기는 왼쪽의 한곳에 둔다. 고른 것에만 걸린다 */
const voiceMore = () => btn('목소리 다듬기·효과…', () => go('voice'));
const offset = (label, v, f) => line(label, el('span', { className: 'num', textContent: `${v > 0 ? '+' : ''}${Math.round(v * 1000)}ms` }), tool('minus', '한 프레임 늦추기', () => f(v - 1 / 30), { size: 12 }), tool('plus', '한 프레임 앞당기기', () => f(v + 1 / 30), { size: 12 }));
const syncProps = () => proj().facePath ? section('싱크', offset('얼굴 영상', st.syncOffset, v => run('set_sync_offset', { seconds: v }, true)), btn('자동으로 맞추기', () => run('auto_improve', { features: ['sync'] }))) : null;
function faceProps() {
  const s = conf(); if (!st.clips.some(c => c.face)) return null;
  return section('얼굴', lacks('matte') ? hint('얼굴 배경 지우기는 윈도우에서 아직 쓸 수 없습니다. 얼굴은 네모 그대로 나옵니다.') : toggleBox('배경 지우기', s.removeBackground, v => setConf('removeBackground', v)), toggleBox('좌우 반전', s.faceFlip, v => setConf('faceFlip', v)), line('기본 구성', chips(LAYOUT, s.defaultLayout, v => setConf('defaultLayout', v))), line('위치', chips({ l: '왼쪽', r: '오른쪽' }, s.pipX != null ? '' : s.pipLeft ? 'l' : 'r', v => setConf('pipLeft', v === 'l'))), slider('크기', s.pipScale, .1, .9, .01, v => setConf('pipScale', v)), hint(s.pipX == null ? '미리보기에서 얼굴을 끌면 원하는 자리로 옮기고, 모서리를 끌면 크기가 바뀝니다.' : '끌어 옮긴 자리에 있습니다. 왼쪽·오른쪽을 누르면 구석으로 돌아갑니다.'));
}
function silenceProps() {
  const s = conf();
  return section('무음 자르기', slider('최소 길이', s.silenceMin, .4, 4, .1, v => setConf('silenceMin', v), v => v.toFixed(1) + '초'), slider('앞뒤 여유', s.silencePad, 0, .8, .05, v => setConf('silencePad', v), v => v.toFixed(2) + '초'), slider('소리 기준', s.silenceThresholdDB ?? 0, -60, 0, 1, v => setConf('silenceThresholdDB', v), v => v ? v + 'dB' : '자동'), toggleBox('화면이 움직이면 남기기', s.keepActiveSilence, v => setConf('keepActiveSilence', v)), btn('무음 다시 찾기', () => run('auto_improve', { features: ['silence'] })));
}
function projectProps() {
  const c = st.canvas, shape = !proj().canvas ? 'original' : c[0] === c[1] ? 'square' : c[0] > c[1] ? 'wide' : 'tall', col = el('input', { type: 'color', value: st.background.toLowerCase(), onchange: e => run('set_project', { background: e.target.value }, true) });
  col.setAttribute('aria-label', '배경색');
  return [section('프로젝트', line('모양', chips(st.standalone ? SHAPES : { original: '원본', ...SHAPES }, shape, v => run('set_project', { shape: v }, true))), proj().canvas ? line('다른 모양 영상', chips(FILLS, fillName(conf().fill || 0), v => setConf('fill', FILL[v]))) : null, line('크기', el('span', { className: 'num', textContent: `${c[0]} × ${c[1]} · 초당 30장` })), row('배경색', col), line('결과 길이', el('span', { className: 'num', textContent: mmss(st.outputDuration) }))), faceProps(), section('자막 모양', ...captionLook(conf())), st.clips.length ? silenceProps() : null, syncProps()];
}
function laneProps(l) {
  const L = LANES[l];
  if (l === 'face') return [faceProps()];
  if (l === 'clip') return [section('이어 붙이기', btn('뒤에 영상 붙이기…', () => addVideos(), 'main'), hint(`영상 줄의 막대를 눌러 고르고, 끌어서 순서를 바꿉니다. ${keyName('split')}로 재생 위치에서 나누고, ${keyName('copy')}·${keyName('paste')}로 복사해 붙입니다.`))];
  if (l === 'video') return [silenceProps(), syncProps(), ...PANELS.trans()];
  if (!L.kind) return PANELS.audio();
  const items = proj().proposals.filter(q => q.kind === L.kind);
  return [section(`${L.name} ${items.length}개`, l === 'caption' ? btn(items.length ? '자동 자막 다시 만들기' : '자동 자막 만들기', () => hear('auto_captions'), 'main') : null, items.some(q => q.x != null || q.y != null) ? btn('끌어 옮긴 위치를 모두 기본으로', () => run('reset_positions', { kind: L.kind })) : null, items.length ? btn('이 줄 모두 지우기', () => confirmBox(`${L.name} ${items.length}개를 모두 지울까요?`, `${keyName('undo')}로 되돌릴 수 있습니다.`, '모두 지우기', () => run('clear_kind', { kind: L.kind })), 'bad') : hint('왼쪽 위 패널에서 눌러 추가하세요.')), l === 'caption' ? section('자막 모양', ...captionLook(conf())) : null];
}
