'use strict';
// 왼쪽 패널의 '목소리'(목소리로 할 수 있는 일을 한곳에)와 '올리기'(올리기 전 준비).
let vinfo = null, tts = { voice: '', speed: 1, mute: false }, taking = null;
const loadVinfo = () => vinfo ? Promise.resolve(vinfo) : invoke('voice_options').then(v => { vinfo = v; if (['voice', 'post'].includes(tab)) go(tab); return v; }).catch(e => toast(String(e)));
/** 고른 것이 목소리가 든 영상이나 소리면 그것만, 아니면 모두 */
function voiceTarget() {
  const c = clip(), q = item();
  if (c && !c.blank) return { id: c.id, name: `고른 영상 (${c.name})`, now: c.voice, off: c.voiceOff };
  if (q?.kind === 'sound') return { id: q.id, name: `고른 소리 (${called(q.path)})`, now: q.voice };
  const all = st.clips.filter(c => !c.blank);
  return { id: null, name: '영상 전체', now: all.find(c => c.voice)?.voice, off: all.some(c => c.voiceOff), none: !all.length && !proj().proposals.some(q => q.kind === 'sound') };
}
const VOICES = { denoise: '잡음 줄이기', clear: '또렷하게', even: '크기 맞추기' };
/** 목소리 다듬기와 효과. 왼쪽 패널과 고른 것의 속성이 함께 쓴다 */
function voiceTools(t, title) {
  if (!vinfo) { loadVinfo(); return section(title, hint('불러오는 중…')); }
  const v = t.now || {}, off = !!st.busy, set = ch => { const a = { denoise: !!v.denoise, clear: !!v.clear, even: !!v.even, effect: v.effect || '', ...ch }; run('voice_effect', { ...(t.id ? { id: t.id } : {}), ...a }); };
  return section(title, t.off ? hint('바꿔 둔 목소리가 지금은 나오지 않습니다. 파일이 없어졌거나 말소리 트랙을 바꿨습니다.') : null, t.off ? btn('다시 적용', () => set({}), 'wide', off) : null,
    ...Object.entries(VOICES).map(([k, n]) => { const r = toggleBox(n, !!v[k], x => set({ [k]: x })); r.querySelector('input').disabled = off; return r; }),
    btn('한 번에 좋게', () => set({ denoise: true, clear: true, even: true }), 'main wide', off || v.denoise && v.clear && v.even),
    el('h3', { textContent: '목소리 효과' }), Object.assign(chips({ '': '원래대로', ...Object.fromEntries(vinfo.voice.effects) }, v.effect || '', k => set({ effect: k })), { inert: off }),
    hint('원래 파일은 그대로 있어서 언제든 되돌릴 수 있습니다. 긴 영상은 처음 한 번 계산하는 데 시간이 걸립니다.'));
}
function recordBox() {
  const box = el('div', { id: 'taking' }); drawTaking(box); return box;
}
function drawTaking(box = $('taking')) {
  if (!box) return;
  if (!taking) return box.replaceChildren(btn('녹음 시작', startTake, 'main wide'), hint('영상이 함께 재생됩니다. 보면서 말하면 그 자리에 들어갑니다. 영상 소리가 마이크에 들어가지 않게 이어폰을 쓰세요. 처음에는 맥이 마이크를 써도 되는지 묻습니다.'));
  box.replaceChildren(el('div', { className: 'file' }, el('i', { className: 'dot rejected' }), el('div', { id: 'taketime', textContent: '녹음 중 0:00' })), el('progress', { id: 'takelevel', max: 1, value: 0 }), el('div', { className: 'two' }, btn('버리기', () => endTake(false)), btn('마치고 넣기', () => endTake(true), 'main')));
}
async function startTake() {
  if (taking) return;
  taking = { at: now }; drawTaking();
  if (await run('record', {}, true) == null) { taking = null; return drawTaking(); }
  if (now < proj().duration - .1) invoke('play', { on: true });
  taking.timer = setInterval(async () => {
    const r = await invoke('recording').catch(() => null); if (!taking) return;
    if (!r) { clearInterval(taking.timer); return endTake(true); }   // 마이크가 빠졌다
    const t = $('taketime'); if (t) { t.textContent = `녹음 중 ${mmss(r[0])}`; $('takelevel').value = r[1]; }
  }, 200);
}
async function endTake(keep) {
  if (!taking) return; const t = taking; taking = null; clearInterval(t.timer); invoke('play', { on: false });
  const r = await run('record_stop', { at: t.at, keep }); drawTaking(); const id = idOf(r); if (id) after(id);
}
const duckBox = () => toggleBox('말할 때 줄이기', !!conf().musicDuck, v => setConf('musicDuck', v));
PANELS.voice = () => {
  const s = conf(), caps = proj().proposals.filter(q => q.kind === 'caption' && !q.gone).length, t = voiceTarget(), c = clip(), film = c && !c.blank ? c : st.clips.filter(c => !c.blank).length === 1 ? st.clips.find(c => !c.blank) : null;
  if (!vinfo) loadVinfo();
  const vs = vinfo?.voice.voices || [];
  return [t.none ? section('목소리 다듬기', hint('녹화나 소리를 넣으면 잡음을 줄이고 목소리를 바꿀 수 있습니다.')) : voiceTools(t, `목소리 다듬기 · ${t.name}`),
    section('내 목소리 녹음', lacks('record') ? hint('앱에서 바로 녹음하는 것은 윈도우에서 아직 되지 않습니다. 윈도우의 녹음기로 녹음한 파일을 끌어다 놓으세요.') : recordBox()),
    section('글을 목소리로', makePanel('voice')),
    section('자막을 목소리로', caps ? null : hint('자막이 있으면 자막마다 제자리에서 읽어 줍니다. 자막 탭에서 먼저 만들어 주세요.'),
      ...(caps ? [vs.length ? line('목소리', el('select', { onchange: e => tts.voice = e.target.value }, vs.map(v => el('option', { value: v, textContent: v, selected: v === tts.voice })))) : hint('이 컴퓨터에 한국어 목소리가 없습니다.'), slider('빠르기', tts.speed, .7, 1.6, .05, v => { tts.speed = v; }, v => v.toFixed(2) + '배'), toggleBox('원래 말 끄기', tts.mute, v => { tts.mute = v; }), btn(`자막 ${caps}개 읽어 넣기`, () => run('captions_to_voice', tts), 'main wide', !vs.length || !!st.busy), hint(MAC ? '맥의 목소리는 개인적으로만 쓸 수 있습니다. 공개하는 영상에는 직접 녹음하거나 위에서 Gemini나 ElevenLabs를 고르세요.' : '공개하는 영상에 써도 되는지 윈도우 사용권에 적혀 있지 않습니다. 확실히 하려면 직접 녹음하세요.')] : [])),
    section('소리만 꺼내기', btn('보관함에 소리 파일로 저장', () => run('extract_sound', { id: film.id }), 'wide', !film || !!st.busy), film ? null : hint('타임라인에서 영상을 하나 골라 주세요.')),
    s.musicPath ? section('배경 음악', duckBox(), hint('말하는 동안 음악을 줄이고, 말이 끝나면 되돌립니다.')) : null];
};

// ── 올리기 ──
let site = 'youtube', postRows = null, postKey = '';
const SITES = { youtube: '유튜브', shorts: '쇼츠', reels: '릴스', tiktok: '틱톡' }, OPEN = { youtube: 'youtubeUpload', shorts: 'youtubeUpload', reels: 'instagram', tiktok: 'tiktokUpload' };
/** 지금 편집이 그곳의 규칙에 맞는지 다시 본다 */
async function checkPost(loudness = false) {
  const of = site, r = await invoke('tool', { name: 'check_post', args: { place: of, loudness } }).then(JSON.parse).catch(e => { toast(String(e)); return null; });
  if (r && of === site) { postRows = r; const b = $('postrows'); if (b) b.replaceChildren(...rowsOf(r)); } return r;
}
const rowsOf = r => r.rows.map(x => el('div', { className: 'check ' + (x.ok === true ? 'yes' : x.ok === false ? 'no' : 'info') }, icon(x.ok === true ? 'check' : x.ok === false ? 'close' : 'dots', 13), el('span', { textContent: x.text })));
function askAI() {
  const n = SITES[site], what = site === 'youtube' || site === 'shorts' ? '제목(100자 안쪽), 설명, 해시태그 셋' : '설명과 해시태그 셋에서 다섯';
  go('chat'); invoke('ai_send', { text: `이 영상을 ${n}에 올릴 글을 써 줘. 대본과 자막, 제목을 보고 ${what}를 한국어로 쓰고 set_post(place: ${site})로 적어 둬. 영상에 없는 내용은 지어내지 마.${site === 'youtube' ? ' 챕터를 만들 수 있으면 get_chapters의 글을 설명에 넣어 줘.' : ''}`, extra: null }).catch(e => toast(String(e)));
}
PANELS.post = () => {
  const x = proj().post?.[site] || {}, saver = () => pump(a => invoke('tool', { name: 'set_post', args: { place: site, ...a } }).then(() => checkPost()).catch(e => toast(String(e))));
  const box = (k, rows, ph) => { const of = site, save = saver(), e = el('textarea', { rows, value: x[k] || '', placeholder: ph, onchange: () => { if (of === site) save({ [k]: e.value }); } }); e.setAttribute('aria-label', ph); return e; };
  const titled = site === 'youtube' || site === 'shorts', m = marked(), copy = async what => { document.activeElement?.blur?.(); const r = await checkPost(); if (r) r[what] ? copyText(r[what]) : toast('적은 글이 없습니다'); };
  const rows = el('div', { id: 'postrows' }, ...(postRows?.place === site ? rowsOf(postRows) : [hint('확인하는 중…')]));
  checkPost();
  return [section('올릴 곳', chips(SITES, site, k => { site = k; go('post'); })), section('올리기 전 확인', rows, st.export?.last ? btn('소리 크기도 재기', () => checkPost(true), 'wide') : null),
    section('올릴 글', titled ? box('title', 2, '제목') : null, box('text', 6, '설명'), box('tags', 2, '#해시태그 #띄어서'), el('div', { className: 'two' }, titled ? btn('제목 복사', () => copy('title')) : null, btn('설명 복사', () => copy('body')), btn('AI에게 써 달라고 하기', askAI)),
      site === 'youtube' ? btn('챕터를 설명에 넣기', async () => { const r = await run('get_chapters', {}, true); if (r) { const t = proj().post?.youtube?.text || ''; if (t.includes(r)) return toast('이미 들어 있습니다'); await run('set_post', { place: 'youtube', text: (t.trim() ? t.trim() + '\n\n' : '') + r }, true); toast('챕터를 넣었습니다'); } }, 'wide') : null),
    section('함께 올릴 파일', el('div', { className: 'two' }, btn('이 장면을 표지로', () => made4('save_cover', { time: now })), btn('자막 파일(SRT)', () => made4('export_captions')))),
    section('쇼츠 만들기', btn(m ? `표시한 ${(m[1] - m[0]).toFixed(0)}초로 세로 사본 만들기` : '세로 사본 만들기', () => run('make_short', { start: m[0], end: m[1] }), 'wide', !m || !!st.busy), hint(m ? '원래 편집은 그대로 두고, 그 구간만 남긴 9:16 사본을 만들어 엽니다.' : `먼저 타임라인에서 구간을 표시하세요. 시작 ${keyName('markin')}, 끝 ${keyName('markout')}`)),
    section('올리기', el('div', { className: 'two' }, btn(`${SITES[site]} 올리기 화면 열기`, () => visit(OPEN[site]), 'main'), btn('완성 영상 보기', () => reveal(st.export.last), '', !st.export?.last)), hint('먼저 내보내기로 영상을 만든 다음, 열린 화면에 그 파일을 끌어다 놓고 위의 글을 붙여 넣으세요. 앱이 대신 올리지는 않습니다.'))];
};
/** 파일을 만들고, 그 자리를 여는 단추를 함께 보여 준다 */
const made4 = async (name, args) => { const r = await run(name, args, true); if (r) { const f = r.slice(r.indexOf(': ') + 2); toast(r.slice(0, r.indexOf(': ')) + ': ' + base(f), '폴더에서 보기', () => reveal(f)); } };
