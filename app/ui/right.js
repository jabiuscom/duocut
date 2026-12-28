'use strict';
// 오른쪽 패널. 고른 것의 속성, 아무것도 고르지 않았으면 프로젝트 전체의 설정.
let rightKey = '';
function drawRight() {
  if (!st.open) return;
  const box = $('right'), who = JSON.stringify(sel), key = JSON.stringify([sel, item(), clip(), conf(), st.canvas, st.background, st.name, st.syncOffset, st.clips?.map(c => c.cameras), proj().scenes?.length, st.outputDuration, sel.lane && proj().proposals.length, clip() && proj().proposals.filter(q => q.kind === 'speed'), !clip() && (!item() || item().kind === 'layout') && segAt(now) && [lookOf(segAt(now)), srcSpan(), clipAt(now)?.id]]);
  if (key === rightKey) return;
  // 글을 쓰거나 막대를 끄는 동안에는 다시 그리지 않는다. 다른 것을 골랐으면 그린다.
  if (who === box.dataset.who && box.contains(document.activeElement) && document.activeElement.matches('textarea,input:not([type=checkbox])')) return;
  const same = who === box.dataset.who, top = same ? box.scrollTop : 0;
  rightKey = key; box.dataset.who = who;
  const body = item() ? itemProps(item()) : clip() ? clipProps(clip()) : sel.lane ? laneProps(sel.lane) : projectProps();
  const name = item() ? KIND[item().kind] : clip() ? tx('영상') : sel.lane ? laneOf(sel.lane)?.name : tx('프로젝트');
  swap(box, el('div', { className: 'who' }, el('b', { textContent: name }), el('span', { className: 'gap' }), Object.keys(sel).length ? tool('close', tx('선택 풀기 (Esc)'), () => select({})) : null), ...body.filter(Boolean));
  box.scrollTop = top;
}
const freshRight = () => { rightKey = ''; drawRight(); };
$('right').addEventListener('focusout', e => { if (e.target.matches('textarea,input')) setTimeout(() => calm(freshRight), 0); });

/** here: 재생 위치를 그 값의 시간으로 (영상이 쓰는 구간은 파일 안의 시간이다) */
const nudge = (label, t, f, here = () => now, step = .1) => line(label, el('span', { className: 'num', textContent: mmss(t) }), tool('minus', step + tx('초 앞으로'), () => f(t - step), { size: 12 }), tool('plus', step + tx('초 뒤로'), () => f(t + step), { size: 12 }), tool('here', tx('재생 위치로 맞춤'), () => f(here()), { size: 12 }));
const PACE_HINT = '목소리의 높낮이는 그대로 두고 빠르기만 바꿉니다. 자막과 얼굴도 함께 따라가고, 따로 넣은 소리와 음악은 원래 빠르기로 나옵니다.';
function itemProps(q) {
  const up = a => run('update_layer', { id: q.id, ...a }, true), rev = ['sync', 'cut', 'layout'].includes(q.kind), out = [];
  if (rev) out.push(section(tx('제안'), hint(told(q.note) || tx('직접 넣은 것입니다.')), chips({ accepted: tx('승인'), pending: tx('대기'), rejected: tx('거절') }, q.status, v => run('review_proposals', { action: { accepted: 'accept', pending: 'pending', rejected: 'reject' }[v], ids: [q.id] }, true))));
  if (q.kind === 'layout') out.push(...layoutProps(q, up));
  if (q.kind === 'sync') out.push(syncProps());
  else out.push(section(tx('시간'), nudge(tx('시작'), q.start, v => up({ start: v })), nudge(tx('끝'), q.end, v => up({ end: v })), line(tx('길이'), el('span', { className: 'num', textContent: (q.end - q.start).toFixed(1) + tx('초') })),
    rev || q.kind === 'sound' || q.kind === 'speed' ? null : slider(tx('나타남·사라짐'), q.fade ?? (q.kind === 'image' ? .2 : q.effect === 'zoom' ? .4 : .25), 0, 2, .05, v => up({ fade: v }), v => v ? v.toFixed(2) + tx('초') : tx('바로'))));
  if (q.text != null) out.push(section(tx('글자'), el('textarea', { rows: 3, value: q.text, maxLength: 300, oninput: (send => e => { if (e.target.value.trim()) send({ text: e.target.value }); })(pump(a => invoke('tool', { name: 'update_layer', args: { id: q.id, ...a } }))) }), hint(tx('강조할 말은 *별표*로 감싸세요. 예: 오늘은 *무료*입니다'))));
  if (q.kind === 'caption' || q.kind === 'text') out.push(section(tx('모양'), styleSwatches(q.style, conf().captionAccent, v => up({ style: v }), tx('전체 설정')), slider(tx('크기'), q.scale ?? 1, .3, 3, .05, v => up({ scale: v }))));
  if (q.kind === 'effect') out.push(section(tx('효과'), chips(EFFECT, q.effect, v => up({ effect: v })), q.effect === 'zoom' ? slider(tx('배율'), q.scale ?? 1.3, 1.05, 3, .05, v => up({ scale: v }), v => v.toFixed(2) + tx('배')) : null));
  if (q.kind === 'speed') out.push(section(tx('속도'), paceChips(q.scale ?? 1), slider(tx('배율'), q.scale ?? 1, .25, 8, .05, v => up({ scale: v }), times), toggleBox(tx('이 구간의 소리 끄기'), q.volume === 0, v => up({ volume: v ? 0 : 1 })), hint(tx(PACE_HINT))));
  if (q.kind === 'image') out.push(section(tx('그림'), el('div', { className: 'file' }, thumb(q.path), el('div', { title: base(q.path) }, called(q.path))), slider(tx('크기'), q.scale ?? .15, .05, 1, .01, v => up({ scale: v })), btn(tx('다른 파일로 바꾸기…'), async () => { const f = await pickFiles(tx('바꿀 파일을 고르세요'), ['image', 'video']); if (f[0]) up({ path: f[0] }); })));
  if (q.kind === 'sound') out.push(section(tx('소리'), el('div', { className: 'file' }, icon('sound', 18), el('div', { title: base(q.path) }, called(q.path))), slider(tx('소리 크기'), q.volume ?? 1, 0, 2, .05, v => up({ volume: v })), hint(tx('시작한 자리부터 끊기지 않고 나옵니다. 뒤에 잘린 구간이 있어도 소리는 이어집니다.'))), voiceMore());
  if (['caption', 'text', 'image'].includes(q.kind)) {
    const spot = el('div', { className: 'spots' }, ['topLeft', 'top', 'topRight', null, 'center', null, 'bottomLeft', 'bottom', 'bottomRight'].map(k => { if (!k) return el('i'); const b = el('button', { title: PLACES[k], className: q.x == null && q.y == null && k === (q.place || { caption: conf().captionPlace, text: 'center', image: 'topRight' }[q.kind]) ? 'on' : '', onclick: () => up({ place: k, resetPosition: true }) }); b.setAttribute('aria-label', PLACES[k]); return b; }));
    out.push(section(tx('자리'), spot, q.x != null || q.y != null ? btn(tx('기본 위치로'), () => up({ resetPosition: true })) : hint(tx('미리보기에서 직접 끌어 옮길 수도 있습니다.'))));
  }
  out.push(section(null, el('div', { className: 'two' }, rev ? null : btn(tx('복제'), dupSel), btn(tx('지우기'), removeSel, 'bad'))));
  return out;
}
function clipProps(c) {
  const up = a => run('edit_clip', { id: c.id, ...a }, true), n = st.clips.length, inFile = () => c.fileStart + now - c.start;
  return [section(tx('영상'), el('div', { className: 'file' }, c.blank ? null : thumb(c.path), el('div', {}, c.name, el('small', { textContent: tx`${c.index + 1}번째 · ${(c.end - c.start).toFixed(1)}초` }))), el('div', { className: 'two' }, btn(tx('◀ 앞으로'), () => run('move_clip', { id: c.id, index: c.index - 1 }, true), '', !c.index), btn(tx('뒤로 ▶'), () => run('move_clip', { id: c.id, index: c.index + 1 }, true), '', c.index === n - 1))),
    section(tx('파일에서 쓰는 구간'), nudge(tx('시작'), c.fileStart, v => up({ fileStart: clamp(v, 0, c.fileEnd - .1) }), inFile), nudge(tx('끝'), c.fileEnd, v => up({ fileEnd: v }), inFile), hint(tx('타임라인의 영상 막대 양 끝을 끌어도 됩니다. 막대 가운데를 끌면 순서가 바뀝니다.'))),
    c.blank ? null : section(tx('속도'), paceChips(paceAt((c.start + c.end) / 2)?.scale ?? 1), hint(tx(PACE_HINT))),
    c.blank ? null : section(tx('소리'), slider(tx('소리 크기'), c.volume, 0, 2, .05, v => up({ volume: v })), voiceMore()),
    c.face ? section(tx('얼굴 영상'), el('div', { className: 'file' }, thumb(c.face), el('div', {}, base(c.face))), offset(tx('싱크'), c.faceOffset, v => up({ faceOffset: v })), btn(tx('얼굴 빼기'), () => run('drop_face', { path: c.face }))) : null,
    c.blank ? null : section(tx('함께 찍은 소스'), c.cameras.filter(m => m.number).map(m => el('div', { className: 'srcrow' },
        el('div', { className: 'file' }, thumb(m.path), el('div', { title: base(m.path) }, srcName(c, m.number), el('small', { textContent: base(m.path) })), el('input', { type: 'number', className: 'camsync', step: .01, min: -10, max: 10, value: +m.offset.toFixed(3), title: tx('싱크(초). 이 카메라가 늦게 나오면 값을 올립니다'), onkeydown: e => e.stopPropagation(), onchange: e => { const v = parseFloat(e.target.value); if (Number.isFinite(v)) run('set_camera_offset', { clip: c.id, cam: m.number, seconds: v }); } })),
        el('div', { className: 'srcopt' }, btn(tx('이름…'), () => askText(tx('소스의 이름'), m.name || '', v => run('edit_camera', { clip: c.id, cam: m.number, name: v }, true))), Object.assign(toggleBox(tx('화면 영상'), !!m.screen, v => run('edit_camera', { clip: c.id, cam: m.number, screen: v }, true)), { title: tx('다른 모니터를 찍은 영상이면 켭니다. 배경을 지우거나 좌우로 뒤집지 않습니다') }), btn(tx('빼기'), () => run('remove_camera', { clip: c.id, cam: m.number }))))),
      btn(tx('카메라 추가…'), async () => { const f = await pickFiles(tx('함께 찍은 카메라 영상을 고르세요'), ['video']); if (f[0]) run('add_camera', { clip: c.id, path: f[0] }); }, '', c.cameras.filter(m => m.number).length >= 8), c.cameras.length > 1 ? hint(tx('어느 소스를 보여 줄지는 미리보기 아래의 장면과 소스에서 구간마다 고릅니다.')) : null),
    section(null, el('div', { className: 'two' }, btn(tx('다른 파일로 바꾸기…'), async () => { const f = await pickFiles(tx('바꿀 영상을 고르세요'), ['video']); if (f[0]) run('replace_clip', { id: c.id, path: f[0] }, true); }), btn(tx('복제'), dupSel), btn(tx('지우기'), removeSel, 'bad')))];
}
/** 목소리 다듬기는 왼쪽의 한곳에 둔다. 고른 것에만 걸린다 */
const voiceMore = () => btn(tx('목소리 다듬기·효과…'), () => go('voice'));
const offset = (label, v, f) => line(label, el('span', { className: 'num', textContent: `${v > 0 ? '+' : ''}${Math.round(v * 1000)}ms` }), tool('minus', tx('한 프레임 늦추기'), () => f(v - 1 / 30), { size: 12 }), tool('plus', tx('한 프레임 앞당기기'), () => f(v + 1 / 30), { size: 12 }));
const syncProps = () => proj().facePath ? section(tx('싱크'), offset(tx('얼굴 영상'), st.syncOffset, v => run('set_sync_offset', { seconds: v }, true)), btn(tx('자동으로 맞추기'), () => run('auto_improve', { features: ['sync'] }))) : null;
function faceProps() {
  const s = conf(); if (!st.clips.some(c => c.cameras.length)) return null;
  return section(tx('얼굴'), lacks('matte') ? hint(tx('얼굴 배경 지우기는 윈도우에서 아직 쓸 수 없습니다. 얼굴은 네모 그대로 나옵니다.')) : toggleBox(tx('배경 지우기'), s.removeBackground, v => setConf('removeBackground', v)), toggleBox(tx('좌우 반전'), s.faceFlip, v => setConf('faceFlip', v)), line(tx('기본 구성'), chips(LAYOUT, s.defaultLayout, v => setConf('defaultLayout', v))), line(tx('위치'), chips({ l: tx('왼쪽'), r: tx('오른쪽') }, s.pipX != null ? '' : s.pipLeft ? 'l' : 'r', v => setConf('pipLeft', v === 'l'))), slider(tx('크기'), s.pipScale, .1, .9, .01, v => setConf('pipScale', v)), hint(s.pipX == null ? tx('미리보기에서 얼굴을 끌면 원하는 자리로 옮기고, 모서리를 끌면 크기가 바뀝니다.') : tx('끌어 옮긴 자리에 있습니다. 왼쪽·오른쪽을 누르면 구석으로 돌아갑니다.')));
}
function silenceProps() {
  const s = conf();
  return section(tx('무음 자르기'), slider(tx('최소 길이'), s.silenceMin, .4, 4, .1, v => setConf('silenceMin', v), v => v.toFixed(1) + tx('초')), slider(tx('앞뒤 여유'), s.silencePad, 0, .8, .05, v => setConf('silencePad', v), v => v.toFixed(2) + tx('초')), slider(tx('소리 기준'), s.silenceThresholdDB ?? 0, -60, 0, 1, v => setConf('silenceThresholdDB', v), v => v ? v + 'dB' : tx('자동')), toggleBox(tx('화면이 움직이면 남기기'), s.keepActiveSilence, v => setConf('keepActiveSilence', v)), btn(tx('무음 다시 찾기'), () => run('auto_improve', { features: ['silence'] })));
}
function projectProps() {
  const c = st.canvas, shape = !proj().canvas ? 'original' : c[0] === c[1] ? 'square' : c[0] > c[1] ? 'wide' : 'tall', col = el('input', { type: 'color', value: st.background.toLowerCase(), onchange: e => run('set_project', { background: e.target.value }, true) });
  col.setAttribute('aria-label', tx('배경색'));
  // 가로·정사각·세로는 1080이 본디 크기라서 '원본'을 따로 두지 않는다.
  const FINE = { '1080p': '1080p', '4k': '4K' }, base = proj().canvas, own = !base || Math.min(...base) !== 1080, up = proj().quality === 2160, fine = up ? '4k' : proj().quality || !own ? '1080p' : 'original';
  return [section(tx('프로젝트'), line(tx('화면 비율'), chips(st.standalone ? SHAPES : { original: tx('원본'), ...SHAPES }, shape, v => run('set_project', { shape: v }, true))), proj().canvas ? line(tx('다른 모양 영상'), chips(FILLS, fillName(conf().fill || 0), v => setConf('fill', FILL[v]))) : null, line(tx('해상도'), chips(own ? { original: tx('원본'), ...FINE } : FINE, fine, v => run('set_project', { quality: v }, true))), up ? hint(tx('4K로 내보내면 글자는 또렷해지지만, 작게 찍은 영상이 더 선명해지지는 않습니다. 내보내는 시간도 길어집니다.')) : null, line(tx('크기'), el('span', { className: 'num', textContent: tx`${c[0]} × ${c[1]} · 초당 30장` })), row(tx('배경색'), col), line(tx('결과 길이'), el('span', { className: 'num', textContent: mmss(st.outputDuration) }))), srcLanes() ? srcSection() : null, faceProps(), section(tx('자막 모양'), ...captionLook(conf())), st.clips.length ? silenceProps() : null, syncProps()];
}
function laneProps(l) {
  const L = laneOf(l);
  if (l === 'face' || L.src !== undefined) return [srcSection(), faceProps()];
  if (l === 'clip') return [section(tx('이어 붙이기'), btn(tx('뒤에 영상 붙이기…'), () => addVideos(), 'main'), hint(tx`영상 줄의 막대를 눌러 고르고, 끌어서 순서를 바꿉니다. ${keyName('split')}로 재생 위치에서 나누고, ${keyName('copy')}·${keyName('paste')}로 복사해 붙입니다.`))];
  if (l === 'video') return [silenceProps(), syncProps(), ...PANELS.trans()];
  if (!L.kind) return PANELS.audio();
  const items = proj().proposals.filter(q => q.kind === L.kind);
  return [section(tx`${L.name} ${items.length}개`, l === 'caption' ? btn(items.length ? tx('자동 자막 다시 만들기') : tx('자동 자막 만들기'), () => hear('auto_captions'), 'main') : null, items.some(q => q.x != null || q.y != null) ? btn(tx('끌어 옮긴 위치를 모두 기본으로'), () => run('reset_positions', { kind: L.kind })) : null, items.length ? btn(tx('이 줄 모두 지우기'), () => confirmBox(tx`${L.name} ${items.length}개를 모두 지울까요?`, tx`${keyName('undo')}로 되돌릴 수 있습니다.`, tx('모두 지우기'), () => run('clear_kind', { kind: L.kind })), 'bad') : hint(tx('왼쪽 위 패널에서 눌러 추가하세요.'))), l === 'caption' ? section(tx('자막 모양'), ...captionLook(conf())) : null];
}
