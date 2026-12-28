'use strict';
// 왼쪽 패널. 넣을 것을 고르는 곳.
const TABS = { media: [tx('미디어'), 'media'], asset: [tx('에셋'), 'asset'], chat: ['AI', 'ai'], make: [tx('만들기'), 'make'], fix: [tx('개선'), 'fix'], text: [tx('텍스트'), 'text'], script: [tx('대본'), 'script'], caption: [tx('자막'), 'caption'], effect: [tx('효과'), 'effect'], trans: [tx('전환'), 'trans'], audio: [tx('오디오'), 'audio'], voice: [tx('목소리'), 'mic'], post: [tx('올리기'), 'out'] };
/** 글이 긴 언어에서는 탭 이름이 서로 겹친다. 한 줄에 안 들어가면 두 줄로 놓는다. */
let tabsWide = 0;
const fitTabs = () => { const t = $('tabs'), w = t.clientWidth; if (!w || !t.childElementCount || w === tabsWide) return; tabsWide = w; t.classList.remove('rows'); t.classList.toggle('rows', [...t.children].some(b => b.lastChild.offsetWidth > b.clientWidth - 2)); };
new ResizeObserver(fitTabs).observe($('tabs'));
let leftKey = '', wordKey = null;
function go(t) { tab = t; leftKey = ''; if (st.open) drawLeft(); }
function drawLeft() {
  if (!$('tabs').childElementCount) for (const [k, [n, i]] of Object.entries(TABS)) $('tabs').append(el('button', { id: 'tab-' + k, onclick: () => go(k), role: 'tab' }, icon(i, 17), el('span', { textContent: n })));
  for (const k in TABS) { $('tab-' + k).classList.toggle('on', k === tab); $('tab-' + k).setAttribute('aria-selected', k === tab); }
  const p = proj(), s = conf(), key = JSON.stringify([tab, p.screenPath, { media: [st.clips.map(c => c.id + c.name), p.rank], asset: [s.introPath, s.outroPath], fix: [p.proposals.filter(q => ['sync', 'cut', 'layout'].includes(q.kind)), sel.item, s.silenceMin, s.keepActiveSilence], script: [st.tokens, st.hasWords, st.language, jobOf('speech')?.ready], chat: [], caption: [s, p.proposals.filter(q => q.kind === 'caption'), sel.item, st.language, jobOf('speech')?.ready], effect: [], trans: [s.layoutTransition, s.cutStyle], audio: [s.musicPath, s.micVolume, s.systemVolume, s.musicVolume, s.swapAudio, s.musicDuck, !!media?.wave2?.length], voice: [sel.clip, sel.item, st.busy, st.clips.map(c => [c.id, c.voice, c.voiceOff]), p.proposals.filter(q => q.kind === 'sound').map(q => q.voice || q.id), p.proposals.filter(q => q.kind === 'caption').length, s.musicPath, s.musicDuck, fresh('script', p.script)], post: [freshPost(p), st.export?.last, st.busy, st.canvas, st.outputDuration, p.proposals.filter(q => q.kind === 'caption' || q.kind === 'text').length, marked()] }[tab]]);
  const box = $('panel');
  undoAI.hidden = !st.canUndoAI;
  if (key === leftKey) return;
  if (tab === box.dataset.tab && box.contains(document.activeElement) && document.activeElement.matches('input:not([type=checkbox]),textarea')) return;   // 쓰는 중이거나 끄는 중이면 그대로 둔다
  leftKey = key;
  const top = tab === box.dataset.tab ? box.scrollTop : 0;
  box.dataset.tab = tab; box.className = 'scroll ' + tab;
  swap(box, ...(tab === 'chat' ? [chatPanel()] : tab === 'make' ? [makePanel()] : PANELS[tab]().filter(Boolean)));
  box.scrollTop = top;
  if (tab === 'script') { paintWords(); nowWord(); }
}
const freshLeft = () => st.open && drawLeft();
$('panel').addEventListener('focusout', () => setTimeout(() => calm(freshLeft), 0));
const card = (path, name, sub, f, more) => el('div', { className: 'card' }, el('button', { className: 'face', onclick: f, title: name }, path ? thumb(path) : icon('sound', 22), el('span', { textContent: name }), sub ? el('small', { textContent: sub }) : null), more);

const putFile = async (path, kind) => {
  if (kind === 'sound') { const id = idOf(await run('add_sound', { path, at: now })); return after(id); }
  after(idOf(await run('add_image', { path, ...(marked() ? { start: marked()[0], end: marked()[1] } : { start: now }) })));
};
const after = async id => { if (id) { await refresh(); select({ item: id }); } };
const addVideos = async at => { const v = await pickFiles(tx('붙일 영상을 고르세요'), ['video'], true); if (v.length) run('add_clips', { paths: v, ...(at != null ? { at } : {}) }); };
function blankMaker() {
  let c = '#101014'; const n = el('input', { type: 'number', min: .5, max: 600, step: .5, value: 3 }), custom = el('input', { type: 'color', value: '#335577', title: tx('다른 색'), onchange: () => pickC(custom.value.toUpperCase()) }), sw = Object.entries(BLANKS).map(([k, v]) => { const b = el('button', { className: 'swatch', title: v, onclick: () => pickC(k) }); b.style.background = k; b.dataset.c = k; b.setAttribute('aria-label', v); return b; });
  const pickC = k => { c = k; sw.forEach(b => b.classList.toggle('on', b.dataset.c === k)); custom.classList.toggle('on', !BLANKS[k]); }; pickC(c);
  return [line(tx('색'), el('div', { className: 'swatches' }, sw, custom)), line(tx('길이(초)'), n), el('div', { className: 'two' }, btn(tx('뒤에 넣기'), () => run('add_blank', { seconds: +n.value || 3, color: c })), btn(tx('여기에 넣기'), () => run('add_blank', { seconds: +n.value || 3, color: c, at: now })))];
}

const PANELS = {
  media() {
    const rec = el('div', { className: 'list' });
    recordings().then(h => rec.replaceChildren(...[...h.recordings.map(r => el('div', { className: 'file' }, thumb(r.screen), el('div', {}, r.name, el('small', { textContent: [r.face ? tx('얼굴 영상 있음') : tx('영상 하나'), r.folder].filter(Boolean).join(' · ') })), btn(tx('붙이기'), () => run('add_clip', r.face ? { path: r.screen, face: r.face } : { path: r.screen })))), h.folderMissing ? hint(noFolder(h.folder)) : !h.recordings.length && hint(tx('녹화 폴더에 영상이 없습니다.')), (h.more || h.folders) && hint(tx("오래된 녹화는 빠져 있습니다. 위의 '뒤에 붙이기…'에서 직접 고를 수 있습니다."))].filter(Boolean))).catch(() => {});
    return [section(tx('영상 이어 붙이기'), el('div', { className: 'two' }, btn(tx('뒤에 붙이기…'), () => addVideos(), 'main'), btn(tx('여기에 끼우기…'), () => addVideos(now))), hint(tx('파일을 타임라인에 끌어다 놓아도 됩니다. 영상 줄에 놓으면 이어 붙고, 다른 곳에 놓으면 위에 얹힙니다.'))),
      section(tx('순위 쇼츠'), el('div', { className: 'two' }, proj().rank ? btn(tx('이 순위 고치기…'), () => rankBox(proj().rank), 'main') : null, btn(tx('새로 만들기…'), () => rankBox())), hint(tx('영상 여러 개를 한꺼번에 넣고 순위를 정하면, 제목과 순위표가 든 세로 영상을 만듭니다.'))),
      section(tx('위에 얹기'), el('div', { className: 'two' }, btn(tx('그림·영상…'), async () => { const v = await pickFiles(tx('얹을 그림이나 영상을 고르세요'), ['image', 'video']); if (v[0]) putFile(v[0], 'image'); }), btn(tx('소리…'), async () => { const v = await pickFiles(tx('소리 파일을 고르세요'), ['sound']); if (v[0]) putFile(v[0], 'sound'); }))),
      section(tx('빈 화면'), ...blankMaker()), section(tx('녹화'), rec)];
  },
  asset() {
    const grid = el('div', { className: 'grid' }), end = (name, k) => { const v = conf()[k], choose = async () => { const f = await pickFiles(name + tx('로 쓸 영상을 고르세요'), ['video']); if (f[0]) { setConf(k, f[0]); invoke('tool', { name: 'keep', args: { paths: f } }).catch(() => {}); } }; return section(name, v ? el('div', { className: 'file' }, thumb(v), el('div', { title: base(v) }, called(v)), tool('play', tx('보기'), () => invoke('play_out', { time: k === 'introPath' ? 0 : -6 })), tool('close', tx('빼기'), () => setConf(k, ''))) : btn(name + tx(' 고르기…'), choose)); };
    let had = null; const load = () => invoke('assets').then(a => { const s = JSON.stringify(a); if (s === had) return; had = s; calm(() => grid.replaceChildren(...(a.length ? a.map(x => card(x.kind === 'sound' ? null : x.path, x.name, { video: tx('영상'), image: tx('그림'), sound: tx('소리') }[x.kind], () => putFile(x.path, x.kind), tool('dots', tx('더 보기'), e => menu(e.clientX, e.clientY, [[tx('위에 얹기'), () => putFile(x.path, x.kind)], x.kind === 'video' && [tx('영상으로 이어 붙이기'), () => run('add_clip', { path: x.path })], x.kind === 'video' && [tx('인트로로 쓰기'), () => setConf('introPath', x.path)], x.kind === 'video' && [tx('아웃트로로 쓰기'), () => setConf('outroPath', x.path)], x.kind === 'sound' && [tx('배경 음악으로 쓰기'), () => setConf('musicPath', x.path)], [tx('폴더에서 보기'), () => reveal(x.path)]])))) : [hint(tx('보관함이 비어 있습니다. 자주 쓰는 로고, 그림, 음악을 넣어 두세요.'))]))); }).catch(e => toast(String(e)));
    load(); PANELS.asset.load = load;
    return [end(tx('인트로'), 'introPath'), end(tx('아웃트로'), 'outroPath'), section(tx('보관함'), el('div', { className: 'two' }, btn(tx('추가…'), async () => { const v = await pickFiles(tx('보관함에 넣을 파일을 고르세요'), ['video', 'image', 'sound'], true); if (v.length) { await run('keep', { paths: v }); load(); } }), btn(tx('폴더 열기'), () => reveal('assets'))), hint(tx('누르면 재생 위치에 놓입니다.')), grid)];
  },
  fix() {
    const ps = proj().proposals.filter(p => ['sync', 'cut', 'layout'].includes(p.kind)).sort((a, b) => a.start - b.start), wait = ps.filter(p => p.status === 'pending');
    const list = PANELS.fix.only ? wait : ps, one = (f, t) => btn(t, () => f === 'cap' ? hear('auto_captions') : run('auto_improve', { features: [f] }));
    return [section(tx('자동 개선'), el('button', { className: 'main wide', textContent: tx('한 번에 다듬기'), onclick: () => run('auto_improve') }), el('div', { className: 'two' }, one('sync', tx('싱크')), one('silence', tx('무음 자르기')), one('layout', tx('화면 구성')), one('cap', tx('자막'))), hint(tx('싱크를 맞추고, 말 없는 곳을 자르고, 화면 구성을 제안합니다.')), toggleBox(tx('화면이 움직이면 남기기'), conf().keepActiveSilence, v => setConf('keepActiveSilence', v))),
      section(tx`제안 ${ps.length}개` + (wait.length ? tx` (대기 ${wait.length}개)` : ''), ps.length ? toggleBox(tx('대기만 보기'), !!PANELS.fix.only, v => { PANELS.fix.only = v; go('fix'); }) : hint(tx('아직 제안이 없습니다.')),
        takeLive('main wide'), liveWait().length ? hint(tx('촬영 중에 바꾼 장면은 승인해야 미리보기와 결과에 나옵니다.')) : null,
        ...list.map(p => el('div', { className: 'prop ' + p.status + (p.id === sel.item ? ' on' : ''), onclick: () => { select({ item: p.id }); if (p.kind !== 'sync') seek(Math.max(0, p.start - 1)); drawLeft(); } }, el('i', { className: 'dot ' + p.status }), el('div', {}, el('span', { textContent: p.kind === 'sync' ? tx('싱크 ') + (p.offset >= 0 ? '+' : '') + (p.offset || 0).toFixed(3) + tx('초') : `${mmss(p.start)} ~ ${mmss(p.end)} ${p.origin === 'live' && p.note ? p.note : p.kind === 'layout' ? LAYOUT[p.layout] : tx('자르기')}` }), el('small', { textContent: p.origin === 'live' ? p.status === 'accepted' && !p.start ? tx('촬영에서 온 장면') : tx('촬영 중에 바꾼 장면') : told(p.note) })),
          p.status !== 'accepted' ? tool('check', tx('승인'), e => { e.stopPropagation(); run('review_proposals', { action: 'accept', ids: [p.id] }, true); }) : null, p.status !== 'rejected' ? tool('close', tx('거절'), e => { e.stopPropagation(); run('review_proposals', { action: 'reject', ids: [p.id] }, true); }) : null)),
        wait.some(p => p.origin !== 'live') ? hint(tx('대기 중인 제안도 미리보기에 보입니다. 거절한 것만 빠집니다.')) : null, wait.length ? el('div', { className: 'two' }, btn(tx('모두 거절'), () => run('review_proposals', { action: 'reject' })), btn(tx('모두 승인'), () => run('review_proposals', { action: 'accept' }), 'main')) : null)];
  },
  text() {
    const t = (name, text, o) => el('button', { className: 'preset ' + (o.cls || ''), onclick: async () => after(idOf(await run('add_text', { kind: 'title', text, ...span(), ...o.a }, true))) }, name);
    return [section(tx('제목'), t(tx('큰 제목'), tx('제목'), { cls: 'big', a: { place: 'center', scale: 1.3 } }), t(tx('위쪽 제목'), tx('제목'), { a: { place: 'top' } }), t(tx('강조한 제목'), tx('이것이 *핵심*입니다'), { a: { place: 'center' } }), t(tx('왼쪽 아래 이름표'), tx('이름'), { cls: 'small', a: { place: 'bottomLeft', scale: .7 } })),
      section(tx('움직이는 글자'), btn(tx('모션 그래픽 만들기'), () => { made.kind = 'motion'; go('make'); }, 'wide')), hint(tx('표시한 구간이 있으면 그 구간에, 없으면 재생 위치부터 3초 동안 놓입니다. 미리보기에서 끌어 옮기고 모서리로 크기를 바꿉니다. *별표*로 감싸면 강조 색이 됩니다.')),
      section(tx('속도'), paceChips(null), hint(tx('눈금자를 끌어 구간을 표시하거나 타임라인의 영상을 고른 뒤 누르세요.')))];
  },
  script() {
    if (!st.hasWords) return [section(tx('대본으로 편집하기'), hint(tx('말한 내용을 글로 바꿔 보여 줍니다. 글을 지우면 그 말이 나오는 영상도 함께 잘립니다.')), spoken(), ...hearing(tx('대본 만들기'), 'make_transcript'))];
    const box = el('div', { id: 'words' }); let p = null, n = 99;
    st.tokens.forEach((t, i) => {
      if (n > 24 && t.word != null || !p) { p = el('p', {}, el('b', { textContent: mmss(t.start) })); box.append(p); n = 0; }
      const e = el('i', { textContent: t.word == null ? tx`(${t.text ? t.text + ' ' : ''}${(t.end - t.start).toFixed(1)}초)` : t.text, className: (t.cut ? 'cut ' : '') + (t.word == null ? 'pause' : '') });
      e.dataset.i = i; p.append(e, ' '); n++; if (t.word == null && t.end - t.start > .8) n = 99;
    });
    wireWords(box);
    return [section(null, btn(tx('이 대본으로 자막 만들기'), () => hear('auto_captions'), 'main wide'), spoken(), ...hearing(tx('대본 다시 만들기'), 'make_transcript', 'wide')), box, el('div', { id: 'wordbar', hidden: true }, el('span', { id: 'wordn' }), el('span', { className: 'gap' }), el('button', { id: 'wrestore', textContent: tx('되살리기'), onclick: () => run('restore_words', { ranges: wrange() }) }), el('button', { id: 'wcut', className: 'main', textContent: tx('지우기'), onclick: () => cutWords() }))];
  },
  caption() {
    const s = conf(), caps = proj().proposals.filter(p => p.kind === 'caption').sort((a, b) => a.start - b.start);
    return [section(tx('자동 자막'), ...(st.hasWords ? [btn(caps.length ? tx('대본으로 자막 다시 만들기') : tx('대본으로 자막 만들기'), () => hear('auto_captions'), 'main wide'), hint(tx('대본에서 고친 단어가 그대로 들어갑니다. 말소리를 다시 들으려면 대본 탭에서 대본을 다시 만드세요.'))] : [spoken(), ...hearing(tx('자막 만들기'), 'auto_captions')]), btn(tx('여기에 한 줄 넣기'), () => addText('caption'), 'wide')), section(tx('모양'), ...captionLook(s)),
      section(tx`자막 ${caps.length}개`, ...caps.map(c => el('div', { className: 'cap' + (c.id === sel.item ? ' on' : '') + (c.gone ? ' gone' : ''), title: c.gone ? tx('대본에서 지운 말이라 영상에 나오지 않습니다') : '' }, el('button', { textContent: mmss(c.start), title: tx('이 자막으로 가기'), onclick: () => { select({ item: c.id }); seek(c.start + .05); } }), el('input', { type: 'text', value: c.text, onkeydown: e => { if (e.key === 'Enter' && !e.isComposing) e.target.blur(); }, oninput: (send => e => { if (e.target.value.trim()) send(e.target.value); })(pump(text => invoke('tool', { name: 'update_layer', args: { id: c.id, text } }))) }), tool('close', tx('지우기'), () => run('remove_proposal', { id: c.id }, true)))))];
  },
  effect() {
    const d = { zoom: tx('화면을 크게 당깁니다'), mono: tx('색을 뺍니다'), vivid: tx('색을 진하게 합니다'), warm: tx('따뜻한 색으로 바꿉니다'), blur: tx('뒤 화면을 흐립니다') };
    return [section(tx('효과'), ...Object.entries(EFFECT).map(([k, v]) => el('button', { className: 'preset row2', onclick: async () => after(idOf(await run('add_effect', { effect: k, ...span() }, true))) }, el('i', { className: 'fx ' + k }), el('span', {}, v, el('small', { textContent: d[k] }))))), hint(tx('표시한 구간이 있으면 그 구간에, 없으면 재생 위치부터 3초 동안 걸립니다. 같은 구간에서 다른 효과를 누르면 바뀌고, 효과 줄에서 골라 지우면 없어집니다.'))];
  },
  trans() {
    const s = conf();
    return [section(tx('화면 구성이 바뀔 때'), slider(tx('움직이는 시간'), s.layoutTransition, 0, 1.5, .05, v => setConf('layoutTransition', v), v => v ? v.toFixed(2) + tx('초') : tx('바로')), hint(tx('얼굴이 커지고 작아질 때는 미끄러지듯 움직이고, 보여 줄 소스가 바뀔 때는 겹치며 넘어갑니다.'))), section(tx('자른 곳'), chips({ none: tx('그대로'), fade: tx('겹치기'), punch: tx('살짝 확대') }, s.cutStyle, v => setConf('cutStyle', v)), hint(tx('살짝 확대는 자른 곳마다 화면 크기를 번갈아 바꿔 끊긴 느낌을 줄입니다.')))];
  },
  audio() {
    const s = conf(), vol = (n, k, hi) => slider(n, s[k], 0, hi, .05, v => setConf(k, v));
    return [section(tx('녹화한 소리'), vol(tx('마이크'), 'micVolume', 2), media?.wave2?.length ? vol(tx('컴퓨터 소리'), 'systemVolume', 2) : null, media?.wave2?.length ? toggleBox(tx('마이크와 컴퓨터 소리 바꾸기'), !!s.swapAudio, v => setConf('swapAudio', v)) : null, media?.wave2?.length ? hint(tx('소리 트랙이 둘이면 1번을 마이크, 2번을 컴퓨터 소리로 봅니다. 반대로 녹화했으면 켜세요.')) : null), section(tx('배경 음악'), s.musicPath ? el('div', { className: 'file' }, icon('music', 18), el('div', { title: base(s.musicPath) }, called(s.musicPath)), tool('close', tx('빼기'), () => setConf('musicPath', ''))) : btn(tx('음악 파일 고르기…'), async () => { const f = await pickFiles(tx('배경 음악을 고르세요'), ['sound', 'video']); if (f[0]) setConf('musicPath', f[0]); }, 'wide'), s.musicPath ? vol(tx('음악 크기'), 'musicVolume', 1) : null, s.musicPath ? duckBox() : null, hint(tx('영상보다 짧으면 되풀이하고, 끝 2초에서 줄어듭니다.'))),
      section(tx('소리 넣기'), btn(tx('소리 파일 고르기…'), async () => { const f = await pickFiles(tx('소리 파일을 고르세요'), ['sound']); if (f[0]) putFile(f[0], 'sound'); }, 'wide'), el('div', { className: 'two' }, btn(tx('효과음 만들기'), () => { made.kind = 'sfx'; go('make'); }), btn(tx('음악 만들기'), () => { made.kind = 'music'; go('make'); }), btn(tx('목소리'), () => go('voice'))))];
  },
};
/** 받아쓸 말. 한 번 고르면 다음에도 그대로 쓴다 */
const LANGS = Object.fromEntries(['en-US', 'ko-KR', 'ja-JP', 'zh-CN', 'zh-TW', 'es-ES', 'pt-BR', 'fr-FR', 'de-DE', 'it-IT', 'ru-RU', 'tr-TR', 'id-ID', 'vi-VN'].map(k => [k, new Intl.DisplayNames([LANG], { type: 'language' }).of({ 'zh-CN': 'zh-Hans', 'zh-TW': 'zh-Hant', 'pt-BR': 'pt-BR' }[k] || k.slice(0, 2))]));
const spoken = () => line(tx('말하는 언어'), el('select', { onchange: e => invoke('set_language', { language: e.target.value }).catch(x => toast(String(x))) }, Object.entries({ ...(LANGS[st.language] ? {} : { [st.language]: st.language }), ...LANGS }).map(([k, n]) => el('option', { value: k, textContent: n, selected: k === st.language }))));
/** 말소리로 대본이나 자막을 만든다. 전에 만든 것이 있으면 고쳐 둔 글까지 바뀌므로 먼저 묻는다 */
function hear(name) {
  const caps = proj().proposals.filter(q => q.kind === 'caption' && q.origin === 'auto').length, cap = name === 'auto_captions', go = () => run(name);
  if (!(cap ? caps : st.hasWords)) return go();
  cap ? confirmBox(tx('자막을 다시 만들까요?'), tx`저절로 만든 자막 ${caps}개를 새로 만든 것으로 바꿉니다. 그 자막에서 고친 글과 시간도 사라집니다. 직접 넣은 자막은 그대로 둡니다.`, tx('다시 만들기'), go)
    : confirmBox(tx('대본을 다시 만들까요?'), tx('대본을 새로 만든 것으로 바꿉니다. 대본에서 고친 단어도 사라집니다. 잘라 낸 곳은 그대로 둡니다.'), tx('다시 만들기'), go);
}
/** 받아쓰는 단추. 고른 곳에 키가 없으면 단추 대신 넣으러 가는 길을 보여 준다 */
const hearing = (text, name, cls = 'main wide') => { const lack = jobOf('speech')?.ready; return lack ? [hint(tx`말소리를 글자로 바꾸려면 준비가 필요합니다. ${lack}.`), btn(tx('준비하러 가기'), () => settings('ai', 'speech'), cls)] : [btn(text, () => hear(name), cls)]; };
/** 자막 모양 고르기. 전체 설정과 왼쪽·오른쪽 패널이 함께 쓴다 */
function captionLook(s) {
  return [styleSwatches(s.captionStyle || (s.captionBox ? 'box' : 'plain'), s.captionAccent, v => setConf('captionStyle', v)), line(tx('강조 색'), accents(s.captionAccent, v => setConf('captionAccent', v))), slider(tx('크기'), s.captionSize, .6, 2, .05, v => setConf('captionSize', v)), line(tx('위치'), chips({ bottom: tx('아래'), center: tx('가운데'), top: tx('위') }, s.captionPlace, v => setConf('captionPlace', v))), hint(tx('따라 칠하기·말하는 단어·한 단어씩은 말하는 흐름에 맞춰 바뀝니다. 중요한 말은 *별표*로 감싸면 강조 색으로 나옵니다.'))];
}
const styleSwatches = (v, accent, f, none) => el('div', { className: 'styles' }, [...(none ? [['', none]] : []), ...Object.entries(STYLES)].map(([k, n]) => { const b = el('button', { className: 'style s-' + (k || 'none') + (k === (v || '') ? ' on' : ''), title: n, onclick: () => f(k) }, el('b', {}, k ? tx('가나') : tx('기본')), el('small', { textContent: n })); b.style.setProperty('--a', COLORS[accent]?.[1] || '#ffdb1a'); b.setAttribute('aria-pressed', k === (v || '')); return b; }));
const accents = (v, f) => el('div', { className: 'swatches' }, Object.entries(COLORS).map(([k, [n, c]]) => { const b = el('button', { className: 'swatch' + (k === v ? ' on' : ''), title: n, onclick: () => f(k) }); b.style.background = c; b.setAttribute('aria-label', n); return b; }));

// ── 대본: 낱말을 끌어 고르고 지우면 영상도 잘린다 ──
const wrange = () => [[Math.min(...pick), Math.max(...pick)]], cutWords = () => pick && run('cut_words', { ranges: wrange() });
const wordAt = e => { const x = document.elementFromPoint(e.clientX, e.clientY)?.closest('#words i'); return x ? +x.dataset.i : null; };
function paintWords() {
  const box = $('words'); if (!box) return;
  const [a, b] = pick ? wrange()[0] : [1, 0];
  box.querySelectorAll('i').forEach(e => e.classList.toggle('pick', +e.dataset.i >= a && +e.dataset.i <= b));
  $('wordbar').hidden = !pick;
  if (pick) { const x = st.tokens.slice(a, b + 1); $('wordn').textContent = tx`단어 ${x.filter(t => t.word != null).length}개 고름`; $('wcut').disabled = x.every(t => t.cut); $('wrestore').disabled = !x.some(t => t.cut); }
}
let nowEl = null;
function nowWord() {
  const box = $('words'); if (!box || !st.hasWords) return;
  const i = st.tokens.findIndex(t => now >= t.start && now < t.end), e = i < 0 ? null : box.querySelector(`i[data-i="${i}"]`);
  if (e === nowEl) return;
  nowEl?.classList.remove('now'); e?.classList.add('now'); nowEl = e;
  if (e && playing) e.scrollIntoView({ block: 'nearest' });
}
function wireWords(box) {
  let picking = false;
  const extend = e => { if (!picking || !pick) return; const i = wordAt(e); if (i != null && i !== pick[1]) { pick[1] = i; paintWords(); } };
  box.onpointerdown = e => {
    if (e.target.matches('input')) return;
    const i = wordAt(e);
    if (i == null) { pick = null; tell(); drawTools(); return paintWords(); }
    if (e.shiftKey && pick) pick[1] = i; else { const keep = [i, i]; select({}, true); pick = keep; drawRight(); }
    paintWords(); drawTools(); seek(st.tokens[i].start + .01); box.setPointerCapture(e.pointerId); picking = true;
  };
  box.onpointermove = extend; box.onpointerup = e => { extend(e); picking = false; tell(); }; box.onpointercancel = () => picking = false;
  box.ondblclick = e => {
    const i = wordAt(e), t = st.tokens?.[i]; if (!t || t.word == null) return;
    const x = box.querySelector(`i[data-i="${i}"]`), inp = el('input', { type: 'text', value: t.text }); inp.style.width = Math.max(60, x.offsetWidth + 40) + 'px';
    let done = false; const end = ok => { if (done) return; done = true; const v = inp.value.trim(); inp.replaceWith(x); if (ok && v && v !== t.text) run('fix_word', { index: i, was: t.text, text: v }); };
    inp.onblur = () => end(true); inp.onkeydown = k => { k.stopPropagation(); if (k.isComposing) return; if (k.key === 'Enter') end(true); if (k.key === 'Escape') end(false); };
    x.replaceWith(inp); inp.select();
  };
}
