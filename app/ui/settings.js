'use strict';
// 설정의 일반, 편집, 단축키, 바깥 AI. 나머지 쪽(AI 고르기, 메신저, 로컬 모델, 외부 도구)은 ai.js에 있다.
/** 값을 저장하고 그 쪽을 다시 그린다. 저장하지 못했으면 까닭을 알리고, 예전 값으로 돌아간다 */
const keeping = (page, box) => async f => { try { await f(); } catch (e) { toast(String(e)); } await loadPrefs(); await PAGES[page](box); draw(); };
const setPref = (key, value) => invoke('set_pref', { key, value });
/** 막대는 끄는 동안 여러 번 바뀐다. 다시 그리지 않고 저장만 한다 */
const quietly = f => async v => { await f(v); await loadPrefs(); };
const folderRow = (g, keep, id, name) => { const f = g.folders.find(x => x.id === id); return field(name, el('code', { textContent: f.path }), f.fixed ? null : btn('바꾸기…', async () => { const to = await pickFolder(name); if (to) keep(() => invoke('set_folder', { what: id, path: to })); }), f.picked && !f.fixed ? btn('기본으로', () => keep(() => invoke('set_folder', { what: id, path: null }))) : null, btn('열기', () => reveal(id))); };
PAGES.general = async box => {
  const g = await invoke('general'), keep = keeping('general', box);
  const news = async e => { const b = e.target; b.disabled = true; try { const v = await invoke('newest'); if (v.newer) toast(`새 버전 ${v.version}이 나왔습니다. 지금 쓰는 것은 ${g.version}입니다.`, '받으러 가기', () => visit('releases')); else toast(`지금 쓰는 ${g.version}이 가장 새것입니다.`); } catch (x) { toast(String(x)); } b.disabled = false; };
  fill(box, section('폴더', folderRow(g, keep, 'recordings', '녹화를 찾는 폴더 (바로 아래 폴더까지 봅니다)'), folderRow(g, keep, 'assets', '보관함 (만든 것과 자주 쓰는 재료)'), folderRow(g, keep, 'exports', '내보낸 영상이 가는 폴더')),
    section('허락', line('답을 기다리는 시간', chips({ 5: '5분', 10: '10분', 20: '20분' }, String(prefs.minutes), v => keep(() => setPref('minutes', +v)))), hint('돈이 들거나 바깥으로 나가는 일을 하기 전에 묻고, 이 시간 안에 답이 없으면 하지 않습니다. 휴대폰으로 시킬 때는 길게 두면 편합니다.')),
    section('이 앱', hint(`DuoCut ${g.version}\nRust로 만든 무료 오픈소스 영상 편집 앱입니다. 누구나 코드를 보고, 고치고, 나눌 수 있습니다(MIT 라이선스).\n마음에 드시면 깃허브에서 별(Star)을 눌러 주세요. 다른 사람이 찾는 데 도움이 됩니다.\n새 버전은 저절로 받지 않습니다. 받아서 덮어쓰면 편집과 설정은 그대로 남습니다.\n독립 프로젝트입니다. Anthropic, OpenAI, Google, ElevenLabs, Remotion, OBS, 텔레그램, 디스코드, 애플, 마이크로소프트가 만들거나 보증하지 않습니다.`), el('div', { className: 'two' }, btn('새 버전 확인', news), btn('깃허브에서 보기', () => visit('code')), btn('문제 알리기', () => visit('issues')), btn('쓰인 공개 소프트웨어', () => reveal('notices')))),
    section('파일과 기록', hint(`편집과 설정을 두는 곳: ${g.data}`), el('div', { className: 'two' }, btn('데이터 폴더 열기', () => reveal('data')), btn('기록 열기', () => reveal('log'))), hint('문제를 알릴 때 기록이 도움이 됩니다. 파일 이름이 적혀 있을 수 있으니 보내기 전에 한 번 읽어 보세요.')));
};
PAGES.edit = async box => {
  const keep = keeping('edit', box), s = prefs.start, up = (k, v) => keep(() => invoke('set_start', { change: { [k]: v } })), quick = k => quietly(v => invoke('set_start', { change: { [k]: v } }));
  const video = (label, k) => field(label, el('code', { textContent: s[k] ? base(s[k]) : '없음' }), btn('고르기…', async () => { const f = await pickFiles(label + '로 쓸 영상을 고르세요', ['video']); if (f[0]) up(k, f[0]); }), s[k] ? btn('빼기', () => up(k, '')) : null);
  const tail = el('input', { type: 'text', value: prefs.tail, maxLength: 30, onchange: () => keep(() => setPref('tail', tail.value)) });
  fill(box, section('움직이고 넣기', slider('건너뛰는 시간', prefs.jump, .5, 30, .5, quietly(v => setPref('jump', v)), v => v + '초'), slider('새로 넣는 길이', prefs.length, 1, 15, .5, quietly(v => setPref('length', v)), v => v + '초'), hint(`건너뛰는 시간은 ${[keyName('back'), keyName('ahead')].filter(Boolean).join(', ') || '단축키'}로 옮길 때 씁니다. 새로 넣는 길이는 구간을 정하지 않고 자막, 제목, 효과를 넣을 때 씁니다.`)),
    section('내보내기', field('파일 이름 뒤에 붙일 말', tail), toggleBox(MAC ? '다 되면 Finder에서 보여 주기' : '다 되면 폴더에서 보여 주기', prefs.reveal, on => keep(() => setPref('reveal', on))), hint(`예: 영상 이름${prefs.tail}.mp4. 같은 이름이 있으면 번호를 붙여 예전 파일을 지우지 않습니다.`)),
    section('새 편집의 처음 설정', hint('앞으로 새로 여는 녹화와 새 프로젝트에 처음부터 들어갑니다. 이미 만든 편집은 바뀌지 않습니다.'), el('div', { className: 'two' }, btn('지금 편집의 설정을 가져오기', () => keep(async () => { await invoke('start_here'); toast('지금 편집의 설정을 새 편집의 처음 설정으로 삼았습니다. 배경 음악은 뺐습니다.'); }), '', !st.open), btn('모두 처음 값으로', () => keep(() => invoke('set_start', { change: null })), '', !prefs.started))),
    section('얼굴', lacks('matte') ? null : toggleBox('배경 지우기', s.removeBackground, v => up('removeBackground', v)), toggleBox('좌우 반전', s.faceFlip, v => up('faceFlip', v)), line('기본 구성', chips(LAYOUT, s.defaultLayout, v => up('defaultLayout', v))), line('위치', chips({ l: '왼쪽', r: '오른쪽' }, s.pipX != null ? '' : s.pipLeft ? 'l' : 'r', v => up('pipLeft', v === 'l'))), slider('크기', s.pipScale, .1, .9, .01, quick('pipScale'))),
    section('자막', styleSwatches(s.captionStyle || (s.captionBox ? 'box' : 'plain'), s.captionAccent, v => up('captionStyle', v)), line('강조 색', accents(s.captionAccent, v => up('captionAccent', v))), slider('크기', s.captionSize, .6, 2, .05, quick('captionSize')), line('위치', chips({ bottom: '아래', center: '가운데', top: '위' }, s.captionPlace, v => up('captionPlace', v)))),
    section('무음 자르기', slider('최소 길이', s.silenceMin, .4, 4, .1, quick('silenceMin'), v => v.toFixed(1) + '초'), slider('앞뒤 여유', s.silencePad, 0, .8, .05, quick('silencePad'), v => v.toFixed(2) + '초'), toggleBox('화면이 움직이면 남기기', s.keepActiveSilence, v => up('keepActiveSilence', v))),
    section('소리', slider('마이크', s.micVolume, 0, 2, .05, quick('micVolume')), slider('컴퓨터', s.systemVolume, 0, 2, .05, quick('systemVolume')), slider('배경 음악', s.musicVolume, 0, 1, .05, quick('musicVolume'))),
    section('늘 붙일 영상', video('인트로', 'introPath'), video('아웃트로', 'outroPath')));
};
// 운영체제가 먼저 가져가서 앱에 오지 않거나, 앱이 꺼지는 글쇠. 맥의 ⌘,는 메뉴가 늘 설정을 연다
const TAKEN = MAC ? ['Mod+Q', 'Mod+W', 'Mod+H', 'Mod+M', 'Alt+Mod+H', 'Mod+Space', 'Extra+Mod+F', 'Shift+Mod+3', 'Shift+Mod+4', 'Shift+Mod+5'] : ['Alt+F4', 'Alt+Space', 'F12'];
PAGES.keys = async box => {
  const keep = keeping('keys', box), save = change => keep(() => { const k = { ...prefs.keys, ...change }; for (const id in k) if (!ACT[id] || k[id] === ACT[id][1][0] && ACT[id][1].length === 1) delete k[id]; return setPref('keys', k); });
  const ask = id => {
    const say = el('p', { className: 'code8', textContent: '글쇠를 누르세요' }), why = hint('바꿀 글쇠를 한 번에 누르세요. Esc를 누르면 그만둡니다.'), ok = btn('바꾸기', () => { const o = actOf(got); m.shut(); save({ ...(o && o !== id ? { [o]: '' } : {}), [id]: got }); }, 'main', true); let got = '';
    const m = modal(`'${ACT[id][0]}'의 단축키`, el('div', { className: 'pad', tabIndex: -1, autofocus: true }, say, why, el('div', { className: 'ends' }, btn('취소', () => m.shut()), ok)), { onclose: () => removeEventListener('keydown', hear, true) });
    const hear = e => {
      if (e.key === 'Escape' || e.key === 'Tab' || $('modals').lastElementChild !== m.box) return;
      if ((e.key === 'Enter' || e.key === ' ') && got && e.target.closest?.('button')) return;   // 단추를 자판으로 눌렀다
      e.preventDefault(); e.stopPropagation(); const k = comboOf(e); if (!k) return;
      const bad = TAKEN.includes(k) || MAC && k === 'Mod+,' && id !== 'settings', other = actOf(k); got = bad ? '' : k; say.textContent = showKey(k); ok.disabled = bad;
      why.textContent = bad ? '운영체제가 쓰는 글쇠라서 고를 수 없습니다. 다른 것을 눌러 주세요.' : other && other !== id ? `지금은 '${ACT[other][0]}'에 쓰고 있습니다. 바꾸면 그쪽은 단축키가 없어집니다.` : '이 글쇠로 바꾸려면 바꾸기를 누르세요.';
    };
    addEventListener('keydown', hear, true);
  };
  fill(box, section('단축키', hint('오른쪽의 글쇠를 눌러 바꿉니다. 한글로 놓고 눌러도 똑같이 듣습니다. 글을 적는 동안에는 듣지 않습니다.')),
    ...Object.entries(ACTS).map(([name, l]) => section(name, el('div', { className: 'keylist' }, Object.keys(l).map(id => { const k = keysOf(id), own = id in prefs.keys; return el('div', {}, el('span', { textContent: ACT[id][0] }), Object.assign(btn(k.map(showKey).join(' 또는 ') || '없음', () => ask(id), 'key' + (own ? ' on' : '')), { title: '눌러서 바꾸기' }), k.length ? tool('close', '단축키 없애기', () => save({ [id]: '' }), { size: 12 }) : null, own ? tool('undo', '처음 것으로', () => keep(() => { const n = { ...prefs.keys }; delete n[id]; const o = ACT[id][1].map(actOf).find(x => x && x !== id); if (o) n[o] = ''; return setPref('keys', n); }), { size: 12 }) : null); })))),
    section('', hint('Esc는 고른 것 풀기와 창 닫기에 쓰고, 바꿀 수 없습니다.'), btn('모두 처음 것으로', () => confirmBox('단축키를 모두 처음 것으로 돌릴까요?', '바꾸거나 없앤 단축키가 모두 처음으로 돌아갑니다.', '돌리기', () => keep(() => setPref('keys', {}))), '', !Object.keys(prefs.keys).length)));
};
PAGES.outside = async box => {
  const g = await invoke('general'), keep = keeping('outside', box), cmd = key => `claude mcp add --scope user --transport http duocut ${g.url} --header "Authorization: Bearer ${key}"`, toml = key => `[mcp_servers.duocut]\nurl = "${g.url}"\nhttp_headers = { "Authorization" = "Bearer ${key}" }\n`;
  const port = el('input', { type: 'number', min: 1024, max: 65535, value: prefs.port, onchange: () => keep(async () => { await setPref('port', +port.value); toast('DuoCut을 껐다 켜면 새 번호로 엽니다. 연결해 둔 프로그램에는 새 주소로 다시 연결해 주세요.'); }) });
  fill(box, section('바깥 AI에서 지시받기 (MCP)', toggleBox('이 컴퓨터의 다른 AI 프로그램이 DuoCut을 조종하게 하기', g.outside, on => keep(() => invoke('set_outside', { on, fresh: false }))),
      line('어디까지 허락할지', chips({ all: '보고 고치기', look: '보기만' }, prefs.look ? 'look' : 'all', v => keep(() => setPref('look', v === 'look')))), hint(prefs.look ? '목록과 상태, 대본, 장면 그림만 볼 수 있습니다. 고치거나 만들거나 내보내지는 못합니다. 이미 연결해 둔 프로그램은 다시 켜야 바뀐 도구 목록을 봅니다.' : '열고, 고치고, 만들고, 내보낼 수 있습니다. 아래 "먼저 묻는 일"은 그래도 묻습니다.')),
    g.key && g.url ? section('연결하기', field('Claude Code에 연결하는 명령', el('code', { textContent: cmd('●●●●●●') }), btn('명령 복사', () => copyText(cmd(g.key)))), hint('터미널에 붙여 넣고 Enter를 누르면 됩니다. 전에 연결했다면 먼저 claude mcp remove duocut --scope user 를 실행하세요.'), field('Codex에 연결하는 설정', el('code', { textContent: (MAC ? '~/.codex/config.toml' : '%USERPROFILE%\\.codex\\config.toml') + ' 파일의 끝에 붙여 넣으세요' }), btn('설정 복사', () => copyText(toml(g.key)))), field('다른 프로그램에 넣을 주소와 키', el('code', { textContent: g.url }), btn('주소 복사', () => copyText(g.url)), btn('키 복사', () => copyText(g.key))), el('div', { className: 'two' }, btn('키 새로 만들기', () => confirmBox('키를 새로 만들까요?', '지금 연결해 둔 프로그램은 새 키를 넣을 때까지 쓸 수 없습니다. Claude Code는 claude mcp remove duocut --scope user 를 실행한 뒤 새 명령을 다시 붙여 넣으세요.', '새로 만들기', () => keep(() => invoke('set_outside', { on: true, fresh: true })))), btn('자세한 안내 열기', () => visit('connect')))) : null,
    g.outside && g.busyPort ? el('p', { className: 'warn', textContent: '다른 프로그램이 DuoCut의 연결 번호를 쓰고 있어서 지금은 바깥 AI가 접속할 수 없습니다. 그 프로그램을 끄거나 아래에서 번호를 바꾸고, DuoCut을 다시 켜 주세요. 연결해 둔 AI가 그사이 그 프로그램에 키를 보냈을 수 있으니, 다시 켠 뒤에 키를 새로 만들어 주세요.' }) : null,
    section('연결 번호 (포트)', field('다른 프로그램과 겹칠 때만 바꾸세요. 1024부터 65535까지 쓸 수 있습니다', port)),
    section('알아 두기', hint(`켜면 이 키를 아는 프로그램만 이 컴퓨터 안에서 접속할 수 있습니다. 앱이 켜져 있는 동안만 됩니다. 앱 안의 AI는 꺼 두어도 쓸 수 있습니다.
· 묻지 않고 하는 일: 녹화와 프로젝트의 목록과 대본, 장면 그림을 보고, 열어서 고치고, 내보냅니다. 녹화 폴더(바로 아래 폴더까지)와 보관함의 파일, 이미 편집에 쓴 파일을 쓰고, 이 컴퓨터와 집·회사 안의 모델로 무료로 만듭니다.
· 먼저 묻는 일: 돈이 들거나 인터넷으로 보내고 받는 일, 그 밖의 파일을 쓰는 일, AI가 쓴 코드를 돌리는 일입니다. '앱을 끌 때까지 허용'한 것은 다시 묻지 않습니다. 이 연결을 끄거나 키를 새로 만들면 그 허락도 사라집니다.`)));
};
