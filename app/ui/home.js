'use strict';
// 시작 화면.
const idea = { text: '', shape: 'wide', seconds: '60', voice: true, plan: true };
let homeData = null, homeTurn = 0, shown = 12, recs = null;
/** 녹화 목록. 폴더를 모두 훑는 일이라, 읽는 중이거나 방금 읽었으면 그것을 함께 쓴다. 미디어 탭은 영상을 고칠 때마다 다시 부른다. */
const recordings = () => recs ||= invoke('recordings').finally(() => setTimeout(() => recs = null, 3000));
/** 프로젝트와 녹화를 따로 읽는다. 녹화 폴더가 네트워크에 있어 오래 걸려도 프로젝트는 먼저 보인다. 바뀐 것이 있을 때만 새로 그린다.
 *  그 사이에 다시 읽기 시작했으면(폴더를 바꿨을 때) 늦게 온 예전 답은 버린다. */
function readHome(fail) { const turn = ++homeTurn; for (const r of [invoke('home'), recordings()]) r.then(h => { if (turn !== homeTurn) return; const was = JSON.stringify(homeData); homeData = { ...homeData, ...h }; if (JSON.stringify(homeData) !== was && !st.open) calm(homeLists); }).catch(fail); }
function loadHome() { recs = null; homeBuild(); readHome(e => toast(String(e))); }
/** 목록만 다시 읽는다. 적던 글은 그대로 둔다. */
const freshHome = () => readHome(() => {});
const noFolder = f => `이 폴더를 열 수 없습니다. 디스크가 연결되어 있는지 확인해 주세요: ${f}` + (MAC ? "\n연결되어 있으면 시스템 설정의 '개인정보 보호 및 보안 > 파일 및 폴더'에서 DuoCut을 막지 않았는지 보세요." : '');
const ago = t => { const d = new Date(t * 1000), s = Date.now() / 1000 - t; return s < 3600 ? `${Math.max(1, Math.round(s / 60))}분 전` : s < 86400 ? `${Math.round(s / 3600)}시간 전` : `${d.getMonth() + 1}월 ${d.getDate()}일`; };
function homeBuild() {
  const text = el('textarea', { rows: 3, value: idea.text, placeholder: '무엇에 대한 영상인가요? 꼭 들어갈 내용이 있으면 같이 적어 주세요.\n예: 파일 정리 앱 소개. 문제 → 해결 → 사용법 세 단계 → 마무리', oninput: e => { idea.text = e.target.value; go1.disabled = !idea.text.trim(); }, onkeydown: e => e.stopPropagation() });
  const go1 = btn('AI로 만들기', startIdea, 'main', !idea.text.trim()), opts = el('div', { className: 'opts' }), paint = () => opts.replaceChildren(chips(SHAPES, idea.shape, v => { idea.shape = v; paint(); }), chips({ 15: '15초', 30: '30초', 60: '1분', 120: '2분' }, idea.seconds, v => { idea.seconds = v; paint(); }), row('내레이션', el('input', { type: 'checkbox', className: 'switch', checked: idea.voice, onchange: e => { idea.voice = e.target.checked; paint(); } })), row('줄거리 먼저 보기', el('input', { type: 'checkbox', className: 'switch', checked: idea.plan, onchange: e => idea.plan = e.target.checked })), el('span', { className: 'gap' }), go1, ...(idea.voice && jobOf('voice')?.choice.provider === 'system' ? [hint('내레이션은 ' + VOICE_RULE())] : []));
  paint();
  who().then(paint).catch(() => {});
  const big = (i, t, s, f) => el('button', { className: 'start', onclick: f }, icon(i, 22), el('b', { textContent: t }), el('small', { textContent: s }));
  $('home').replaceChildren(el('div', { className: 'wrap' }, el('h1', { textContent: '무엇을 만들까요?' }), el('div', { className: 'idea' }, text, opts),
    el('div', { className: 'starts' }, big('plus', '빈 프로젝트', '처음부터 직접 만듭니다', () => newBlank()), big('media', '영상 파일로 시작', '여러 개를 골라 이어 붙입니다', openVideos), big('rank', '순위 쇼츠', '영상 여러 개로 TOP 5를 만듭니다', () => rankBox()), big('face', '화면·얼굴 녹화로 시작', '파일을 직접 고릅니다', openPair)),
    el('h2', { textContent: '녹화' }), el('div', { id: 'recs', className: 'recs' }), el('h2', { textContent: '프로젝트' }), el('div', { id: 'projects', className: 'projects' }), el('div', { id: 'broken', className: 'list' })));
  if (homeData) homeLists();
}
function homeLists() {
  if (!$('recs') || !homeData) return;
  const h = homeData, all = h.recordings || [], none = el('div', { className: 'none' }, hint(!h.recordings ? '녹화를 찾는 중입니다…' : h.folderMissing ? noFolder(h.folder) : `이 폴더에 영상이 없습니다: ${h.folder}\n파일 이름에 '화면'과 '얼굴'(또는 screen과 face)이 들어 있고 찍은 시각이 같으면 저절로 짝을 맞춥니다. 이름이 달라도 위의 '화면·얼굴 녹화로 시작'${keyName('open') && `(${keyName('open')})`}에서 두 파일을 직접 고를 수 있습니다.`), h.recordings && el('div', { className: 'two' }, !h.folderMissing && btn('녹화 폴더 열기', () => reveal('recordings')), btn('다른 폴더 고르기…', async () => { const f = await pickFolder('녹화가 저장되는 폴더를 고르세요'); if (f) { try { await invoke('set_folder', { what: 'recordings', path: f }); } catch (e) { toast(String(e)); } loadHome(); } })));
  $('recs').replaceChildren(...(all.length ? all.slice(0, shown).map(r => el('button', { className: 'rec', title: r.name, onclick: () => run('open_recording', { screen: r.screen }, true) }, thumb(r.screen), el('span', { textContent: r.name }), el('small', { textContent: [r.face ? '화면+얼굴' : '영상 하나', r.folder, r.edited && '편집한 적 있음'].filter(Boolean).join(' · ') }))) : [none]));
  if (all.length > shown) $('recs').append(el('div', { className: 'none' }, el('div', { className: 'two' }, btn(`더 보기 (${all.length - shown}개)`, () => { shown += 48; homeLists(); }))));
  else if (h.more || h.folders) $('recs').append(hint(`최근 것만 보입니다. ${[h.more && `오래된 영상 ${h.more}개`, h.folders && `오래된 폴더 ${h.folders}개`].filter(Boolean).join(', ')}는 빠져 있습니다. 위의 '화면·얼굴 녹화로 시작'에서 직접 고를 수 있습니다.`));
  if (h.leftOut) $('recs').append(hint(`이 컴퓨터에서 열 수 없는 형식(${MAC ? 'mkv, webm, avi' : 'avi, wmv, flv, ts'} 등)의 영상 ${h.leftOut}개는 뺐습니다. OBS로 녹화했다면 OBS의 '파일 > 녹화본 Remux'로 mp4로 바꾸거나, 녹화 형식을 mov나 mp4로 정하세요.`));
  $('projects').replaceChildren(...(!h.projects ? [hint('불러오는 중입니다…')] : h.projects.length ? h.projects.map(p => { const more = e => { e.stopPropagation(); e.preventDefault(); menu(e.clientX, e.clientY, [p.lost.length && ['파일 다시 찾기…', () => relink(p)], ['이름 바꾸기…', () => askText('이름 바꾸기', p.name, async v => { if (v) { await run('rename_project', { id: p.id, name: v }); loadHome(); } })], ['복제', async () => { await run('duplicate_project', { id: p.id }); loadHome(); }], '-', ['휴지통으로', () => confirmBox(`'${p.name}'을(를) 지울까요?`, p.old ? '이 앱의 목록에서만 뺍니다. 이전 앱(DuoCut 1)의 편집 파일은 그대로 둡니다.' : '편집 내용만 휴지통으로 옮깁니다. 영상 파일은 그대로 둡니다.', '휴지통으로', async () => { await run('trash_project', { id: p.id }); loadHome(); })]]); };
    return el('div', { className: 'pcard' + (p.gone ? ' gone' : ''), oncontextmenu: more }, el('button', { title: p.lost.length ? '찾을 수 없는 파일: ' + p.lost.map(base).join(', ') : p.name, onclick: () => p.gone ? relink(p) : run('open_project', { id: p.id }, true) }, p.picture ? thumb(p.picture, 'picture') : el('div', { className: 'thumb none' }), el('span', { textContent: p.name }), el('small', { textContent: p.gone ? '원본을 찾을 수 없음' : `${mmss(p.duration, 0)} · ${ago(p.date)}` + (p.lost.length ? ' · 없는 파일 있음' : '') })), tool('dots', p.name + ' 더 보기', more)); }) : [hint('아직 프로젝트가 없습니다.')]));
  $('broken').replaceChildren(...(h.broken || []).map(f => el('div', { className: 'file' }, el('div', { title: f }, '읽지 못한 편집: ' + base(f), el('small', { textContent: '파일이 깨졌거나 지금은 읽을 수 없습니다. 지우지 않고 그대로 두었습니다.' })), btn('폴더에서 보기', () => reveal(f)))));
}
/** 옮기거나 이름을 바꾼 파일을 다시 잇는다. 폴더를 고르면 이름으로 찾고, 이름이 바뀌었으면 그 파일을 직접 고른다. */
const relink = p => {
  const go = async a => { m.shut(); await run('relink_project', { id: p.id, ...a }); loadHome(); };
  const m = modal('파일 다시 찾기', el('div', { className: 'pad' }, el('p', { textContent: `'${p.name}'에서 쓰던 파일이 처음 자리에 없습니다. 외장 디스크나 네트워크 폴더에 있던 파일이면 연결한 다음 다시 열어 보세요. 다른 곳으로 옮겼으면 그 폴더를 고르세요. 이름으로 찾아 다시 잇습니다. 이름을 바꿨으면 그 파일을 직접 고르세요. 하던 편집은 그대로 있습니다.` }),
    el('div', { className: 'list scroll' }, p.lost.map(f => el('div', { className: 'file' }, el('div', { title: f }, base(f), el('small', { textContent: f })), btn('파일 고르기…', async () => { const v = await pickFiles(`'${base(f)}' 대신 쓸 파일을 고르세요`, ['video', 'image', 'sound']); if (v[0]) go({ file: v[0], lost: f }); })))),
    el('div', { className: 'ends' }, btn('닫기', () => m.shut()), btn('폴더에서 찾기…', async () => { const f = await pickFolder('옮긴 파일이 들어 있는 폴더를 고르세요'); if (f) go({ folder: f }); }, 'main'))));
};
const shortName = t => { const s = t.split(/[\n.!?。]/)[0].trim(); return s.length > 24 ? s.slice(0, 24) + '…' : s; };
async function newBlank(name = '', shape = idea.shape) { return await run('new_project', { name, shape }, true); }
const openVideos = async () => { const v = await pickFiles('영상을 고르세요 (여러 개 가능)', ['video'], true); if (v.length) run('start_videos', { paths: v }); };
const openPair = async () => { const s = await pickFiles('화면 영상을 고르세요', ['video']); if (!s[0]) return; const f = await pickFiles('얼굴 영상을 고르세요 (없으면 취소)', ['video']); run('open_recording', { screen: s[0], face: f[0] || '' }, true); };
let starting = false;
/** 두 번 눌러도 한 번만 한다. AI가 준비되었는지 묻는 동안 단추가 살아 있다 */
async function startIdea() { if (starting) return; starting = true; try { await makeIdea(); } finally { starting = false; } }
async function makeIdea() {
  const t = idea.text.trim(), size = { wide: '1920x1080', square: '1080x1080', tall: '1080x1920' }[idea.shape]; if (!t) return;
  // 쓸 AI가 없으면 빈 프로젝트만 남으니, 만들기 전에 본다.
  await who(); const lack = jobOf('chat')?.ready; if (lack) return needAI(lack);
  if (!await newBlank(shortName(t))) return;
  await refresh(); await newChat(); sayBox.value = t; idea.text = '';
  send(`녹화 없이 아이디어만으로 영상을 처음부터 만든다. 목표 길이 약 ${idea.seconds}초, ${SHAPES[idea.shape]} 화면(${size}), 내레이션은 ${idea.voice ? '넣는다' : '넣지 않는다(글자와 음악으로)'}.\n` + (idea.plan ? '이번에는 만들지 말고, 장면마다 한 줄씩(장면 번호, 길이, 화면, 말할 글) 줄거리만 보여 준 뒤 이대로 만들지 묻는다. 어떤 재료를 무엇으로 만들지(움직이는 그래픽, 이미지, 음성, 배경음)와 돈이 드는지도 적는다.' : '줄거리를 스스로 정하고 끝까지 만든 다음, 무엇을 만들었는지 짧게 알린다. 돈이 드는 만들기는 쓰지 않는다.'));
}
const needAI = why => { const m = modal('말로 시키려면 AI가 하나 필요합니다', el('div', { className: 'pad' }, el('p', { textContent: why + '. 아래 가운데 하나를 준비하면 됩니다.' }), hint("· Claude Code나 Codex: 이 컴퓨터에 직접 설치하고 로그인해 둔 것을 불러 씁니다. 채팅 앱과는 따로 한 번 설치합니다. 사용량은 그 계정에서 나갑니다.\n· Claude, OpenAI, Gemini의 API 키: 쓴 만큼 돈이 듭니다.\n· 내 컴퓨터에서 도는 모델: Ollama나 LM Studio. 돈은 들지 않지만 성능이 좋은 컴퓨터가 필요합니다.\n하는 순서와 키 받는 곳은 다음 화면에 나옵니다. AI 없이도 편집할 수 있습니다. 첫 화면의 '영상 파일로 시작'을 누르세요."), el('div', { className: 'ends' }, btn('닫기', () => m.shut()), btn('AI 고르기', () => { m.shut(); settings('ai'); }, 'main')))); };
