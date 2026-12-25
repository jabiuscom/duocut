'use strict';
// 왼쪽 패널의 '목소리'(목소리로 할 수 있는 일을 한곳에)와 '올리기'(올리기 전 준비).
let vinfo = null, taking = null;
// 여기서 적은 글이 아니라 밖에서(AI, 되돌리기) 바뀌었을 때만 칸을 다시 그린다. 적고 나서 누른 단추가 사라지지 않게.
const known = {}; let rev = 0;
const fresh = (k, v = '') => { if (known[k] !== v) { known[k] = v; rev++; } return rev; };
const freshPost = p => ['title', 'text', 'tags'].map(k => fresh(`${site}.${k}`, p.post?.[site]?.[k])).pop();
const loadVinfo = () => vinfo ? Promise.resolve(vinfo) : invoke('voice_options').then(v => { vinfo = v; if (['voice', 'post'].includes(tab)) go(tab); return v; }).catch(e => toast(String(e)));
/** 고른 것이 목소리가 든 영상이나 소리면 그것만, 아니면 모두 */
function voiceTarget() {
  const c = clip(), q = item();
  if (c && !c.blank) return { id: c.id, name: tx`고른 영상 (${c.name})`, now: c.voice, off: c.voiceOff };
  if (q?.kind === 'sound') return { id: q.id, name: tx`고른 소리 (${called(q.path)})`, now: q.voice };
  const all = st.clips.filter(c => !c.blank);
  return { id: null, name: tx('영상 전체'), now: all.find(c => c.voice)?.voice, off: all.some(c => c.voiceOff), none: !all.length && !proj().proposals.some(q => q.kind === 'sound') };
}
const VOICES = { denoise: tx('잡음 줄이기'), clear: tx('또렷하게'), even: tx('크기 맞추기') };
/** 목소리 다듬기와 효과. 왼쪽 패널과 고른 것의 속성이 함께 쓴다 */
function voiceTools(t, title) {
  if (!vinfo) { loadVinfo(); return section(title, hint(tx('불러오는 중…'))); }
  const v = t.now || {}, off = !!st.busy, set = ch => { const a = { denoise: !!v.denoise, clear: !!v.clear, even: !!v.even, effect: v.effect || '', ...ch }; run('voice_effect', { ...(t.id ? { id: t.id } : {}), ...a }); };
  return section(title, t.off ? hint(tx('바꿔 둔 목소리가 지금은 나오지 않습니다. 파일이 없어졌거나 말소리 트랙을 바꿨습니다.')) : null, t.off ? btn(tx('다시 적용'), () => set({}), 'wide', off) : null,
    ...Object.entries(VOICES).map(([k, n]) => { const r = toggleBox(n, !!v[k], x => set({ [k]: x })); r.querySelector('input').disabled = off; return r; }),
    btn(tx('한 번에 좋게'), () => set({ denoise: true, clear: true, even: true }), 'main wide', off || v.denoise && v.clear && v.even),
    el('h3', { textContent: tx('목소리 효과') }), Object.assign(chips({ '': tx('원래대로'), ...Object.fromEntries(vinfo.voice.effects) }, v.effect || '', k => set({ effect: k })), { inert: off }),
    hint(tx('원래 파일은 그대로 있어서 언제든 되돌릴 수 있습니다. 긴 영상은 처음 한 번 계산하는 데 시간이 걸립니다.')));
}
function recordBox() {
  const box = el('div', { id: 'taking' }); drawTaking(box); return box;
}
function drawTaking(box = $('taking')) {
  if (!box) return;
  if (!taking) return box.replaceChildren(btn(tx('녹음 시작'), startTake, 'main wide'), hint(tx('영상이 함께 재생됩니다. 보면서 말하면 그 자리에 들어갑니다. 영상 소리가 마이크에 들어가지 않게 이어폰을 쓰세요. 처음에는 맥이 마이크를 써도 되는지 묻습니다.')));
  fill(box, el('div', { className: 'file' }, el('i', { className: 'dot rejected' }), el('div', { id: 'taketime', textContent: tx('녹음 중 0:00') })), el('progress', { id: 'takelevel', max: 1, value: 0 }), proj().script ? el('div', { className: 'prompter scroll', textContent: proj().script }) : null, el('div', { className: 'two' }, btn(tx('버리기'), () => endTake(false)), btn(tx('마치고 넣기'), () => endTake(true), 'main')));
}
async function startTake() {
  if (taking) return;
  taking = { at: now }; drawTaking();
  if (await run('record', {}, true) == null) { taking = null; return drawTaking(); }
  if (now < proj().duration - .1) invoke('play', { on: true });
  taking.timer = setInterval(async () => {
    const r = await invoke('recording').catch(() => null); if (!taking) return;
    if (!r) { clearInterval(taking.timer); return endTake(true); }   // 마이크가 빠졌다
    const t = $('taketime'); if (t) { t.textContent = tx`녹음 중 ${mmss(r[0])}`; $('takelevel').value = r[1]; }
  }, 200);
}
async function endTake(keep) {
  if (!taking) return; const t = taking; taking = null; clearInterval(t.timer); invoke('play', { on: false });
  const r = await run('record_stop', { at: t.at, keep }); drawTaking(); const id = idOf(r); if (id) after(id);
}
const duckBox = () => toggleBox(tx('말할 때 줄이기'), !!conf().musicDuck, v => setConf('musicDuck', v));
// ── 나레이션 ── 글을 어떻게 준비하든(직접 적기, AI, 파일, 자막) 같은 목소리로 읽는다. 직접 녹음도 여기 있다
const WAYS = { script: tx('대본'), captions: tx('자막 그대로'), record: tx('직접 녹음') };
const TONES = { '': tx('보통'), '차분하고 또렷하게': tx('차분하게'), '밝고 활기차게': tx('밝게'), '친구에게 말하듯 편하게': tx('편하게'), '뉴스를 전하듯 단정하게': tx('뉴스처럼'), '신나고 빠르게': tx('신나게'), '조용히 속삭이듯': tx('속삭이듯') };
const nar = { way: 'script', from: '', voice: {}, speed: 1, tone: '', mute: false };
let narVoices = {};
/** 읽어 줄 곳들. 만들기 탭의 것과 같다 */
const readers = () => { const k = makeInfo?.kinds.find(k => k.id === 'voice'); return k ? { chosen: k.chosen, all: { ...Object.fromEntries(k.providers.map(p => [p.id, p.label])), ...Object.fromEntries(makeInfo.engines.filter(e => e.makes === 'voice').map(e => ['engine:' + e.id, e.name + tx(' (직접 연결)')])) }, ready: p => p.startsWith('engine:') || k.providers.find(x => x.id === p)?.ready } : null; };
function reader() {
  const r = readers(), cur = nar.from && r.all[nar.from] ? nar.from : r.chosen, v = nar.voice[cur], a = { speed: cur === 'elevenlabs' ? clamp(nar.speed, .7, 1.2) : nar.speed };
  if (cur.startsWith('engine:')) a.engine = cur.slice(7); else a.provider = cur;
  if (v) a.voice = v; if (cur === 'gemini' && nar.tone) a.tone = nar.tone; return { cur, args: a, ready: r.ready(cur), all: r.all };
}
/** 돈이 드는 곳이면 묻고 나서 한다 */
async function paying(r, text, what, f) {
  if (r.cur === 'system') return f();
  let c = null; try { c = await invoke('make_cost', { r: { kind: 'voice', ...r.args, prompt: text } }); } catch (e) { return toast(String(e)); }
  if (!c) return f();
  confirmBox(what, tx`이 작업은 돈이 듭니다 (많아도 ${c}). 읽을 글이 ${r.all[r.cur]}(으)로 전송됩니다. 며칠 안에 같은 목소리로 만든 줄은 다시 만들지 않아 돈이 들지 않습니다. ${r.cur === 'elevenlabs' ? ELEVEN_RULE('voice') : AI_RULE}`, tx('시작'), f);
}
async function hearVoice(r, text) {
  softSound(); const x = await invoke('voice_sample', { r: { kind: 'voice', ...r.args, prompt: text } }).catch(e => { toast(String(e)); return null; }); if (!x) return;
  try { const d = await sound.decodeAudioData(Uint8Array.from(atob(x[1]), c => c.charCodeAt(0)).buffer), s = sound.createBufferSource(); nar.playing?.stop(); s.buffer = d; s.connect(sound.destination); s.start(); nar.playing = s; } catch { toast(tx('소리를 들려주지 못했습니다. 넣어서 들어 봐 주세요')); }
}
const askScript = () => { go('chat'); invoke('ai_send', { text: tx`이 영상의 나레이션 대본을 써 줘. 먼저 snapshot으로 장면을 여러 군데 보고, 자막과 제목, 대본도 참고해. 완성 영상의 길이(${mmss(st.outputDuration || 0, 0)})에 맞게 한국어로 쓰고, 한 줄에 한두 문장씩, 장면이 바뀌는 줄 앞에는 [0:12]처럼 시간을 적어. 다 쓰면 write_script로 적어 두기만 하고 읽지는 마. 영상에 없는 내용은 지어내지 마.`, extra: null }).catch(e => toast(String(e))); };
async function scriptFile() { const f = await pickFiles(tx('대본으로 쓸 글이나 자막 파일을 고르세요'), ['text']); if (!f[0]) return; const put = async () => { const t = await invoke('read_text', { path: f[0] }).catch(e => { toast(String(e)); return null; }); if (t != null) run('write_script', { text: t }, true); }; proj().script ? confirmBox(tx('대본을 바꿀까요?'), tx('지금 적혀 있는 대본이 파일의 글로 바뀝니다. 되돌리기로 돌아갈 수 있습니다.'), tx('바꾸기'), put) : put(); }
/** 읽을 글과 목소리를 고르는 칸 */
function narrator() {
  if (!makeInfo) { loadMake(); return [hint(tx('불러오는 중…'))]; }
  const caps = proj().proposals.filter(q => q.kind === 'caption' && !q.gone), out = [], own = nar.way === 'captions', busy = !!st.busy;
  let box = null;
  if (own) { if (!caps.length) return [hint(tx('자막이 있으면 자막마다 제자리에서 읽어 줍니다. 자막 탭에서 먼저 만들어 주세요.')), btn(tx('자막 탭 열기'), () => go('caption'))]; out.push(hint(tx`자막 ${caps.length}개를 제자리에서 읽습니다. 다음 자막보다 길면 조금 빨리 읽습니다.`)); }
  else {
    box = el('textarea', { rows: 8, value: proj().script || '', placeholder: tx('한 줄이 한 마디입니다.\n빈 줄을 두면 조금 더 쉽니다.\n\n[0:12] 이렇게 적으면 완성 영상의 12초에 읽습니다.'), onchange: () => { known.script = box.value; run('write_script', { text: box.value }, true); } }); box.setAttribute('aria-label', tx('나레이션 대본'));
    out.push(box, el('div', { className: 'two' }, btn(tx('AI에게 써 달라고 하기'), askScript), btn(tx('파일에서…'), scriptFile)));
  }
  const r = reader(), again = () => { leftKey = ''; drawLeft(); }, text = () => own ? caps.map(q => q.text).join('\n') : box.value, set = f => v => { f(v); again(); };
  out.push(line(tx('읽는 곳'), el('select', { onchange: e => { nar.from = e.target.value; again(); } }, Object.entries(r.all).map(([k, n]) => el('option', { value: k, textContent: n, selected: k === r.cur })))));
  if (!r.ready) out.push(hint(tx`${r.all[r.cur]}의 키를 넣으면 쓸 수 있습니다.`), btn(tx('키 넣기'), () => settings('ai', 'voice')));
  else if (!r.cur.startsWith('engine:')) {
    const l = r.cur === 'system' ? makeInfo.voices.map(v => [v, v]) : narVoices[r.cur];
    if (!l) { invoke('paid_voices', { provider: r.cur }).then(v => { narVoices[r.cur] = v; if (tab === 'voice') calm(again); }).catch(e => { narVoices[r.cur] = []; toast(String(e)); }); out.push(hint(tx('목소리를 불러오는 중…'))); }
    else if (l.length) { nar.voice[r.cur] ||= l[0][0]; out.push(line(tx('목소리'), el('select', { onchange: e => { nar.voice[r.cur] = e.target.value; } }, l.map(([id, n]) => el('option', { value: id, textContent: n, selected: id === nar.voice[r.cur] }))))); }
    else out.push(hint(r.cur === 'system' ? tx('이 컴퓨터에 한국어 목소리가 없습니다.') : tx('목소리를 찾지 못했습니다.')));
    if (r.cur === 'gemini') out.push(el('h3', { textContent: tx('말투') }), chips(TONES, nar.tone in TONES ? nar.tone : null, set(k => { nar.tone = k; })), el('input', { type: 'text', value: nar.tone, maxLength: 100, placeholder: tx('직접 적기 (예: 할머니가 옛날이야기 하듯)'), onchange: e => { nar.tone = e.target.value; again(); } }));
    else { const hi = r.cur === 'system' ? 1.5 : 1.2; out.push(slider(tx('빠르기'), Math.min(nar.speed, hi), .7, hi, .05, v => { nar.speed = v; }, v => v.toFixed(2) + tx('배'))); }
    if (r.cur === 'elevenlabs') out.push(hint(tx('ElevenLabs 계정에 만들어 둔 내 목소리(복제)도 목록에 나옵니다. 다른 사람의 목소리는 그 사람의 허락 없이 쓰지 마세요.')));
  }
  const go1 = () => { const x = reader(), t = text(); if (!t.trim()) return toast(tx('대본을 적어 주세요')); paying(x, t, tx('나레이션 만들기'), () => run(own ? 'captions_to_voice' : 'narrate', { ...x.args, mute: nar.mute, ...(own ? {} : { text: t, at: now }) })); };
  const hear1 = () => { const x = reader(), t = own ? caps[0].text.replaceAll('*', '') : box.value; paying(x, t.split('\n').find(l => l.trim()) || '', tx('첫 줄 들어 보기'), () => hearVoice(x, t)); };
  out.push(toggleBox(tx('원래 말소리 끄기'), nar.mute, v => { nar.mute = v; }), el('div', { className: 'two' }, btn(tx('첫 줄 들어 보기'), hear1, '', !r.ready || busy), btn(tx('나레이션 넣기'), go1, 'main', !r.ready || busy)), hint(own ? tx('다시 누르면 앞서 넣은 것을 바꿉니다.') : tx`시간을 적지 않은 줄은 재생 막대가 있는 곳부터 이어 읽습니다. 다시 누르면 앞서 넣은 나레이션을 바꿉니다.`), hint(r.cur === 'system' ? VOICE_RULE() : r.cur === 'elevenlabs' ? ELEVEN_RULE('voice') : r.cur.startsWith('engine:') ? tx('결과를 어디에 써도 되는지는 그 모델의 이용 조건을 확인하세요.') : AI_RULE));
  return out;
}
PANELS.voice = () => {
  const s = conf(), t = voiceTarget(), c = clip(), film = c && !c.blank ? c : st.clips.filter(c => !c.blank).length === 1 ? st.clips.find(c => !c.blank) : null;
  if (!vinfo) loadVinfo();
  return [section(tx('나레이션 만들기'), chips(WAYS, nar.way, k => { nar.way = k; leftKey = ''; drawLeft(); }), ...(nar.way === 'record' ? [lacks('record') ? hint(tx('앱에서 바로 녹음하는 것은 윈도우에서 아직 되지 않습니다. 윈도우의 녹음기로 녹음한 파일을 끌어다 놓으세요.')) : recordBox()] : narrator())),
    t.none ? section(tx('목소리 다듬기'), hint(tx('녹화나 소리를 넣으면 잡음을 줄이고 목소리를 바꿀 수 있습니다.'))) : voiceTools(t, tx`목소리 다듬기 · ${t.name}`),
    section(tx('소리만 꺼내기'), btn(tx('보관함에 소리 파일로 저장'), () => run('extract_sound', { id: film.id }), 'wide', !film || !!st.busy), film ? null : hint(tx('타임라인에서 영상을 하나 골라 주세요.'))),
    s.musicPath ? section(tx('배경 음악'), duckBox(), hint(tx('말하는 동안 음악을 줄이고, 말이 끝나면 되돌립니다.'))) : null];
};

// ── 올리기 ──
let site = 'youtube', postRows = null, tube = null;
const SITES = { youtube: tx('유튜브'), shorts: tx('쇼츠'), reels: tx('릴스'), tiktok: tx('틱톡') }, OPEN = { youtube: 'youtubeUpload', shorts: 'youtubeUpload', reels: 'instagram', tiktok: 'tiktokUpload' };
/** 지금 편집이 그곳의 규칙에 맞는지 다시 본다 */
async function checkPost(loudness = false) {
  const of = site, r = await invoke('tool', { name: 'check_post', args: { place: of, loudness } }).then(r => inside(JSON.parse(r))).catch(e => { toast(String(e)); return null; });
  if (r && of === site) { postRows = r; const b = $('postrows'); if (b) b.replaceChildren(...rowsOf(r)); } return r;
}
const rowsOf = r => r.rows.map(x => el('div', { className: 'check ' + (x.ok === true ? 'yes' : x.ok === false ? 'no' : 'info') }, icon(x.ok === true ? 'check' : x.ok === false ? 'close' : 'dots', 13), el('span', { textContent: x.text })));
function askAI() {
  const n = SITES[site], what = site === 'youtube' || site === 'shorts' ? tx('제목(100자 안쪽), 설명, 해시태그 셋') : tx('설명과 해시태그 셋에서 다섯');
  go('chat'); invoke('ai_send', { text: tx`이 영상을 ${n}에 올릴 글을 써 줘. 대본과 자막, 제목을 보고 ${what}를 한국어로 쓰고 set_post(place: ${site})로 적어 둬. 영상에 없는 내용은 지어내지 마.${site === 'youtube' ? tx(' 챕터를 만들 수 있으면 get_chapters의 글을 설명에 넣어 줘.') : ''}`, extra: null }).catch(e => toast(String(e)));
}
PANELS.post = () => {
  const x = proj().post?.[site] || {}, saver = () => pump(a => invoke('tool', { name: 'set_post', args: { place: site, ...a } }).then(() => checkPost()).catch(e => toast(String(e))));
  const box = (k, rows, ph) => { const of = site, save = saver(), e = el('textarea', { rows, value: x[k] || '', placeholder: ph, onchange: () => { if (of === site) { known[`${of}.${k}`] = e.value; save({ [k]: e.value }); } } }); e.setAttribute('aria-label', ph); return e; };
  const titled = site === 'youtube' || site === 'shorts', m = marked(), copy = async what => { document.activeElement?.blur?.(); const r = await checkPost(); if (r) r[what] ? copyText(r[what]) : toast(tx('적은 글이 없습니다')); };
  const rows = el('div', { id: 'postrows' }, ...(postRows?.place === site ? rowsOf(postRows) : [hint(tx('확인하는 중…'))]));
  checkPost();
  return [section(tx('올릴 곳'), chips(SITES, site, k => { site = k; go('post'); })), section(tx('올리기 전 확인'), rows, st.export?.last ? btn(tx('소리 크기도 재기'), () => checkPost(true), 'wide') : null),
    section(tx('올릴 글'), titled ? box('title', 2, tx('제목')) : null, box('text', 6, tx('설명')), box('tags', 2, tx('#해시태그 #띄어서')), el('div', { className: 'two' }, titled ? btn(tx('제목 복사'), () => copy('title')) : null, btn(tx('설명 복사'), () => copy('body')), btn(tx('AI에게 써 달라고 하기'), askAI)),
      site === 'youtube' ? btn(tx('챕터를 설명에 넣기'), async () => { const r = await run('get_chapters', {}, true); if (r) { const t = proj().post?.youtube?.text || ''; if (t.includes(r)) return toast(tx('이미 들어 있습니다')); await run('set_post', { place: 'youtube', text: (t.trim() ? t.trim() + '\n\n' : '') + r }, true); toast(tx('챕터를 넣었습니다')); } }, 'wide') : null),
    section(tx('함께 올릴 파일'), el('div', { className: 'two' }, btn(tx('이 장면을 표지로'), () => made4('save_cover', { time: now })), btn(tx('자막 파일(SRT)'), () => made4('export_captions')))),
    section(tx('쇼츠 만들기'), btn(m ? tx`표시한 ${(m[1] - m[0]).toFixed(0)}초로 세로 사본 만들기` : tx('세로 사본 만들기'), () => run('make_short', { start: m[0], end: m[1] }), 'wide', !m || !!st.busy), hint(m ? tx('원래 편집은 그대로 두고, 그 구간만 남긴 9:16 사본을 만들어 엽니다.') : tx`먼저 타임라인에서 구간을 표시하세요. 시작 ${keyName('markin')}, 끝 ${keyName('markout')}`)),
    titled ? tubeBox() : site === 'reels' ? instaBox() : handBox(),
    site === 'tiktok' ? null : section(tx('브라우저에서 올리기'), el('div', { className: 'two' }, btn(tx`${SITES[site]} 올리기 화면 열기`, () => visit(OPEN[site])), btn(tx('완성 영상 보기'), () => reveal(st.export.last), '', !st.export?.last)), hint(tx('먼저 내보내기로 영상을 만든 다음, 열린 화면에 그 파일을 끌어다 놓고 위의 글을 붙여 넣으세요.')))];
};
/** 파일을 만들고, 그 자리를 여는 단추를 함께 보여 준다 */
const made4 = async (name, args) => { const r = await run(name, args, true); if (r) { const f = r.slice(r.indexOf(': ') + 2); toast(r.slice(0, r.indexOf(': ')) + ': ' + base(f), tx('폴더에서 보기'), () => reveal(f)); } };

// ── 유튜브 계정 ──
const PRIVACY = { private: tx('비공개'), unlisted: tx('일부 공개'), public: tx('공개') };
const send1 = { path: '', cover: '', privacy: 'private', at: '', kids: null, altered: false, quiet: false };
const loadTube = () => invoke('youtube_view').then(v => { const was = tube; tube = v; const b = $('tube'); if (b && !(was && was.sending && v.sending && was.sending.progress != null && v.sending.progress != null)) b.replaceWith(tubeBox()); else if (b) tubeStep(); if (tubePage?.isConnected && JSON.stringify([was?.client, was?.channel, was?.waiting]) !== JSON.stringify([v.client, v.channel, v.waiting])) PAGES.youtube(tubePage); }).catch(e => toast(String(e)));
listen('youtube', () => loadTube());
function tubeStep() { const s = tube.sending, p = $('tubebar'); if (p && s) { p.value = s.progress || 0; $('tubenote').textContent = s.note; } }
/** 계정이 이어졌으면 올리는 칸, 아니면 잇는 길 */
function tubeBox() {
  const box = section(tx('유튜브에 바로 올리기')), put = (...k) => box.append(...k.filter(Boolean)); box.id = 'tube';
  if (!tube) { loadTube(); put(hint(tx('불러오는 중…'))); return box; }
  const s = tube.sending;
  if (s?.progress != null) { put(el('div', { id: 'tubenote', textContent: s.note }), el('progress', { id: 'tubebar', max: 1, value: s.progress }), btn(tx('멈추기'), () => invoke('youtube_do', { what: 'upload' })), hint(tx`${s.file}\n올리는 동안 편집해도 됩니다. 앱은 끄지 마세요.`)); return box; }
  if (s) put(s.error ? el('p', { className: 'warn', textContent: s.error }) : hint(tx`${s.note}\n${s.link}\n유튜브가 처리하는 동안은 화질이 낮거나 보이지 않을 수 있습니다.`), el('div', { className: 'two' }, s.link ? btn(tx('올린 영상 열기'), () => invoke('youtube_do', { what: 'open' }), 'main') : null, s.link ? btn(tx('주소 복사'), () => copyText(s.link)) : null, btn(tx('닫기'), () => invoke('youtube_do', { what: 'done' }))));
  if (!tube.channel) { put(hint(tx('계정을 한 번 연결해 두면, 완성 영상과 위의 글을 앱에서 바로 올립니다.')), btn(tx('유튜브 계정 연결…'), () => settings('youtube'), 'main wide')); return box; }
  const path = send1.path || st.export?.last || '', again = () => box.replaceWith(tubeBox()), pick1 = async (k, title, kinds) => { const f = await pickFiles(title, kinds); if (f[0]) { send1[k] = f[0]; again(); } };
  put(line(tx('채널'), el('span', { textContent: tube.channel }), btn(tx('계정 설정'), () => settings('youtube'))),
    line(tx('영상'), el('span', { textContent: path ? base(path) : tx('내보낸 영상이 없습니다') }), btn(tx('고르기…'), () => pick1('path', tx('올릴 영상을 고르세요'), ['video'])), send1.path ? btn(tx('마지막 내보낸 것'), () => { send1.path = ''; again(); }) : null),
    line(tx('표지'), el('span', { textContent: send1.cover ? base(send1.cover) : tx('유튜브가 고름') }), btn(tx('고르기…'), () => pick1('cover', tx('표지로 쓸 그림을 고르세요'), ['image'])), send1.cover ? btn(tx('빼기'), () => { send1.cover = ''; again(); }) : null),
    line(tx('공개'), chips(PRIVACY, send1.privacy, k => { send1.privacy = k; again(); })),
    send1.privacy === 'private' ? line(tx('공개 예약'), el('input', { type: 'datetime-local', value: send1.at, onchange: e => { send1.at = e.target.value; } })) : null,
    line(tx('아동용'), chips({ no: tx('아니요'), yes: tx('예') }, send1.kids == null ? '' : send1.kids ? 'yes' : 'no', k => { send1.kids = k === 'yes'; again(); })),
    toggleBox(tx('실제처럼 보이게 AI로 만들거나 고친 장면이 있음'), send1.altered, v => { send1.altered = v; }), send1.privacy === 'public' || send1.privacy === 'private' ? toggleBox(tx('구독자에게 알리기'), !send1.quiet, v => { send1.quiet = !v; }) : null,
    btn(tx('유튜브에 올리기…'), () => upTube(path), 'main wide', !path), hint(tx('아동용인지는 올리는 사람이 정해야 합니다. 처음에는 비공개로 올려서 확인한 다음 공개하는 것을 권합니다.')));
  return box;
}
async function upTube(path) {
  document.activeElement?.blur?.();
  if (send1.kids == null) return toast(tx('아동용 영상인지 골라 주세요'));
  const r = await checkPost(); if (!r) return; if (!r.title) return toast(tx('제목을 적어 주세요'));
  let at = null; if (send1.privacy === 'private' && send1.at) { const d = new Date(send1.at); if (!(d > new Date())) return toast(tx('예약은 지금보다 뒤의 시각이어야 합니다')); at = d.toISOString(); }
  const u = { path, place: site, privacy: send1.privacy, at, kids: send1.kids, altered: send1.altered, quiet: send1.quiet, cover: send1.cover || null };
  const m = modal(tx('유튜브에 올릴까요?'), el('div', { className: 'pad' }, el('p', { className: 'lines', textContent: tx`채널: ${tube.channel}\n영상: ${base(path)}\n제목: ${r.title}\n공개: ${PRIVACY[u.privacy]}${at ? tx` (${new Date(at).toLocaleString('ko-KR')}에 공개)` : ''}\n아동용: ${u.kids ? tx('예') : tx('아니요')}` }), hint(tx('이 영상을 올릴 권리가 있고, 유튜브의 서비스 약관과 커뮤니티 가이드를 지킨다는 것에 동의하는 것이 됩니다.')), el('div', { className: 'two' }, btn(tx('유튜브 서비스 약관'), () => visit('youtubeTerms'))), el('div', { className: 'ends' }, btn(tx('취소'), () => m.shut()), btn(tx('올리기'), () => { m.shut(); invoke('youtube_upload', { u }).catch(e => toast(String(e))); }, 'main'))));
}
let tubePage = null, insta = null, instaPage = null;
PAGES.youtube = async box => {
  tubePage = box; tube = await invoke('youtube_view'); const again = () => PAGES.youtube(box), keep = async (f, then) => { try { const r = await f(); then?.(r); } catch (e) { toast(String(e)); } again(); };
  const id = el('input', { type: 'text', placeholder: '….apps.googleusercontent.com', spellcheck: false }), key = el('input', { type: 'password', autocomplete: 'off', placeholder: tx('클라이언트 보안 비밀번호') });
  const legal = section(tx('알아 두기'), hint(tx`받는 권한은 둘입니다: 유튜브에 동영상 올리기, 채널 이름 보기. 영상을 지우거나 고치는 권한은 받지 않습니다.
로그인은 브라우저의 구글 화면에서 직접 합니다. 앱은 비밀번호를 보지 않습니다. 받은 열쇠는 ${VAULT}에만 둡니다.
올리는 것은 '올리기' 탭에서 직접 누를 때만 합니다. AI와 메신저는 올리지 못합니다.
연결하면 유튜브의 서비스 약관이 적용됩니다. 구글 계정의 연결 화면에서도 언제든 끊을 수 있습니다.`), el('div', { className: 'two' }, btn(tx('유튜브 서비스 약관'), () => visit('youtubeTerms')), btn(tx('구글 개인정보처리방침'), () => visit('googlePrivacy')), btn(tx('DuoCut의 개인정보 안내'), () => visit('privacy')), btn(tx('구글 계정의 연결 화면'), () => visit('googleApps'))));
  if (tube.channel) return fill(box, section(tx('유튜브 계정'), line(tx('이어진 채널'), el('span', { textContent: tube.channel })), el('div', { className: 'two' }, btn(tx('다른 계정으로'), () => keep(() => invoke('youtube_connect'), n => toast(tx`${n} 채널과 이어졌습니다`))), btn(tx('연결 끊기'), () => confirmBox(tx('유튜브 연결을 끊을까요?'), tx('구글에서 받은 권한을 거두고, 이 컴퓨터에 둔 열쇠와 채널 이름을 지웁니다. 이미 올린 영상은 그대로 있습니다.'), tx('끊기'), () => keep(() => invoke('youtube_disconnect', { all: false }), toast))))), legal);
  if (tube.client) return fill(box, section(tx('유튜브 계정'), hint(tube.waiting ? tx('브라우저에서 로그인을 기다리고 있습니다. 채널이 있는 구글 계정을 고르고, 권한 두 가지에 모두 표시한 뒤 계속을 누르세요.') : tx('구글 프로젝트를 넣었습니다. 이제 로그인하면 됩니다.')), tube.waiting ? btn(tx('그만두기'), () => invoke('youtube_do', { what: 'login' })) : btn(tx('구글로 로그인'), () => { keep(() => invoke('youtube_connect'), n => toast(tx`${n} 채널과 이어졌습니다`)); }, 'main wide'), tube.waiting ? null : btn(tx('구글 프로젝트 다시 넣기'), () => keep(() => invoke('youtube_disconnect', { all: true })))), legal);
  const step = (t, ...b) => el('li', {}, t, b.length ? el('div', { className: 'two' }, ...b) : null);
  fill(box, section(tx('처음 한 번: 내 구글 프로젝트 만들기'), hint(tx('유튜브는 앱마다 구글 프로젝트를 요구합니다. 무료이고 10분쯤 걸립니다. DuoCut에는 키를 넣어 나눠 주지 않아서, 자기 것을 만들어 씁니다.')),
      el('ol', { className: 'steps' }, step(tx('채널이 있는 구글 계정으로 프로젝트를 만듭니다. 이름은 아무거나 좋습니다.'), btn(tx('프로젝트 만들기'), () => visit('googleProject'))), step(tx('YouTube Data API v3를 켭니다(사용).'), btn(tx('API 켜기'), () => visit('googleApi'))),
        step(tx('인증 화면을 만듭니다. 앱 이름과 메일을 적고, 사용자 유형에 "Personal(개인)"이 보이면 그것을 고릅니다. 본인 계정만 쓰는 방식이라 구글의 심사가 필요 없습니다. 없으면 "외부"를 고르고, 만든 뒤 "앱 게시"를 누릅니다. 게시하지 않으면 7일마다 다시 로그인해야 합니다.'), btn(tx('인증 화면'), () => visit('googleAuth'))),
        step(tx('클라이언트를 만듭니다. 유형은 "데스크톱 앱"입니다. 끝에 나오는 창에서 JSON을 내려받습니다. 보안 비밀번호는 그때만 보입니다.'), btn(tx('클라이언트 만들기'), () => visit('googleClients'))),
        step(tx('내려받은 파일을 여기에 넣습니다.'), btn(tx('파일 고르기…'), async () => { const f = await pickFiles(tx('구글에서 받은 client_secret 파일을 고르세요'), ['json']); if (f[0]) keep(() => invoke('youtube_file', { path: f[0] }), () => toast(tx('넣었습니다. 내려받은 파일은 이제 지워도 됩니다.'))); }, 'main')))),
    section(tx('파일 대신 직접 넣기'), field(tx('클라이언트 ID'), id), field(tx`클라이언트 보안 비밀번호 (${VAULT}에만 저장)`, key), btn(tx('저장'), () => keep(() => invoke('youtube_client', { id: id.value, secret: key.value })))), legal);
};

// ── 틱톡 ── 바로 올리는 길은 만들지 않는다. 자기 계정에 올리는 도구는 틱톡이 받아 주지 않는다: https://developers.tiktok.com/doc/content-sharing-guidelines
function handBox() {
  const last = st.export?.last;
  return section(tx('틱톡에 올리기'), btn(tx('글 복사하고 올리기 화면 열기'), async () => { document.activeElement?.blur?.(); const r = await checkPost(); if (!r) return; if (r.body) copyText(r.body); await reveal(last); visit('tiktokUpload'); }, 'main wide', !last),
    hint(last ? tx('브라우저에 틱톡의 올리기 화면이 열리고, 완성 영상이 든 폴더가 함께 열립니다. 영상을 끌어다 놓고, 복사된 설명을 붙여 넣으세요.') : tx('먼저 내보내기로 영상을 만들어 주세요.')),
    hint(tx('틱톡은 자기 계정에만 올리는 개인용 앱을 허락하지 않습니다. 심사받지 않은 앱으로 올리면 나만 볼 수 있습니다. 그래서 앱이 대신 올리지 않고 여기까지만 합니다.')));
}

// ── 인스타그램 계정 ──
const send2 = { path: '', feed: true, ai: false, cover: 0 };
const loadInsta = () => invoke('insta_view').then(v => { const was = insta, b = $('insta'), p = v.sending?.progress; insta = v; if (b) { if (p != null && $('instabar')) { $('instabar').value = p; $('instanote').textContent = v.sending.note; } else b.replaceWith(instaBox()); } if (instaPage?.isConnected && was?.name !== v.name) PAGES.instagram(instaPage); }).catch(e => toast(String(e)));
listen('instagram', () => loadInsta());
function instaBox() {
  const box = section(tx('인스타그램에 바로 올리기')), put = (...k) => box.append(...k.filter(Boolean)), act = what => invoke('insta_do', { what }); box.id = 'insta';
  if (!insta) { loadInsta(); put(hint(tx('불러오는 중…'))); return box; }
  const s = insta.sending;
  if (s?.progress != null) { put(el('div', { id: 'instanote', textContent: s.note }), el('progress', { id: 'instabar', max: 1, value: s.progress }), btn(tx('멈추기'), () => act('upload')), hint(tx`${s.file}\n올리는 동안 편집해도 됩니다. 앱은 끄지 마세요.`)); return box; }
  if (s) put(s.error ? el('p', { className: 'warn', textContent: s.error }) : hint(`${s.note}\n${s.link || ''}`), el('div', { className: 'two' }, s.error ? null : btn(tx('올린 릴스 열기'), () => act('open'), 'main'), s.link ? btn(tx('주소 복사'), () => copyText(s.link)) : null, btn(tx('닫기'), () => act('done'))));
  if (!insta.name) { put(hint(tx('계정을 한 번 연결해 두면, 완성 영상과 위의 글을 앱에서 바로 올립니다. 페이스북 페이지에 이어진 비즈니스나 크리에이터 계정이어야 합니다.')), btn(tx('인스타그램 계정 연결…'), () => settings('instagram'), 'main wide')); return box; }
  const path = send2.path || st.export?.last || '', again = () => box.replaceWith(instaBox());
  put(line(tx('계정'), el('span', { textContent: '@' + insta.name }), btn(tx('계정 설정'), () => settings('instagram'))),
    line(tx('영상'), el('span', { textContent: path ? base(path) : tx('내보낸 영상이 없습니다') }), btn(tx('고르기…'), async () => { const f = await pickFiles(tx('올릴 영상을 고르세요'), ['video']); if (f[0]) { send2.path = f[0]; again(); } }), send2.path ? btn(tx('마지막 내보낸 것'), () => { send2.path = ''; again(); }) : null),
    line(tx('표지'), el('span', { textContent: tx`완성 영상의 ${mmss(send2.cover, 1)}` }), btn(tx('재생 막대의 장면으로'), async () => { const t = await invoke('insta_cover', { time: now }).catch(e => { toast(String(e)); return null; }); if (t != null) { send2.cover = t; again(); } })),
    toggleBox(tx('프로필 피드에도 보이기'), send2.feed, v => { send2.feed = v; }), toggleBox(tx('AI로 만든 것이라고 표시하기'), send2.ai, v => { send2.ai = v; }),
    btn(tx('인스타그램에 올리기…'), () => upInsta(path), 'main wide', !path), hint(tx('비공개로 먼저 올리는 기능은 인스타그램에 없습니다. 올리면 바로 공개되니, 완성 영상을 끝까지 본 다음 올리세요.')));
  return box;
}
async function upInsta(path) {
  document.activeElement?.blur?.(); const r = await checkPost(); if (!r) return;
  const u = { path, feed: send2.feed, ai: send2.ai, cover: send2.cover };
  const m = modal(tx('인스타그램에 올릴까요?'), el('div', { className: 'pad' }, el('p', { className: 'lines', textContent: tx`계정: @${insta.name}\n영상: ${base(path)}\n설명: ${r.body ? r.body.slice(0, 200) + (r.body.length > 200 ? '…' : '') : tx('(없음)')}\n\n바로 공개됩니다.` }), hint(tx('이 영상을 올릴 권리가 있고, 인스타그램의 이용 약관을 지킨다는 것에 동의하는 것이 됩니다.')), el('div', { className: 'two' }, btn(tx('인스타그램 이용 약관'), () => visit('instaTerms'))), el('div', { className: 'ends' }, btn(tx('취소'), () => m.shut()), btn(tx('공개로 올리기'), () => { m.shut(); invoke('insta_upload', { u }).catch(e => toast(String(e))); }, 'main'))));
}
PAGES.instagram = async box => {
  instaPage = box; insta = await invoke('insta_view'); const again = () => PAGES.instagram(box);
  const legal = section(tx('알아 두기'), hint(tx`받는 권한은 릴스 올리기와, 그에 필요한 계정과 페이지의 이름 보기입니다. 메시지나 댓글은 보지 않습니다.
받은 열쇠와 앱 시크릿 코드는 ${VAULT}에만 둡니다. 탐색기에서 넣은 토큰은 바꾼 뒤 버립니다.
올리는 것은 '올리기' 탭에서 직접 누를 때만 합니다. AI와 메신저는 올리지 못합니다.`), el('div', { className: 'two' }, btn(tx('인스타그램 이용 약관'), () => visit('instaTerms')), btn(tx('메타 개인정보처리방침'), () => visit('metaPrivacy')), btn(tx('DuoCut의 개인정보 안내'), () => visit('privacy'))));
  if (insta.name) return fill(box, section(tx('인스타그램 계정'), line(tx('이어진 계정'), el('span', { textContent: '@' + insta.name })), btn(tx('연결 끊기'), () => confirmBox(tx('인스타그램 연결을 끊을까요?'), tx('메타에 준 권한을 거두고, 이 컴퓨터에 둔 열쇠와 계정 이름을 지웁니다. 이미 올린 릴스는 그대로 있습니다.'), tx('끊기'), async () => { toast(await invoke('insta_disconnect').catch(String)); again(); }))), legal);
  const app = el('input', { type: 'text', inputMode: 'numeric', placeholder: tx('숫자로 된 앱 ID'), spellcheck: false }), secret = el('input', { type: 'password', autocomplete: 'off', placeholder: tx('앱 시크릿 코드') }), token = el('input', { type: 'password', autocomplete: 'off', placeholder: 'EAA…' }), names = el('div', { className: 'two' });
  const go1 = async pick => { try { const r = await invoke('insta_connect', { app: app.value, secret: secret.value, token: token.value, pick }); if (r.choose) return fill(names, ...r.choose.map(n => btn('@' + n, () => go1(n)))), toast(tx('올릴 계정을 골라 주세요')); toast(tx`@${r.name} 계정과 이어졌습니다`); again(); } catch (e) { toast(String(e)); } };
  const step = (t, ...b) => el('li', {}, t, b.length ? el('div', { className: 'two' }, ...b) : null);
  fill(box, section(tx('처음 한 번: 내 메타 앱 만들기'), hint(tx('인스타그램은 앱마다 메타(페이스북) 개발자 앱을 요구합니다. 무료입니다. DuoCut에는 키를 넣어 나눠 주지 않아서, 자기 것을 만들어 씁니다.')),
      el('ol', { className: 'steps' }, step(tx('휴대폰의 인스타그램에서 계정을 비즈니스나 크리에이터로 바꾸고, 내 페이스북 페이지에 연결합니다.')), step(tx('메타 개발자 화면에서 앱을 만들고, 인스타그램 콘텐츠를 관리하는 사용 사례를 고릅니다.'), btn(tx('메타 앱 만들기'), () => visit('metaApps'))),
        step(tx('앱의 "앱 설정 > 기본 설정"에서 앱 ID와 앱 시크릿 코드를 아래에 복사합니다.')),
        step(tx('그래프 API 탐색기에서 그 앱을 고르고, 권한 instagram_basic, instagram_content_publish, pages_show_list, pages_read_engagement를 더한 뒤 토큰을 만들어 아래에 복사합니다. 한두 시간 안에 넣어야 합니다.'), btn(tx('그래프 API 탐색기'), () => visit('metaExplorer'))),
        step(tx('앱을 "라이브"로 바꿉니다. 개발 모드로 두면 올린 것이 앱에 등록된 사람에게만 보일 수 있습니다.'))), btn(tx('더 자세한 순서'), () => visit('instaGuide'))),
    section(tx('넣기'), field(tx('앱 ID'), app), field(tx`앱 시크릿 코드 (${VAULT}에만 저장)`, secret), field(tx('탐색기에서 만든 토큰'), token), btn(tx('연결'), () => go1(null), 'main wide'), names), legal);
};
