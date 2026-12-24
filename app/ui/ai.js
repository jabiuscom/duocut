'use strict';
// AI 대화, 만들기, 설정.
let thinking = false, whoText = '', aiInfo = null;
const talk = el('div', { id: 'talk' }), sayBox = el('textarea', { rows: 3, placeholder: '예: 더듬은 말을 빼 줘' }), sendBtn = btn('보내기', () => thinking ? invoke('ai_stop') : send(), 'main'), undoAI = btn('AI가 한 일 되돌리기', () => st.aiEdited ? confirmBox('AI가 일하기 전으로 되돌릴까요?', `AI가 일하는 동안이나 그 뒤에 직접 바꾼 것도 함께 사라집니다. 되돌리기(${CMD}Z)로 다시 살릴 수 있습니다.`, '되돌리기', () => run('undo_ai')) : run('undo_ai'));
const say = (cls, t) => { const p = el('p', { className: cls, textContent: t }); talk.append(p); p.scrollIntoView({ block: 'end' }); return p; };
const STEP = { get_state: '상태 보는 중', get_transcript: '대본 읽는 중', make_transcript: '대본 만드는 중', auto_captions: '자막 만드는 중', cut_words: '말 지우는 중', restore_words: '말 되살리는 중', snapshot: '장면 보는 중', auto_improve: '다듬는 중', update_settings: '설정 바꾸는 중', create_motion: '모션 그래픽 만드는 중', generate_image: '이미지 만드는 중', generate_video: '영상 만드는 중', generate_voice: '음성 만드는 중', generate_sound_effect: '효과음 만드는 중', generate_music: '음악 만드는 중', wait_job: '다 만들어지기를 기다리는 중', list_recordings: '녹화 찾는 중', list_assets: '보관함 보는 중', add_text: '글자 넣는 중', add_effect: '효과 거는 중', import_media: '파일 가져오는 중', export: '내보내기 시작하는 중' };
const EXAMPLES = ['자막 만들어 줘', '말 없는 부분 잘라 줘', '자막을 더 크게, 위쪽으로 옮겨 줘', '맨 앞 3초에 제목 넣어 줘', '여기부터 끝까지 얼굴 크게', '여기에 핵심 세 가지를 움직이는 목록으로 넣어 줘'];
const jobOf = k => aiInfo?.jobs.find(j => j.job === k);
async function who() { aiInfo = await invoke('ai_view'); const j = jobOf('chat'); whoText = j.options.find(o => o.id === j.choice.provider).label + (j.choice.model ? ` · ${j.choice.model}` : ''); if ($('who')) $('who').textContent = whoText; return aiInfo; }
const showExamples = () => { if (!talk.childElementCount) talk.append(el('div', { className: 'examples' }, hint('하고 싶은 것을 말하면 바로 적용합니다. 예를 들면:'), EXAMPLES.map(e => btn(e, () => { sayBox.value = e; sayBox.focus(); })))); };
function chatPanel() {
  showExamples();
  if (!talk.querySelector('.examples')) setTimeout(() => { talk.scrollTop = talk.scrollHeight; }, 0);
  return el('div', { className: 'chat' }, el('div', { className: 'bar' }, el('button', { id: 'who', className: 'dim', textContent: whoText, title: '다른 AI로 바꾸기', onclick: () => settings('ai') }), el('span', { className: 'gap' }), undoAI, btn('새 대화', newChat)), talk, el('div', { className: 'write' }, sayBox, sendBtn), hint('적은 글과 편집 정보(시간, 자막 글자, 대본, 파일 이름과 폴더 위치)가 고른 AI로 전송됩니다. 영상 파일은 보내지 않지만, AI가 장면을 확인할 때는 그 장면 그림이 전송됩니다.'));
}
function setThinking(v) { thinking = v; sendBtn.textContent = v ? '멈추기' : '보내기'; }
async function newChat() { await invoke('ai_new'); go('chat'); }
async function send(extra) {
  const t = sayBox.value.trim(); if (!t) return;
  if (!aiInfo || jobOf('chat')?.ready) { await who(); const lack = jobOf('chat')?.ready; if (lack) return needAI(lack); }   // 그사이 설치하거나 키를 넣었을 수 있어 다시 본다
  try { await invoke('ai_send', { text: t, extra: typeof extra === 'string' ? extra : null }); sayBox.value = ''; } catch (e) { toast(String(e)); }
}
sayBox.onkeydown = e => { e.stopPropagation(); if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); if (e.repeat) return; if (thinking) toast('AI가 아직 일하고 있습니다. 끝난 다음에 보내거나, 멈추기를 누르세요.'); else send(); } };
// 메신저에서 시킨 말도 같은 대화로 이어지므로, 시작과 끝을 모두 앱이 알려 주는 대로 그린다.
listen('ai', ({ payload: p }) => {
  if (p.start) { talk.querySelector('.examples')?.remove(); if (p.from) say('step', p.from + '에서 온 말'); say('me', p.start); setThinking(true); return say('step', '생각하는 중'); }
  if (p.new) { talk.replaceChildren(); return showExamples(); }
  if (p.stopped) { setThinking(false); return say('step', '멈췄습니다'); }
  if (p.step) { const t = STEP[p.step] || (p.step.startsWith('mcp__') ? '바깥 도구 쓰는 중' : '고치는 중'), last = talk.lastElementChild; if (!(last?.className === 'step' && last.textContent === t)) say('step', t); return; }
  const t = p.error || p.done || '끝났습니다';
  setThinking(false); say(p.error ? 'err' : 'ai', t); refresh();
  if (!st.open || tab !== 'chat') { const s = t.trim().split('\n')[0]; toast('AI: ' + (s.length > 90 ? s.slice(0, 90) + '…' : s), ...(st.open ? ['AI 탭 보기', () => go('chat')] : [])); }
});

// ── 만들기 ──
const MAKES = { motion: '모션', image: '이미지', video: '영상', voice: '음성', sfx: '효과음', music: '음악' };
const made = { kind: 'motion', template: 'title', provider: {}, text: {}, seconds: { motion: 4, image: 4, video: 6, music: 30, sfx: 2 }, accent: '#21CCD6', transparent: true, put: 'layer', voice: '', speed: 1, shape: '', image: '', volume: { voice: 1, sfx: .8, music: .15 }, pick: { sfx: 'whoosh', music: 'calm' }, code: '' };
let makeInfo = null, paidVoices = null;
// 만든 것을 쓸 때 지켜야 할 조건(2026-12 각 회사의 글에서 확인). 자세한 것은 README에 있다.
const VOICE_RULE = () => MAC ? '맥에 들어 있는 목소리로 읽습니다. 애플의 약관이 개인적인 용도만 허락해서, 공개로 올리는 영상에는 쓸 수 없습니다. 공개할 영상이면 직접 녹음하거나 유료 요금제의 ElevenLabs를 쓰세요.' : '윈도우에 들어 있는 목소리로 읽습니다. 마이크로소프트의 사용권에는 공개하는 영상에 써도 되는지가 적혀 있지 않습니다. 확실히 하려면 직접 녹음하거나 유료 요금제의 ElevenLabs를 쓰세요.';
const REMOTION_RULE = 'Remotion은 개인과 3명 이하 회사(대표와 외주 인력도 셉니다), 비영리 단체는 무료이고, 더 큰 회사는 유료 이용권이 필요합니다. 학교와 공공기관은 먼저 Remotion의 허락을 받아야 합니다 (remotion.dev/docs/license).';
const ELEVEN_RULE = k => k === 'music' ? '음악은 유료 요금제에서만 만들 수 있고, 요금제에 따라 회사에서 쓰는 것이 제한되며, 영화·TV·라디오·상업 게임에는 쓸 수 없습니다 (elevenlabs.io/music-terms). 설명에 가수나 작곡가의 이름, 노래나 앨범의 제목, 가사를 적지 마세요.' : 'ElevenLabs의 무료 요금제로 만든 것은 수익이 나는 영상에 쓸 수 없고, 공개할 때 출처를 밝혀야 합니다.';
const AI_RULE = '공개할 때는 AI로 만든 것임을 밝히고, 실제 있는 사람의 모습을 허락 없이 진짜처럼 만들지 마세요.';
const loadMake = () => invoke('make_options').then(o => { makeInfo = o; if (st.open && tab === 'make') { leftKey = ''; calm(drawLeft); } }).catch(e => toast(String(e)));
function makePanel() {
  const box = el('div', {}), k = made.kind, again = () => box.replaceWith(makePanel());
  box.append(chips(MAKES, k, v => { made.kind = v; again(); }));
  if (!makeInfo) { loadMake(); box.append(hint('불러오는 중…')); return box; }
  const info = makeInfo.kinds.find(x => x.id === k), local = makeInfo.engines.filter(e => e.makes === k), src = { ...Object.fromEntries(info.providers.map(p => [p.id, p.label])), ...Object.fromEntries(local.map(e => ['engine:' + e.id, e.name + ' (직접 연결)'])) };
  const cur = src[made.provider[k]] ? made.provider[k] : local.length && !info.providers.some(p => p.id === 'system') ? 'engine:' + local[0].id : info.chosen in src ? info.chosen : Object.keys(src)[0], free = cur === 'system', prov = info.providers.find(p => p.id === cur), { square, ...long } = SHAPES;
  const shapes = k === 'video' && !cur.startsWith('engine:') ? long : SHAPES, [W, H] = st.canvas || [16, 9], own = W > H ? 'wide' : W < H ? 'tall' : 'square', shape = [made.shape, own, 'wide'].find(x => shapes[x]);   // 고르지 않았으면 프로젝트의 모양. Gemini의 영상에는 정사각이 없다
  const solid = k === 'motion' && lacks('clear'), put = solid && made.put === 'layer' ? 'clip' : made.put;   // 뒤가 비치지 않는 그래픽을 위에 얹으면 영상을 가린다
  const out = [], area = (ph, rows = 3) => el('textarea', { rows, value: made.text[k] || '', placeholder: ph, oninput: e => { made.text[k] = e.target.value; } }), num = (label, key, lo, hi, step) => slider(label, made.seconds[key], lo, hi, step, v => { made.seconds[key] = v; cost(); }, v => v + '초');
  if (Object.keys(src).length > 1) out.push(line('만드는 곳', el('select', { onchange: e => { made.provider[k] = e.target.value; again(); } }, Object.entries(src).map(([a, b]) => el('option', { value: a, textContent: b, selected: a === cur })))));
  if (k === 'motion') {
    out.push(el('div', { className: 'chips' }, [...makeInfo.templates, { id: 'code', label: '코드', hint: 'Remotion 컴포넌트(TSX)를 직접 씁니다' }].map(t => btn(t.label, () => { made.template = t.id; again(); }, t.id === made.template ? 'on' : ''))));
    out.push(hint(made.template === 'code' ? 'Remotion 컴포넌트(TSX)를 직접 씁니다. 잘 모르겠으면 AI 탭에서 말로 부탁하세요.' : makeInfo.templates.find(t => t.id === made.template).hint));
    out.push(made.template === 'code' ? el('textarea', { rows: 10, className: 'code', spellcheck: false, value: made.code, placeholder: "import {useCurrentFrame} from 'remotion';\nexport default function Scene() { … }", oninput: e => made.code = e.target.value }) : area({ title: '제목\n부제목', lower: '이름\n직함', points: '핵심 세 가지\n첫째\n둘째\n셋째', number: '98%\n만족한 사람', outro: '감사합니다\n다음 영상에서 만나요' }[made.template], 4));
    out.push(num('길이', 'motion', 1, 30, .5), solid ? hint('윈도우에서는 뒤가 비치는 그래픽을 아직 영상 위에 얹을 수 없습니다. 이어 붙이거나 보관함에 넣을 수 있습니다.') : toggleBox('뒤가 비치게', made.transparent, v => made.transparent = v), line('강조 색', el('input', { type: 'color', value: made.accent.toLowerCase(), onchange: e => made.accent = e.target.value.toUpperCase() })));
  } else if (k === 'image' || k === 'video') {
    out.push(area(k === 'image' ? '어떤 그림인지 (예: 노트북이 놓인 밝은 책상, 위에서 본 모습)' : '어떤 장면인지 (예: 카메라가 천천히 다가가는 새벽 도시)', 4), line('모양', chips(shapes, shape, v => { made.shape = v; again(); })));
    if (k === 'image') out.push(num('보여 줄 시간', 'image', 1, 20, .5), cur === 'openai' ? toggleBox('배경 투명하게', !!made.clear, v => made.clear = v) : null);
    else out.push(num('길이', 'video', 3, 15, 1), line('시작 그림', made.image ? el('span', { textContent: base(made.image) }) : null, btn(made.image ? '빼기' : '고르기…', async () => { made.image = made.image ? '' : (await pickFiles('첫 장면으로 쓸 그림을 고르세요', ['image']))[0] || ''; again(); })));
  } else if (k === 'voice') {
    out.push(area('읽을 글을 적으세요', 5));
    if (free) out.push(makeInfo.voices.length ? line('목소리', el('select', { onchange: e => made.voice = e.target.value }, makeInfo.voices.map(v => el('option', { value: v, textContent: v, selected: v === made.voice })))) : hint('이 컴퓨터에 한국어 목소리가 없습니다.'));
    else if (cur === 'elevenlabs' && prov?.ready) out.push(line('목소리', paidVoices ? el('select', { onchange: e => made.paidVoice = e.target.value }, paidVoices.map(([id, n]) => el('option', { value: id, textContent: n, selected: id === made.paidVoice }))) : btn('목소리 불러오기', async () => { try { paidVoices = await invoke('paid_voices'); made.paidVoice = paidVoices[0]?.[0]; again(); } catch (e) { toast(String(e)); } })));
    if (free || cur === 'elevenlabs') out.push(slider('빠르기', Math.min(made.speed, free ? 1.5 : 1.2), .7, free ? 1.5 : 1.2, .05, v => made.speed = v, v => v.toFixed(2) + '배'));
  } else {
    const o = Object.fromEntries(k === 'sfx' ? makeInfo.effects : makeInfo.moods);
    out.push(free ? chips(o, made.pick[k], v => { made.pick[k] = v; again(); }) : area(k === 'sfx' ? '어떤 소리인지 (예: 유리컵이 톡 부딪히는 소리)' : '어떤 음악인지 (예: 차분한 피아노, 기술 소개 영상 배경)'));
    if (k === 'music' || !free) out.push(num('길이', k, k === 'music' ? 5 : 1, k === 'music' ? 180 : 20, 1));
  }
  if (made.volume[k] != null) out.push(slider('소리 크기', made.volume[k], 0, k === 'music' ? 1 : 2, .05, v => made.volume[k] = v));
  if (['motion', 'image', 'video'].includes(k)) out.push(line('놓을 곳', chips({ ...(solid ? {} : { layer: '위에 얹기' }), clip: '이어 붙이기', none: '보관함만' }, put, v => { made.put = v; again(); })));
  const price = el('p', { className: 'hint' });
  const foot = c => cur.startsWith('engine:') ? '직접 연결한 모델로 만듭니다. 영어로 자세히 쓰면 결과가 더 좋은 모델이 많습니다. 결과를 어디에 써도 되는지는 그 모델의 이용 조건을 확인하세요.'
    : k === 'motion' ? (makeInfo.motionReady ? '' : '처음 한 번은 Remotion(약 1GB)을 내려받느라 몇 분 걸립니다. ') + '정해진 틀 말고 자유로운 모양은 AI 탭에서 말로 부탁하세요. ' + REMOTION_RULE
    : free && k === 'voice' ? VOICE_RULE()
    : free ? '이 컴퓨터에서 계산해 만드는 간단한 소리입니다. 어디에나 조건 없이 쓸 수 있습니다.'
    : `쓴 내용이 ${src[cur]}(으)로 전송되고 그 계정에서 돈이 나갑니다${c ? ` (${c})` : ''}. ${cur === 'elevenlabs' ? '' : '금액은 공개된 가격으로 어림한 값입니다. '}시작하기 전에 한 번 더 묻습니다. ${cur === 'elevenlabs' ? ELEVEN_RULE(k) : AI_RULE}`;
  function cost() { price.textContent = foot(null); if (!free && !cur.startsWith('engine:')) invoke('make_cost', { r: request() }).then(c => price.textContent = foot(c)).catch(() => {}); }
  setTimeout(cost, 0);
  const ready = cur.startsWith('engine:') || free || prov?.ready;
  out.push(price, ready ? el('button', { className: 'main wide', textContent: '만들기', onclick: start }) : btn('API 키 넣기', () => settings('ai', { image: 'image', video: 'video', voice: 'voice', sfx: 'sound', music: 'music' }[k]), 'wide'));
  if (k === 'motion' && !makeInfo.motionReady) out.push(btn('Node.js 받는 곳 열기…', () => visit('node'), 'link'));
  if (k === 'image' || k === 'video') out.push(btn('내 컴퓨터의 모델 연결하기…', () => settings('makers'), 'link'));
  out.push(el('div', { id: 'jobs' })); setTimeout(drawJobs, 0);
  function request() {
    const free2 = free && (k === 'sfx' || k === 'music'), prompt = free2 ? made.pick[k] : made.text[k] || '', m = marked();
    const a = { kind: k, prompt, seconds: made.seconds[k], shape, put, start: m ? m[0] : put === 'clip' ? undefined : now, end: m && put === 'layer' && k !== 'sfx' ? m[1] : undefined, volume: made.volume[k], speed: free ? made.speed : Math.min(made.speed, 1.2), accent: made.accent, transparent: k === 'motion' ? made.transparent && !solid : cur === 'openai' && !!made.clear };
    if (cur.startsWith('engine:')) a.engine = cur.slice(7); else a.provider = cur;
    if (k === 'motion') { if (made.template === 'code') a.code = made.code; else a.template = made.template; }
    if (k === 'motion' && !a.transparent) a.scale = 1;
    if (k === 'voice') { delete a.seconds; a.put = 'layer'; const v = free ? made.voice || makeInfo.voices[0] : made.paidVoice; if (v) a.voice = v; } else if (k === 'sfx' || k === 'music') a.put = 'layer';
    if (k === 'video' && made.image) a.imagePath = made.image;
    for (const x in a) if (a[x] === undefined) delete a[x];
    return a;
  }
  async function start(e) {
    const b = e?.target; if (b) { b.disabled = true; setTimeout(() => b.disabled = false, 1000); }   // 두 번 눌러도 하나만 만든다
    const a = request(), run1 = () => run('make', a, true);
    if (!(a.code ?? a.prompt).trim()) return toast('무엇을 만들지 먼저 적어 주세요');
    let c = null; try { c = await invoke('make_cost', { r: a }); } catch (e) { return toast(String(e)); }
    if (c) confirmBox(`${MAKES[k]} 만들기`, `이 작업은 돈이 듭니다 (${c}). 적은 내용${a.imagePath ? '과 고른 그림' : ''}이 ${src[cur]}(으)로 전송됩니다. 시작할까요?`, '시작', run1);
    else if (k === 'motion' && !makeInfo.motionReady) confirmBox('그래픽 도구 내려받기', '움직이는 그래픽을 만드는 도구(Remotion, 약 1GB)를 인터넷에서 내려받습니다. 처음 한 번만 하고 몇 분 걸립니다. Node.js(nodejs.org, LTS)가 설치되어 있어야 합니다. ' + REMOTION_RULE, '내려받고 만들기', run1);
    else run1();
  }
  box.append(...out.filter(Boolean));
  return box;
}
let jobs = [];
const jobNote = j => j.note || { running: '만드는 중', done: '다 됐습니다', failed: '만들지 못했습니다' }[j.state] || '';
/** 진행만 바뀌었으면 글자와 막대만 고친다. 줄을 새로 만들면 멈추기 단추를 누르는 순간에 사라진다. */
function drawJobs() {
  const box = $('jobs'); if (!box) return;
  const list = [...jobs].reverse().slice(0, 12), key = JSON.stringify(list.map(j => [j.id, j.state, !!j.path]));
  if (box.dataset.key === key) return [...box.querySelectorAll('.job')].forEach((r, i) => { const p = r.querySelector('progress'), v = list[i].progress; r.querySelector('small').textContent = jobNote(list[i]); if (p) { if (v == null) p.removeAttribute('value'); else p.value = v; } });
  if (held) return calm(drawJobs);
  box.dataset.key = key;
  box.replaceChildren(...(list.length ? [el('h3', { textContent: '작업' })] : []), ...list.map(j => el('div', { className: 'job ' + j.state }, el('div', {}, el('b', { textContent: `${MAKES[j.kind]} · ${j.title}` }), el('small', { textContent: jobNote(j) }), j.state === 'running' ? el('progress', { max: 1, ...(j.progress != null ? { value: j.progress } : {}) }) : null),
    j.state === 'running' ? tool('close', '멈추기', () => run('cancel_job', { id: j.id }, true)) : j.path ? tool('folder', '폴더에서 보기', () => reveal(j.path)) : null)));
}
listen('jobs', e => { const was = jobs; jobs = e.payload; drawJobs(); for (const j of jobs) if (j.state !== 'running' && was.find(w => w.id === j.id)?.state === 'running') { if (j.state === 'done') { PANELS.asset.load?.(); if (j.kind === 'motion' && makeInfo) makeInfo.motionReady = true; } if (!st.open || tab !== 'make') toast(j.state === 'done' ? `${MAKES[j.kind]} 만들기가 끝났습니다. ${j.note}`.trim() : `${MAKES[j.kind]}: ${j.note}`); } });

// ── 설정 ──
const copyText = t => { const a = el('textarea', { value: t }); document.body.append(a); a.select(); document.execCommand('copy'); a.remove(); toast('복사했습니다'); };
const visit = what => invoke('visit', { what }).catch(e => toast(String(e)));
function settings(page = 'general', job = 'chat') {
  const nav = el('nav'), body = el('div', { className: 'page scroll' }), names = { general: '일반', ai: 'AI 고르기', remote: '메신저', makers: '로컬 모델', links: '외부 도구' };
  // 쪽마다 새 상자에 그린다. 늦게 온 답이 이미 넘긴 쪽을 덮지 않게.
  const show = p => { nav.replaceChildren(...Object.entries(names).map(([k, v]) => btn(v, () => show(k), k === p ? 'on' : ''))); const page = el('div'); body.replaceChildren(page); Promise.resolve(PAGES[p](page, job)).catch(e => toast(String(e))); };
  modal('설정', el('div', { className: 'setbody' }, nav, body), { cls: 'big', onclose: () => { loadMake(); who().then(() => { if (!st.open) loadHome(); else if (['media', 'asset', 'script', 'caption'].includes(tab)) go(tab); }); } }); show(page);
}
let remoteKind = 'telegram', remoteBox = null;
// 토큰을 적는 중이면 다시 그리지 않는다. 적던 것이 지워진다.
listen('remote', () => { if (remoteBox?.isConnected && !remoteBox.querySelector('input[type=password]')?.value) PAGES.remote(remoteBox).catch(() => {}); });
const field = (label, ...kids) => { for (const k of kids) if (k?.matches?.('input,textarea,select')) k.setAttribute('aria-label', label); return el('div', { className: 'field' }, el('label', { textContent: label }), el('div', { className: 'inline' }, ...kids)); };
/** 누르는 중이면 손을 뗀 다음에 바꾼다 */
const fill = (box, ...kids) => calm(() => box.replaceChildren(...kids.filter(Boolean)));
// 자기 AI를 붙이는 데 필요한 것들. 여는 주소는 main.rs의 visit에 정해 둔 것뿐이다. 명령은 두 회사의 설치 안내에 적힌 그대로다(2026-12 확인).
const TERMINAL = MAC ? '터미널을 엽니다. ⌘와 스페이스를 함께 누르고 "터미널"이라고 적은 뒤 Enter를 누르면 됩니다.' : '터미널을 엽니다. 시작 단추를 오른쪽 단추로 누르고 "터미널"이나 "Windows PowerShell"을 고르면 됩니다.';
const SETUP = {
  claudeCode: { guide: 'claudeInstall', note: 'Claude의 유료 요금제(Pro 이상)가 있어야 합니다. 무료 계정으로는 쓸 수 없습니다. 구독은 본인만 쓰게 되어 있습니다.',
    install: MAC ? 'curl -fsSL https://claude.ai/install.sh | bash && ~/.local/bin/claude auth login' : 'irm https://claude.ai/install.ps1 | iex; & "$env:USERPROFILE\\.local\\bin\\claude.exe" auth login',
    login: MAC ? 'PATH="$HOME/.local/bin:$PATH" claude auth login' : '$env:Path = "$env:USERPROFILE\\.local\\bin;$env:Path"; claude auth login' },
  codex: { guide: 'codexInstall', note: 'ChatGPT Plus 이상이면 됩니다. 설치 끝에 Start Codex now? 라고 물으면 n을 누르세요. 구독은 본인만 쓰게 되어 있습니다.',
    install: MAC ? 'curl -fsSL https://chatgpt.com/codex/install.sh | sh && ~/.local/bin/codex login' : 'powershell -ExecutionPolicy ByPass -c "irm https://chatgpt.com/codex/install.ps1 | iex"; & "$env:LOCALAPPDATA\\Programs\\OpenAI\\Codex\\bin\\codex.exe" login',
    login: MAC ? 'PATH="$HOME/.local/bin:$PATH" codex login' : '$env:Path = "$env:LOCALAPPDATA\\Programs\\OpenAI\\Codex\\bin;$env:Path"; codex login' },
};
/** 설치하고(install) 로그인하는, 또는 로그인만 하는(login) 순서 */
const setup = (id, name, how, again) => { const s = SETUP[id], first = how === 'install'; return section(first ? `${name} 설치하고 로그인하기` : `${name}에 로그인하기`,
  el('ol', { className: 'steps' }, [TERMINAL, '아래 한 줄을 복사해 붙여 넣고 Enter를 누릅니다.' + (first ? ' 받는 동안 아무 말이 없을 수 있습니다.' : ''), '브라우저가 열리면 쓰던 계정으로 로그인합니다.', '여기로 돌아와 "다시 확인"을 누릅니다.' + (first ? ' 그래도 없다고 나오면 DuoCut을 껐다 켭니다.' : '')].map(t => el('li', {}, t))),
  field('붙여 넣을 한 줄', el('code', { textContent: s[how] }), btn('복사', () => copyText(s[how]))), hint(s.note),
  el('div', { className: 'two' }, btn('다시 확인', again, 'main'), btn('자세한 안내 열기', () => visit(s.guide)))); };
const KEYTIP = { anthropic: '만들 때 작업 공간(workspace)을 하나 고르세요. 키는 한 번만 보이니 바로 복사해 넣으세요.', openai: 'ChatGPT 구독과는 따로 돈을 냅니다. 결제 수단을 먼저 넣어야 할 수 있습니다.', gemini: '만 18세부터 쓸 수 있습니다. 새 키는 켜지는 데 1분쯤 걸릴 수 있으니, 바로 안 되면 조금 뒤에 다시 해 보세요.', elevenlabs: '키에 제한을 걸었다면 목소리, 효과음, 음악, 받아쓰기 가운데 쓸 것을 켜 두세요.' };
const PAGES = {
  async general(box) {
    const g = await invoke('general'), keep = async f => { try { await f(); } catch (e) { toast(String(e)); } PAGES.general(box); };
    const cmd = key => `claude mcp add --scope user --transport http duocut ${g.url} --header "Authorization: Bearer ${key}"`, toml = key => `[mcp_servers.duocut]\nurl = "${g.url}"\nhttp_headers = { "Authorization" = "Bearer ${key}" }\n`, F = { recordings: '녹화를 찾는 폴더 (바로 아래 폴더까지 봅니다)', assets: '보관함 (만든 것과 자주 쓰는 재료)', exports: '내보낸 영상이 가는 폴더' };
    fill(box, section('폴더', ...g.folders.map(f => field(F[f.id], el('code', { textContent: f.path }), f.fixed ? null : btn('바꾸기…', async () => { const to = await pickFolder(F[f.id]); if (to) keep(() => invoke('set_folder', { what: f.id, path: to })); }), f.picked && !f.fixed ? btn('기본으로', () => keep(() => invoke('set_folder', { what: f.id, path: null }))) : null, btn('열기', () => reveal(f.id))))),
      section('바깥 AI에서 지시받기 (MCP)', toggleBox('이 컴퓨터의 다른 AI 프로그램이 DuoCut을 조종하게 하기', g.outside, on => keep(() => invoke('set_outside', { on, fresh: false }))),
        ...(g.key && g.url ? [field('Claude Code에 연결하는 명령', el('code', { textContent: cmd('●●●●●●') }), btn('명령 복사', () => copyText(cmd(g.key)))), hint('터미널에 붙여 넣고 Enter를 누르면 됩니다. 전에 연결했다면 먼저 claude mcp remove duocut --scope user 를 실행하세요.'), field('Codex에 연결하는 설정', el('code', { textContent: (MAC ? '~/.codex/config.toml' : '%USERPROFILE%\\.codex\\config.toml') + ' 파일의 끝에 붙여 넣으세요' }), btn('설정 복사', () => copyText(toml(g.key)))), field('다른 프로그램에 넣을 주소와 키', el('code', { textContent: g.url }), btn('주소 복사', () => copyText(g.url)), btn('키 복사', () => copyText(g.key))), el('div', { className: 'two' }, btn('키 새로 만들기', () => confirmBox('키를 새로 만들까요?', '지금 연결해 둔 프로그램은 새 키를 넣을 때까지 쓸 수 없습니다. Claude Code는 claude mcp remove duocut --scope user 를 실행한 뒤 새 명령을 다시 붙여 넣으세요.', '새로 만들기', () => keep(() => invoke('set_outside', { on: true, fresh: true })))))] : []),
        g.outside && g.busyPort ? el('p', { className: 'warn', textContent: '다른 프로그램이 DuoCut의 연결 번호를 쓰고 있어서 지금은 바깥 AI가 접속할 수 없습니다. 그 프로그램을 끄고 DuoCut을 다시 켜 주세요. 연결해 둔 AI가 그사이 그 프로그램에 키를 보냈을 수 있으니, 다시 켠 뒤에 키를 새로 만들어 주세요.' }) : null,
        hint(`켜면 이 키를 아는 프로그램만 이 컴퓨터 안에서 접속할 수 있습니다. 앱이 켜져 있는 동안만 됩니다. 앱 안의 AI는 꺼 두어도 쓸 수 있습니다.
· 묻지 않고 하는 일: 녹화와 프로젝트의 목록과 대본, 장면 그림을 보고, 열어서 고치고, 내보냅니다. 녹화 폴더(바로 아래 폴더까지)와 보관함의 파일, 이미 편집에 쓴 파일을 쓰고, 이 컴퓨터와 집·회사 안의 모델로 무료로 만듭니다.
· 먼저 묻는 일: 돈이 들거나 인터넷으로 보내고 받는 일, 그 밖의 파일을 쓰는 일, AI가 쓴 코드를 돌리는 일입니다. '앱을 끌 때까지 허용'한 것은 다시 묻지 않습니다. 이 연결을 끄거나 키를 새로 만들면 그 허락도 사라집니다.`)),
      section('단축키', el('div', { className: 'keys' }, SHORTCUTS.map(([k, t]) => el('div', {}, el('kbd', { textContent: k }), t)))),
      section('이 앱', hint(`DuoCut ${g.version}\nRust로 만든 무료 오픈소스 영상 편집 앱입니다. 누구나 코드를 보고, 고치고, 나눌 수 있습니다(MIT 라이선스).\n마음에 드시면 깃허브에서 별(Star)을 눌러 주세요. 다른 사람이 찾는 데 도움이 됩니다.\n새 판은 저절로 받지 않습니다. '새 판 받기'에서 받아 덮어쓰면 편집과 설정은 그대로 남습니다.\n독립 프로젝트입니다. Anthropic, OpenAI, Google, ElevenLabs, Remotion, OBS, 텔레그램, 디스코드, 애플, 마이크로소프트가 만들거나 보증하지 않습니다.`), el('div', { className: 'two' }, btn('깃허브에서 보기', () => visit('code')), btn('새 판 받기', () => visit('releases')), btn('문제 알리기', () => visit('issues')), btn('쓰인 공개 소프트웨어', () => reveal('notices')))),
      section('파일과 기록', hint(`편집과 설정을 두는 곳: ${g.data}`), el('div', { className: 'two' }, btn('데이터 폴더 열기', () => reveal('data')), btn('기록 열기', () => reveal('log'))), hint('문제를 알릴 때 기록이 도움이 됩니다. 파일 이름이 적혀 있을 수 있으니 보내기 전에 한 번 읽어 보세요.')));
  },
  async remote(box) {
    remoteBox = box;
    const all = await invoke('remote_view'), v = all.find(x => x.id === remoteKind), again = () => PAGES.remote(box), T = v.id === 'telegram', keep = async (f, then) => { try { await f(); then?.(); } catch (e) { toast(String(e)); } again(); };
    const steps = l => el('ol', { className: 'steps' }, l.map(t => el('li', {}, t))), out = [];
    out.push(section('', chips(Object.fromEntries(all.map(x => [x.id, x.label + (x.owner ? ' ✓' : '')])), v.id, k => { remoteKind = k; again(); })));
    const dead = v.on && v.state === 'dead';
    if (dead) out.push(section('', el('p', { className: 'warn', textContent: v.note }), hint('토큰을 새로 넣으면 휴대폰과 짝도 다시 맺습니다.')));
    if (!v.on || dead) {
      const i = el('input', { type: 'password', autocomplete: 'off', placeholder: T ? '숫자:영문 모양의 토큰' : '봇의 토큰' }), join = () => i.value.trim() && keep(() => invoke('remote_connect', { kind: v.id, token: i.value }));
      i.onkeydown = e => { if (e.key === 'Enter' && !e.isComposing) join(); };
      out.push(section(`${v.label}${T ? '으로' : '로'} 시키기`, hint('밖에서도 휴대폰으로 편집을 시키고, 장면 그림과 완성 영상을 받을 수 있습니다. 나만 쓰는 봇을 하나 만들면 됩니다.'), steps(T
        ? [['텔레그램에서 ', btn('BotFather 열기', () => visit('botfather'), 'inlink'), '를 누르고 /newbot 을 보냅니다.'], '봇의 이름과 아이디(bot으로 끝나는 영문)를 정하면 토큰을 줍니다.', '토큰을 아래에 붙여 넣고 연결을 누릅니다.']
        : [[btn('디스코드 개발자 페이지', () => visit('discordApps'), 'inlink'), '에서 New Application을 눌러 앱을 만듭니다.'], '왼쪽 Bot 메뉴에서 Reset Token을 눌러 토큰을 받습니다.', '토큰을 아래에 붙여 넣고 연결을 누릅니다.']),
        field(`봇의 토큰 (${VAULT}에만 저장)`, i, btn('연결', join, 'main')), dead ? btn('연결 끊기', () => keep(() => invoke('remote_disconnect', { kind: v.id })), 'link') : null));
    } else {
      const S = { off: ['warn', '꺼져 있습니다'], connecting: ['warn', '잇는 중…'], online: ['good', `${v.name}: 이어져 있습니다`], trouble: ['warn', '다시 잇는 중: ' + v.note] }[v.state];
      out.push(section('', el('p', { className: S[0], textContent: S[1] })));
      if (v.owner) out.push(section('짝', field('지시할 수 있는 사람', el('code', { textContent: v.owner }), btn('시험 메시지', async () => { try { await invoke('remote_test', { kind: v.id }); toast('보냈습니다. 휴대폰을 확인해 보세요'); } catch (e) { toast(String(e)); } })), toggleBox('컴퓨터에서 내보낸 영상도 보내기', v.exports, on => keep(() => invoke('remote_exports', { kind: v.id, on }))), hint('메신저에서 시킨 영상은 이 스위치와 상관없이 그 방으로 보냅니다. ' + (T ? '50MB' : '20MB') + '보다 크면 작은 사본을 만들어 보내고, 원본은 컴퓨터에 그대로 있습니다.')));
      else if (v.code) out.push(section('휴대폰과 짝 맺기', el('p', { className: 'code8', textContent: v.code.text }), steps(T
        ? ['휴대폰에서 아래 주소를 열고 시작을 누릅니다. 주소를 나에게 보내 두면 편합니다.', '또는 텔레그램에서 봇을 찾아 위의 번호를 그대로 보냅니다.']
        : [['봇을 ', btn('내 서버에 초대', () => visit('discord'), 'inlink'), '합니다. 서버가 없으면 나만 있는 서버를 하나 만드세요.'], '서버의 멤버 목록에서 봇을 눌러 메시지(DM)로 위의 번호를 보냅니다.']), v.code.link ? field(T ? '휴대폰에서 열 주소' : '초대 주소', el('code', { textContent: v.code.link }), btn('복사', () => copyText(v.code.link))) : null, hint(`번호는 ${v.code.minutes}분 동안 한 번만 쓸 수 있습니다. 다섯 번 틀리면 버립니다.`)));
      else out.push(hint('짝을 맺은 사람이 없습니다. 번호를 새로 만들어 주세요.'));
      out.push(section('', el('div', { className: 'two' }, btn(v.owner ? '짝 바꾸기' : '번호 새로 만들기', () => v.owner ? confirmBox('짝을 바꿀까요?', `${v.owner}님은 더 이상 시킬 수 없게 됩니다.`, '바꾸기', () => keep(() => invoke('remote_code', { kind: v.id }))) : keep(() => invoke('remote_code', { kind: v.id }))), btn('연결 끊기', () => confirmBox(`${v.label} 연결을 끊을까요?`, '이 컴퓨터에 저장된 토큰과 짝을 지웁니다. 봇 자체는 메신저에 그대로 남습니다.', '끊기', () => keep(() => invoke('remote_disconnect', { kind: v.id }))), 'bad'))));
    }
    out.push(section('알아 두기', hint(`· 이 컴퓨터가 켜져 있고 DuoCut이 열려 있어야 합니다. 꺼져 있는 동안 온 말은 하지 않습니다${v.id === 'telegram' ? '(켜기 전 3분 안에 온 것은 합니다)' : ''}.\n· 컴퓨터가 잠들면 말을 받지 못합니다. 밖에서 쓰려면 자동으로 잠들지 않게 해 두고, 노트북은 덮지 마세요. 시킨 일을 하는 동안에는 컴퓨터가 저절로 잠들지 않습니다.\n· 짝을 맺은 한 사람과 봇 둘만 있는 방의 말만 듣습니다.\n· 짝은 내 휴대폰과 맺으세요. 구독으로 로그인한 Claude Code나 Codex는 본인만 쓰게 되어 있습니다.\n· 답, 장면 그림, 완성 영상은 ${v.label}의 서버를 거쳐 가고 대화방에 남습니다. 새어 나가면 안 되는 영상에는 쓰지 마세요.\n· 돈이 들거나 바깥으로 나가는 일은 메신저의 단추로 허락해야 합니다. 컴퓨터에서 ‘앱을 끌 때까지 허용’한 것은 다시 묻지 않습니다.`)));
    fill(box, ...out);
  },
  async ai(box, at) {
    const v = await who(), jobsNav = el('div', { className: 'jobnav' }), main = el('div'), again = j => PAGES.ai(box, j), keep = async f => { try { await f(); } catch (e) { toast(String(e)); } again(at); };
    const j = v.jobs.find(x => x.job === at), c = j.choice, o = j.options.find(x => x.id === c.provider);
    jobsNav.append(...v.jobs.map(x => el('button', { className: x.job === at ? 'on' : '', onclick: () => again(x.job) }, x.label, el('small', { textContent: x.options.find(y => y.id === x.choice.provider).label }))));
    const state = el('p', { className: j.ready ? 'warn' : 'good', textContent: j.ready || (SETUP[c.provider] ? `${o.label}: 설치되어 있습니다. 로그인해 두었다면 바로 쓸 수 있습니다` : `${o.label}: 바로 쓸 수 있습니다`) }), help = el('div');
    if (SETUP[c.provider]) {
      if (j.ready) help.append(setup(c.provider, o.label, 'install', () => again(at)));
      else invoke('ai_signed', { provider: c.provider }).then(ok => { if (ok) state.textContent = `${o.label}: 로그인되어 있습니다. 바로 쓸 수 있습니다`; else if (ok === false) calm(() => { state.className = 'warn'; state.textContent = `${o.label}: 설치되어 있습니다. 아직 로그인하지 않았습니다`; help.append(setup(c.provider, o.label, 'login', () => again(at))); }); }).catch(() => {});   // 모르면(null) 그대로 둔다
    }
    main.append(state, help, ...j.options.map(x => el('button', { className: 'opt' + (x.id === c.provider ? ' on' : ''), onclick: () => keep(() => invoke('ai_choose', { job: at, provider: x.id })) }, x.label + (x.found == null ? '' : x.found ? ' (설치됨)' : ' (설치 필요)'), el('small', { textContent: x.hint }))));
    if (c.provider === 'local') { const to = url => keep(() => invoke('ai_edit', { choice: { ...c, url } })); main.append(field('주소', el('input', { type: 'text', value: c.url, onchange: e => to(e.target.value.trim()) }), btn('Ollama', () => to('http://localhost:11434/v1')), btn('LM Studio', () => to('http://localhost:1234/v1'))), hint('LM Studio는 Developer 탭에서 서버를 켜야 합니다. 아직 없다면 아래에서 받으세요.'), el('div', { className: 'two' }, btn('Ollama 받는 곳', () => visit('ollama')), btn('LM Studio 받는 곳', () => visit('lmstudio')))); }
    if (o.needsKey) { const i = el('input', { type: 'password', autocomplete: 'off', placeholder: o.hasKey ? '저장되어 있습니다. 바꾸려면 새로 넣으세요' : 'API 키' }); main.append(field(`API 키 (${VAULT}에만 저장)`, i, btn('저장', () => i.value && keep(() => invoke('ai_key', { provider: c.provider, key: i.value }))), o.hasKey ? btn('지우기', () => confirmBox('API 키를 지울까요?', `이 컴퓨터에 저장한 ${o.label} 키를 지웁니다. 다시 쓰려면 키를 새로 넣어야 합니다.`, '지우기', () => keep(() => invoke('ai_key', { provider: c.provider, key: '' })))) : ''), el('div', { className: 'two' }, btn('키 받는 곳 열기', () => visit(c.provider + 'Key'))), hint(KEYTIP[c.provider])); }
    if (at === 'chat' && c.provider !== 'system') {
      const must = ['openai', 'gemini', 'local'].includes(c.provider), i = el('input', { type: 'text', value: c.model, placeholder: must ? "'목록 보기'를 눌러 골라 주세요" : '비우면 기본 모델', onchange: e => keep(() => invoke('ai_edit', { choice: { ...c, model: e.target.value.trim() } })) });
      main.append(field('모델', i, btn('목록 보기', async () => { try { const m = await invoke('ai_models', { choice: c }); if (!m.length) return toast(c.provider === 'local' ? '모델이 없습니다. Ollama나 LM Studio에서 모델을 먼저 받아 주세요.' : must ? '고를 목록이 없습니다. 이름을 직접 적어 주세요.' : '고를 목록이 없습니다. 이름을 직접 적거나 비워 두세요.'); const s = el('select', { onchange: () => keep(() => invoke('ai_edit', { choice: { ...c, model: s.value } })) }, el('option', { textContent: '모델 고르기', value: c.model }), m.map(x => el('option', { value: x, textContent: x }))); i.replaceWith(s); } catch (e) { toast(String(e)); } })));
    }
    if (['image', 'video', 'voice', 'sound', 'music'].includes(at)) main.append(hint("내 컴퓨터에서 도는 모델은 '로컬 모델'에서 연결하고, 만들기 탭의 '만드는 곳'에서 고릅니다."));
    fill(box, el('div', { className: 'cols' }, jobsNav, main));
  },
  async makers(box) {
    let list = await invoke('makers'); const save = async l => { try { await invoke('makers_save', { list: l }); PAGES.makers(box); } catch (e) { toast(String(e)); } }, TYPE = { comfy: 'ComfyUI', sd: 'Stable Diffusion WebUI', command: '명령 실행' }, MADE = { image: '이미지', video: '영상', voice: '음성', sfx: '효과음', music: '음악' }, HOME = { comfy: 'http://127.0.0.1:8188', sd: 'http://127.0.0.1:7860' };
    const edit = m => { const d = { ...m }, out = el('small', { className: 'dim' }), form = () => { const b = el('div', { className: 'pad' }, field('이름', el('input', { type: 'text', value: d.name, placeholder: '예: LTX 영상', oninput: e => d.name = e.target.value })), field('방식', chips(TYPE, d.type, v => { d.type = v; if (v === 'sd') d.makes = 'image'; if (HOME[v] && ['', HOME.comfy, HOME.sd].includes(d.address)) d.address = HOME[v]; b.replaceWith(form()); })), field('만드는 것', chips(d.type === 'sd' ? { image: '이미지' } : MADE, d.makes, v => { d.makes = v; b.replaceWith(form()); })),
        d.type === 'command' ? null : field('주소', el('input', { type: 'text', value: d.address, placeholder: HOME[d.type], oninput: e => d.address = e.target.value })),
        d.type === 'sd' ? null : field(d.type === 'command' ? '명령' : '작업 흐름 (API 형식 json)', el('textarea', { rows: 6, className: 'code', spellcheck: false, value: d.body, placeholder: d.type === 'command' ? 'my-model --text {prompt} --out {output}' : '', oninput: e => d.body = e.target.value })), d.type === 'comfy' ? btn('파일에서 불러오기…', async () => { const f = await pickFiles('작업 흐름 파일을 고르세요', ['json']); if (f[0]) try { d.body = await invoke('read_flow', { path: f[0] }); b.replaceWith(form()); } catch (e) { toast(String(e)); } }) : null,
        hint(d.type === 'sd' ? 'WebUI를 --api 를 붙여 켜야 합니다. 윈도우는 webui-user.bat의 COMMANDLINE_ARGS에 --api 를 적습니다.' : d.type === 'command' ? '{prompt}와 {output}은 꼭 있어야 합니다. {seconds} {width} {height} {seed} {image}도 쓸 수 있습니다. 결과를 {output} 자리의 파일로 저장하는 명령이어야 합니다. ssh나 sh -c처럼 받은 글을 다시 명령으로 푸는 것에는 쓸 수 없습니다. 그럴 때는 스크립트 파일을 만들고 그 안에서 받아 쓰세요. 키나 토큰은 명령에 직접 적지 마세요. 설정 파일에 그대로 저장되고, 도는 동안 다른 프로그램이 볼 수 있습니다.' : "ComfyUI에서 'File > Export Workflow (API)'로 저장한 JSON입니다. 설명을 넣을 칸은 자동으로 찾습니다. 직접 정하려면 {{prompt}} {{seconds}} {{frames}} {{width}} {{height}} {{seed}} {{image}}를 적으세요. 영상은 mp4로 저장하는 흐름이어야 합니다. ComfyUI 데스크톱 앱은 8188번이 쓰이고 있으면 다른 번호로 열리니, 연결되지 않으면 그 앱의 설정에서 번호를 보세요."), el('div', { className: 'ends' }, btn('연결 확인', async () => { try { out.textContent = await invoke('maker_ping', { maker: d }); } catch (e) { out.textContent = String(e); } }), out, el('span', { className: 'gap' }), btn('저장', async () => { try { await invoke('makers_save', { list: list.some(x => x.id === d.id) ? list.map(x => x.id === d.id ? d : x) : [...list, d] }); w.shut(); PAGES.makers(box); } catch (e) { toast(String(e)); } }, 'main'))); return b; }; const w = modal('로컬 모델', form()); };
    fill(box, section('내 컴퓨터에서 도는 생성 모델', hint('이미 설치해 둔 모델을 연결하면 돈을 들이지 않고 만들 수 있습니다. DuoCut은 모델을 내려받지 않습니다. 명령은 이 컴퓨터에서 그대로 실행되니 믿을 수 있는 것만 넣으세요.'), ...list.map(m => el('div', { className: 'file' }, el('div', {}, m.name, el('small', { textContent: `${TYPE[m.type] || m.type} · ${MADE[m.makes] || m.makes}` })), btn('고치기', () => edit(m)), btn('빼기', () => confirmBox(`'${m.name}'을(를) 뺄까요?`, '적어 둔 주소와 명령, 작업 흐름을 지웁니다. 모델 자체는 그대로 있습니다.', '빼기', () => save(list.filter(x => x.id !== m.id)))))), btn('추가…', () => edit({ id: crypto.randomUUID(), name: '', type: 'comfy', makes: 'image', address: HOME.comfy, body: '' }), 'main')));
  },
  async links(box) {
    const v = await invoke('links'), saved = () => ({ servers: v.servers.map(({ hasKey, takesKey, ...s }) => s), known: v.known, on: v.on }), save = async (f, then) => { f(); try { await invoke('links_save', { saved: saved() }); await then?.(); } catch (e) { toast(String(e)); } PAGES.links(box); };
    const add = () => { const n = el('input', { type: 'text', placeholder: '영문·숫자, 예: videogen' }), k = el('input', { type: 'password', autocomplete: 'off', placeholder: '없으면 비워 두세요' }), e = el('input', { type: 'text', placeholder: '예: VIDEOGEN_API_KEY' }), envBox = field('키를 넘길 환경 변수 이름 (그 도구의 설명서에 나옵니다)', e), t = el('input', { type: 'text', placeholder: 'https://… 또는 실행할 명령', oninput: () => paint() }), paint = () => envBox.hidden = !t.value.trim() || /^https?:/.test(t.value.trim()); paint(); const w = modal('외부 도구 추가', el('div', { className: 'pad' }, field('이름', n), field('주소나 명령', t), envBox, field(`접속 키 (${VAULT}에만 저장)`, k), hint('키를 명령에 직접 적지 마세요. 다른 프로그램이 볼 수 있습니다.'), el('div', { className: 'ends' }, btn('저장', async () => { const s = { id: crypto.randomUUID().replaceAll('-', ''), name: n.value.trim(), target: t.value.trim(), env: envBox.hidden ? '' : e.value.trim(), on: true }; if (k.value && !envBox.hidden && !s.env) return toast('키를 넘길 환경 변수 이름을 적어 주세요'); try { const z = saved(); z.servers.push(s); await invoke('links_save', { saved: z }); if (k.value) await invoke('link_key', { id: s.id, key: k.value }); w.shut(); PAGES.links(box); } catch (e) { toast(String(e)); } }, 'main')))); };
    fill(box, section('외부 도구 (MCP)', hint('다른 회사의 만들기 도구를 앱 안의 AI에 붙입니다. 대화 AI가 Claude Code일 때만 쓸 수 있고, 쓸 때마다 허락을 받습니다. 그 서비스의 요금이나 사용량이 들 수 있습니다.'), ...v.servers.map(s => el('div', { className: 'file' }, el('div', {}, s.name, el('small', { textContent: s.target + (s.hasKey ? ' · 키 있음' : '') })), el('input', { type: 'checkbox', className: 'switch', checked: s.on, title: s.name + ' 쓰기', onchange: e => save(() => s.on = e.target.checked) }), btn('빼기', () => confirmBox(`'${s.name}'을(를) 뺄까요?`, '적어 둔 주소와 저장한 키를 지웁니다.', '빼기', () => save(() => { v.servers = v.servers.filter(x => x !== s); }, () => invoke('link_key', { id: s.id, key: '' })))))), btn('추가…', add, 'main')),
      section('claude.ai에 연결해 둔 도구', ...v.known.map(n => toggleBox(n.replace('claude.ai ', ''), v.on.includes(n), on => save(() => v.on = on ? [...v.on, n] : v.on.filter(x => x !== n)))), btn(v.known.length ? '다시 찾기' : '찾기', async e => { e.target.disabled = true; e.target.textContent = '찾는 중…'; try { const need = await invoke('find_links'); if (need.length) toast('claude.ai에서 다시 로그인해야 하는 것: ' + need.join(', ')); else if (!(await invoke('links')).known.length) toast('claude.ai에 연결해 둔 도구가 없습니다. claude.ai의 커넥터에서 먼저 연결한 뒤 다시 찾아 주세요.', '커넥터 열기', () => visit('connectors')); } catch (x) { toast(String(x)); } PAGES.links(box); })));
  },
};
