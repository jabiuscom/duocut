'use strict';
// 설정의 일반, 편집, 단축키, 바깥 AI. 나머지 쪽(AI 고르기, 메신저, 로컬 모델, 외부 도구)은 ai.js에 있다.
/** 값을 저장하고 그 쪽을 다시 그린다. 저장하지 못했으면 까닭을 알리고, 예전 값으로 돌아간다 */
const keeping = (page, box) => async f => { try { await f(); } catch (e) { toast(String(e)); } await loadPrefs(); await PAGES[page](box); draw(); };
const setPref = (key, value) => invoke('set_pref', { key, value });
/** 막대는 끄는 동안 여러 번 바뀐다. 다시 그리지 않고 저장만 한다 */
const quietly = f => async v => { await f(v); await loadPrefs(); };
const folderRow = (g, keep, id, name) => { const f = g.folders.find(x => x.id === id); return field(name, el('code', { textContent: f.path }), f.fixed ? null : btn(tx('바꾸기…'), async () => { const to = await pickFolder(name); if (to) keep(() => invoke('set_folder', { what: id, path: to })); }), f.picked && !f.fixed ? btn(tx('기본으로'), () => keep(() => invoke('set_folder', { what: id, path: null }))) : null, btn(tx('열기'), () => reveal(id))); };
PAGES.general = async box => {
  const g = await invoke('general'), keep = keeping('general', box);
  const news = async e => { const b = e.target; b.disabled = true; try { const v = await invoke('newest'); if (v.newer) toast(tx`새 버전 ${v.version}이 나왔습니다. 지금 쓰는 것은 ${g.version}입니다.`, tx('받으러 가기'), () => visit('releases')); else toast(tx`지금 쓰는 ${g.version}이 가장 새것입니다.`); } catch (x) { toast(String(x)); } b.disabled = false; };
  // 화면의 글은 켜질 때 정해지므로, 바꾸면 화면을 새로 연다
  const speak = async v => { try { await setPref('screen', v); const to = (await invoke('general')).speaks; if (to === LANG) return PAGES.general(box); sessionStorage.setItem('lang', to); sessionStorage.setItem('page', 'general'); location.reload(); } catch (e) { toast(String(e)); } };
  fill(box, section(tx('언어') + (LANG === 'en' ? '' : ' (Language)'), el('select', { onchange: e => speak(e.target.value) }, [['', tx('자동 (컴퓨터 설정에 맞춤)')], ...g.langs.toSorted((a, b) => (b[0] === 'en') - (a[0] === 'en'))].map(([v, n]) => el('option', { value: v, textContent: n, selected: v === g.screen }))), hint(tx('자동은 컴퓨터의 언어를 따라갑니다. 언어팩이 없는 언어는 영어로 나옵니다.') + ' ' + (tx('화면과 메뉴, 안내에 쓰는 말입니다. 바꾸면 화면이 새로 그려집니다. 편집한 내용과 파일 이름은 그대로이고, 받아쓸 말은 AI 쪽에서 따로 고릅니다.')) + (LANG === 'ko' ? '' : '\n' + tx('이 번역은 AI가 했습니다. 어색한 곳은 깃허브에서 알려 주세요.')))),
    section(tx('폴더'), folderRow(g, keep, 'recordings', tx('녹화를 찾는 폴더 (바로 아래 폴더까지 봅니다)')), folderRow(g, keep, 'assets', tx('보관함 (만든 것과 자주 쓰는 재료)')), folderRow(g, keep, 'exports', tx('내보낸 영상이 가는 폴더'))),
    section(tx('허락'), line(tx('답을 기다리는 시간'), chips({ 5: tx('5분'), 10: tx('10분'), 20: tx('20분') }, String(prefs.minutes), v => keep(() => setPref('minutes', +v)))), hint(tx('돈이 들거나 바깥으로 나가는 일을 하기 전에 묻고, 이 시간 안에 답이 없으면 하지 않습니다. 휴대폰으로 시킬 때는 길게 두면 편합니다.'))),
    section(tx('이 앱'), hint(tx`DuoCut ${g.version}\nRust로 만든 무료 오픈소스 영상 편집 앱입니다. 누구나 코드를 보고, 고치고, 나눌 수 있습니다(MIT 라이선스).\n마음에 드시면 깃허브에서 별(Star)을 눌러 주세요. 다른 사람이 찾는 데 도움이 됩니다.\n새 버전은 저절로 받지 않습니다. 받아서 덮어쓰면 편집과 설정은 그대로 남습니다.\n독립 프로젝트입니다. Anthropic, OpenAI, Google, ElevenLabs, Remotion, OBS, 텔레그램, 디스코드, 애플, 마이크로소프트가 만들거나 보증하지 않습니다.`), el('div', { className: 'two' }, btn(tx('새 버전 확인'), news), btn(tx('깃허브에서 보기'), () => visit('code')), btn(tx('문제 알리기'), () => visit('issues')), btn(tx('쓰인 공개 소프트웨어'), () => reveal('notices')))),
    section(tx('파일과 기록'), hint(tx`편집과 설정을 두는 곳: ${g.data}`), el('div', { className: 'two' }, btn(tx('데이터 폴더 열기'), () => reveal('data')), btn(tx('기록 열기'), () => reveal('log'))), hint(tx('문제를 알릴 때 기록이 도움이 됩니다. 파일 이름이 적혀 있을 수 있으니 보내기 전에 한 번 읽어 보세요.'))));
};
PAGES.edit = async box => {
  const keep = keeping('edit', box), s = prefs.start, up = (k, v) => keep(() => invoke('set_start', { change: { [k]: v } })), quick = k => quietly(v => invoke('set_start', { change: { [k]: v } }));
  const video = (label, k) => field(label, el('code', { textContent: s[k] ? base(s[k]) : tx('없음') }), btn(tx('고르기…'), async () => { const f = await pickFiles(label + tx('로 쓸 영상을 고르세요'), ['video']); if (f[0]) up(k, f[0]); }), s[k] ? btn(tx('빼기'), () => up(k, '')) : null);
  const tail = el('input', { type: 'text', value: prefs.tail, maxLength: 30, onchange: () => keep(() => setPref('tail', tail.value)) });
  fill(box, section(tx('움직이고 넣기'), slider(tx('건너뛰는 시간'), prefs.jump, .5, 30, .5, quietly(v => setPref('jump', v)), v => v + tx('초')), slider(tx('새로 넣는 길이'), prefs.length, 1, 15, .5, quietly(v => setPref('length', v)), v => v + tx('초')), hint(tx`건너뛰는 시간은 ${[keyName('back'), keyName('ahead')].filter(Boolean).join(', ') || tx('단축키')}로 옮길 때 씁니다. 새로 넣는 길이는 구간을 정하지 않고 자막, 제목, 효과를 넣을 때 씁니다.`)),
    section(tx('내보내기'), field(tx('파일 이름 뒤에 붙일 말'), tail), toggleBox(MAC ? tx('다 되면 Finder에서 보여 주기') : tx('다 되면 폴더에서 보여 주기'), prefs.reveal, on => keep(() => setPref('reveal', on))), hint(tx`예: 영상 이름${prefs.tail}.mp4. 같은 이름이 있으면 번호를 붙여 예전 파일을 지우지 않습니다.`)),
    section(tx('새 편집의 처음 설정'), hint(tx('앞으로 새로 여는 녹화와 새 프로젝트에 처음부터 들어갑니다. 이미 만든 편집은 바뀌지 않습니다.')), el('div', { className: 'two' }, btn(tx('지금 편집의 설정을 가져오기'), () => keep(async () => { await invoke('start_here'); toast(tx('지금 편집의 설정을 새 편집의 처음 설정으로 삼았습니다. 배경 음악은 뺐습니다.')); }), '', !st.open), btn(tx('모두 처음 값으로'), () => keep(() => invoke('set_start', { change: null })), '', !prefs.started))),
    section(tx('얼굴'), lacks('matte') ? null : toggleBox(tx('배경 지우기'), s.removeBackground, v => up('removeBackground', v)), toggleBox(tx('좌우 반전'), s.faceFlip, v => up('faceFlip', v)), line(tx('기본 구성'), chips(LAYOUT, s.defaultLayout, v => up('defaultLayout', v))), line(tx('위치'), chips({ l: tx('왼쪽'), r: tx('오른쪽') }, s.pipX != null ? '' : s.pipLeft ? 'l' : 'r', v => up('pipLeft', v === 'l'))), slider(tx('크기'), s.pipScale, .1, .9, .01, quick('pipScale'))),
    section(tx('자막'), styleSwatches(s.captionStyle || (s.captionBox ? 'box' : 'plain'), s.captionAccent, v => up('captionStyle', v)), line(tx('강조 색'), accents(s.captionAccent, v => up('captionAccent', v))), slider(tx('크기'), s.captionSize, .6, 2, .05, quick('captionSize')), line(tx('위치'), chips({ bottom: tx('아래'), center: tx('가운데'), top: tx('위') }, s.captionPlace, v => up('captionPlace', v)))),
    section(tx('무음 자르기'), slider(tx('최소 길이'), s.silenceMin, .4, 4, .1, quick('silenceMin'), v => v.toFixed(1) + tx('초')), slider(tx('앞뒤 여유'), s.silencePad, 0, .8, .05, quick('silencePad'), v => v.toFixed(2) + tx('초')), toggleBox(tx('화면이 움직이면 남기기'), s.keepActiveSilence, v => up('keepActiveSilence', v))),
    section(tx('소리'), slider(tx('마이크'), s.micVolume, 0, 2, .05, quick('micVolume')), slider(tx('컴퓨터'), s.systemVolume, 0, 2, .05, quick('systemVolume')), slider(tx('배경 음악'), s.musicVolume, 0, 1, .05, quick('musicVolume'))),
    section(tx('늘 붙일 영상'), video(tx('인트로'), 'introPath'), video(tx('아웃트로'), 'outroPath')));
};
// 운영체제가 먼저 가져가서 앱에 오지 않거나, 앱이 꺼지는 글쇠. 맥의 ⌘,는 메뉴가 늘 설정을 연다
const TAKEN = MAC ? ['Mod+Q', 'Mod+W', 'Mod+H', 'Mod+M', 'Alt+Mod+H', 'Mod+Space', 'Extra+Mod+F', 'Shift+Mod+3', 'Shift+Mod+4', 'Shift+Mod+5'] : ['Alt+F4', 'Alt+Space', 'F12'];
PAGES.keys = async box => {
  const keep = keeping('keys', box), save = change => keep(() => { const k = { ...prefs.keys, ...change }; for (const id in k) if (!ACT[id] || k[id] === ACT[id][1][0] && ACT[id][1].length === 1) delete k[id]; return setPref('keys', k); });
  const ask = id => {
    const say = el('p', { className: 'code8', textContent: tx('글쇠를 누르세요') }), why = hint(tx('바꿀 글쇠를 한 번에 누르세요. Esc를 누르면 그만둡니다.')), ok = btn(tx('바꾸기'), () => { const o = actOf(got); m.shut(); save({ ...(o && o !== id ? { [o]: '' } : {}), [id]: got }); }, 'main', true); let got = '';
    const m = modal(tx`'${ACT[id][0]}'의 단축키`, el('div', { className: 'pad', tabIndex: -1, autofocus: true }, say, why, el('div', { className: 'ends' }, btn(tx('취소'), () => m.shut()), ok)), { onclose: () => removeEventListener('keydown', hear, true) });
    const hear = e => {
      if (e.key === 'Escape' || e.key === 'Tab' || $('modals').lastElementChild !== m.box) return;
      if ((e.key === 'Enter' || e.key === ' ') && got && e.target.closest?.('button')) return;   // 단추를 자판으로 눌렀다
      e.preventDefault(); e.stopPropagation(); const k = comboOf(e); if (!k) return;
      const bad = TAKEN.includes(k) || MAC && k === 'Mod+,' && id !== 'settings', other = actOf(k); got = bad ? '' : k; say.textContent = showKey(k); ok.disabled = bad;
      why.textContent = bad ? tx('운영체제가 쓰는 글쇠라서 고를 수 없습니다. 다른 것을 눌러 주세요.') : other && other !== id ? tx`지금은 '${ACT[other][0]}'에 쓰고 있습니다. 바꾸면 그쪽은 단축키가 없어집니다.` : tx('이 글쇠로 바꾸려면 바꾸기를 누르세요.');
    };
    addEventListener('keydown', hear, true);
  };
  fill(box, section(tx('단축키'), hint(tx('오른쪽의 글쇠를 눌러 바꿉니다. 한글로 놓고 눌러도 똑같이 듣습니다. 글을 적는 동안에는 듣지 않습니다.'))),
    ...Object.entries(ACTS).map(([name, l]) => section(tx(name), el('div', { className: 'keylist' }, Object.keys(l).map(id => { const k = keysOf(id), own = id in prefs.keys; return el('div', {}, el('span', { textContent: ACT[id][0] }), Object.assign(btn(k.map(showKey).join(tx(' 또는 ')) || tx('없음'), () => ask(id), 'key' + (own ? ' on' : '')), { title: tx('눌러서 바꾸기') }), k.length ? tool('close', tx('단축키 없애기'), () => save({ [id]: '' }), { size: 12 }) : null, own ? tool('undo', tx('처음 것으로'), () => keep(() => { const n = { ...prefs.keys }; delete n[id]; const o = ACT[id][1].map(actOf).find(x => x && x !== id); if (o) n[o] = ''; return setPref('keys', n); }), { size: 12 }) : null); })))),
    section('', hint(tx('Esc는 고른 것 풀기와 창 닫기에 쓰고, 바꿀 수 없습니다.')), btn(tx('모두 처음 것으로'), () => confirmBox(tx('단축키를 모두 처음 것으로 돌릴까요?'), tx('바꾸거나 없앤 단축키가 모두 처음으로 돌아갑니다.'), tx('돌리기'), () => keep(() => setPref('keys', {}))), '', !Object.keys(prefs.keys).length)));
};
PAGES.outside = async box => {
  const g = await invoke('general'), keep = keeping('outside', box), cmd = key => `claude mcp add --scope user --transport http duocut ${g.url} --header "Authorization: Bearer ${key}"`, toml = key => `[mcp_servers.duocut]\nurl = "${g.url}"\nhttp_headers = { "Authorization" = "Bearer ${key}" }\n`;
  const port = el('input', { type: 'number', min: 1024, max: 65535, value: prefs.port, onchange: () => keep(async () => { await setPref('port', +port.value); toast(tx('DuoCut을 껐다 켜면 새 번호로 엽니다. 연결해 둔 프로그램에는 새 주소로 다시 연결해 주세요.')); }) });
  fill(box, section(tx('바깥 AI에서 지시받기 (MCP)'), toggleBox(tx('이 컴퓨터의 다른 AI 프로그램이 DuoCut을 조종하게 하기'), g.outside, on => keep(() => invoke('set_outside', { on, fresh: false }))),
      line(tx('어디까지 허락할지'), chips({ all: tx('보고 고치기'), look: tx('보기만') }, prefs.look ? 'look' : 'all', v => keep(() => setPref('look', v === 'look')))), hint(prefs.look ? tx('목록과 상태, 대본, 장면 그림만 볼 수 있습니다. 고치거나 만들거나 내보내지는 못합니다. 이미 연결해 둔 프로그램은 다시 켜야 바뀐 도구 목록을 봅니다.') : tx('열고, 고치고, 만들고, 내보낼 수 있습니다. 아래 "먼저 묻는 일"은 그래도 묻습니다.'))),
    g.key && g.url ? section(tx('연결하기'), field(tx('Claude Code에 연결하는 명령'), el('code', { textContent: cmd('●●●●●●') }), btn(tx('명령 복사'), () => copyText(cmd(g.key)))), hint(tx('터미널에 붙여 넣고 Enter를 누르면 됩니다. 전에 연결했다면 먼저 claude mcp remove duocut --scope user 를 실행하세요.')), field(tx('Codex에 연결하는 설정'), el('code', { textContent: (MAC ? '~/.codex/config.toml' : '%USERPROFILE%\\.codex\\config.toml') + tx(' 파일의 끝에 붙여 넣으세요') }), btn(tx('설정 복사'), () => copyText(toml(g.key)))), field(tx('다른 프로그램에 넣을 주소와 키'), el('code', { textContent: g.url }), btn(tx('주소 복사'), () => copyText(g.url)), btn(tx('키 복사'), () => copyText(g.key))), el('div', { className: 'two' }, btn(tx('키 새로 만들기'), () => confirmBox(tx('키를 새로 만들까요?'), tx('지금 연결해 둔 프로그램은 새 키를 넣을 때까지 쓸 수 없습니다. Claude Code는 claude mcp remove duocut --scope user 를 실행한 뒤 새 명령을 다시 붙여 넣으세요.'), tx('새로 만들기'), () => keep(() => invoke('set_outside', { on: true, fresh: true })))), btn(tx('자세한 안내 열기'), () => visit('connect')))) : null,
    g.outside && g.busyPort ? el('p', { className: 'warn', textContent: tx('다른 프로그램이 DuoCut의 연결 번호를 쓰고 있어서 지금은 바깥 AI가 접속할 수 없습니다. 그 프로그램을 끄거나 아래에서 번호를 바꾸고, DuoCut을 다시 켜 주세요. 연결해 둔 AI가 그사이 그 프로그램에 키를 보냈을 수 있으니, 다시 켠 뒤에 키를 새로 만들어 주세요.') }) : null,
    section(tx('연결 번호 (포트)'), field(tx('다른 프로그램과 겹칠 때만 바꾸세요. 1024부터 65535까지 쓸 수 있습니다'), port)),
    section(tx('알아 두기'), hint(tx`켜면 이 키를 아는 프로그램만 이 컴퓨터 안에서 접속할 수 있습니다. 앱이 켜져 있는 동안만 됩니다. 앱 안의 AI는 꺼 두어도 쓸 수 있습니다.
· 묻지 않고 하는 일: 녹화와 프로젝트의 목록과 대본, 장면 그림을 보고, 열어서 고치고, 내보냅니다. 녹화 폴더(바로 아래 폴더까지)와 보관함의 파일, 이미 편집에 쓴 파일을 쓰고, 이 컴퓨터와 집·회사 안의 모델로 무료로 만듭니다.
· 먼저 묻는 일: 돈이 들거나 인터넷으로 보내고 받는 일, 그 밖의 파일을 쓰는 일, AI가 쓴 코드를 돌리는 일입니다. '앱을 끌 때까지 허용'한 것은 다시 묻지 않습니다. 이 연결을 끄거나 키를 새로 만들면 그 허락도 사라집니다.`)));
};
