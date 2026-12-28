'use strict';
// 단축키(처음 글쇠와 하는 일의 표), 파일 끌어다 놓기, 앱에서 오는 소식. 마지막에 화면을 시작한다.
// 하는 일마다: 이름, 처음 글쇠들, 하는 일, 그리고 home(시작 화면에서도 듣는다)·hold(누르고 있으면 되풀이한다). Mod는 맥의 ⌘, 윈도우의 Ctrl이다.
const frame = n => () => seek(now + n / 30), jump = n => () => seek(now + n * prefs.jump), step = d => { const l = [0, ...st.clips.flatMap(c => [c.start, c.end]), ...proj().proposals.filter(q => !['sync'].includes(q.kind) && q.status !== 'rejected').flatMap(q => [q.start, q.end]), proj().duration].sort((a, b) => a - b), t = d > 0 ? l.find(x => x > now + .02) : l.findLast(x => x < now - .02); if (t != null) seek(t); };
const ACTS = {
  '보기': {
    play: [tx('재생·멈춤'), ['Space'], () => toggle()], prev: [tx('한 프레임 뒤로'), ['ArrowLeft'], frame(-1), 'hold'], next: [tx('한 프레임 앞으로'), ['ArrowRight'], frame(1), 'hold'],
    back: [tx('정한 초만큼 뒤로'), ['Shift+ArrowLeft'], jump(-1), 'hold'], ahead: [tx('정한 초만큼 앞으로'), ['Shift+ArrowRight'], jump(1), 'hold'], up: [tx('이전 나뉜 곳으로'), ['ArrowUp'], () => step(-1), 'hold'], down: [tx('다음 나뉜 곳으로'), ['ArrowDown'], () => step(1), 'hold'],
    first: [tx('맨 앞으로'), ['Home'], () => seek(0)], last: [tx('맨 끝으로'), ['End'], () => seek(proj().duration)], bigger: [tx('타임라인 늘이기'), ['Mod+='], () => setZoom(zoom * 1.4), 'hold'], smaller: [tx('타임라인 줄이기'), ['Mod+-'], () => setZoom(zoom / 1.4), 'hold'],
    viewin: [tx('미리보기 크게'), ['Shift+Mod+='], () => zoomEye(eye.k * 1.25), 'hold'], viewout: [tx('미리보기 작게'), ['Shift+Mod+-'], () => zoomEye(eye.k / 1.25), 'hold'], viewfit: [tx('미리보기를 자리에 맞춤'), ['Mod+0'], () => fitEye()],
  },
  '고르기': { markin: [tx('구간의 처음'), ['I'], () => setMark(now, mark[1])], markout: [tx('구간의 끝'), ['O'], () => setMark(mark[0], now)], all: [tx('전체 구간'), ['Mod+A'], () => selectAll()] },
  '고치기': {
    undo: [tx('되돌리기'), ['Mod+Z'], () => run('undo', {}, true), 'hold'], redo: [tx('다시 하기'), ['Shift+Mod+Z', 'Mod+Y'], () => run('redo', {}, true), 'hold'], split: [tx('나누기'), ['Mod+B'], () => splitNow()], trash: [tx('고른 것 지우기'), ['Delete'], () => removeSel()], cut: [tx('구간 자르기'), ['Mod+Delete'], () => cutMarked()],
    copy: [tx('복사'), ['Mod+C'], () => copySel()], paste: [tx('붙이기'), ['Mod+V'], () => canPaste() && pasteNow()], cutout: [tx('잘라내기'), ['Mod+X'], () => cutOut()], dup: [tx('복제'), ['Mod+D'], () => dupSel()],
    caption: [tx('자막 넣기'), ['Mod+T'], () => addText('caption')], title: [tx('제목 넣기'), ['Shift+Mod+T'], () => addText('title')],
  },
  '장면': Object.fromEntries([1, 2, 3, 4, 5, 6, 7, 8, 9].map(n => ['scene' + n, [tx`장면 ${n} 넣기`, [String(n)], () => applyScene(n - 1, true)]])),
  '자동과 AI': { improve: [tx('자동 개선'), ['Mod+R'], () => run('auto_improve')], accept: [tx('제안 모두 승인'), ['Mod+Enter'], () => run('review_proposals', { action: 'accept' })], captions: [tx('자동 자막 만들기'), [], () => hear('auto_captions')], ask: [tx('AI에게 말하기'), ['Mod+K'], () => { go('chat'); setTimeout(() => sayBox.focus(), 0); }] },
  '파일': { export: [tx('내보내기'), ['Mod+E'], () => exportNow()], create: [tx('새 프로젝트'), ['Mod+N'], () => newBlank(), 'home'], open: [tx('열기'), ['Mod+O'], () => openPair(), 'home'], record: [tx('촬영 (열기 · 시작 · 마치기)'), ['Shift+Mod+R'], () => !lacks('capture') && openCapture(), 'home'], home: [tx('시작 화면으로'), ['Shift+Mod+0'], () => goHome()], settings: [tx('설정'), ['Mod+,'], () => settings(), 'home'] },
};
const ACT = Object.assign({}, ...Object.values(ACTS)), keysOf = id => id in prefs.keys ? [prefs.keys[id]].filter(Boolean) : ACT[id][1];
/** 누른 글쇠를 "Shift+Mod+T" 모양으로 적는다. 글자판의 자리로 보므로 한글로 놓고 눌러도 같다. 보조 글쇠만 눌렀으면 빈 글. */
const CODES = { Backspace: 'Delete', NumpadEnter: 'Enter', Comma: ',', Period: '.', Slash: '/', Semicolon: ';', Quote: "'", BracketLeft: '[', BracketRight: ']', Backslash: '\\', Backquote: '`', Minus: '-', Equal: '=', NumpadAdd: '=', NumpadSubtract: '-' };
function comboOf(e) {
  const c = e.code || '', k = /^Key[A-Z]$/.test(c) ? c.slice(3) : /^(Digit|Numpad)\d$/.test(c) ? c.slice(-1) : CODES[c] || (/^(F\d+|Space|Enter|Delete|Home|End|PageUp|PageDown|Arrow\w+)$/.test(c) ? c : '');
  return k && [e.altKey && 'Alt', (MAC ? e.ctrlKey : e.metaKey) && 'Extra', e.shiftKey && 'Shift', (MAC ? e.metaKey : e.ctrlKey) && 'Mod', k].filter(Boolean).join('+');
}
/** 사람에게 보일 모양: 맥은 ⇧⌘T, 윈도우는 Ctrl+Shift+T */
const NAMES = { Space: tx('스페이스'), ArrowLeft: '←', ArrowRight: '→', ArrowUp: '↑', ArrowDown: '↓', ...(MAC ? { Alt: '⌥', Extra: '⌃', Shift: '⇧', Mod: '⌘' } : { Extra: 'Win', Mod: 'Ctrl' }) };
const showKey = k => { const l = k.split('+'); if (!MAC && l.includes('Shift') && l.includes('Mod')) { l.splice(l.indexOf('Mod'), 1); l.unshift('Mod'); } return l.map(x => NAMES[x] || x).join(MAC ? '' : '+'); };
const keyName = id => keysOf(id).map(showKey)[0] || '';
/** 단추에 뜨는 설명. 지금 정해진 글쇠를 함께 적는다 */
const withKey = (text, id) => { const k = keyName(id); return k ? `${text} (${k})` : text; };
const actOf = combo => Object.keys(ACT).find(id => keysOf(id).includes(combo));
addEventListener('keydown', e => {
  const win = $('modals').lastElementChild;
  if (win) { if (e.key === 'Escape') win.shut?.(); return; }
  if (document.querySelector('.menu')) { if (e.key === 'Escape') document.querySelector('.menu').remove(); return; }
  if (e.target.matches('input[type=text],input[type=password],input[type=number],textarea,select')) { if (e.key === 'Escape') e.target.blur(); return; }
  if (e.isComposing) return;
  if (cap) { if (!e.target.closest?.('button,select,input')) capKey(e); return; }   // 촬영 화면에서는 편집의 단축키를 듣지 않는다
  if ((e.key === ' ' || e.key === 'Enter') && !e.metaKey && !e.ctrlKey && e.target.closest?.('button,[role=tab]')) return;   // 자판으로 고른 단추는 그 단추를 누른다
  if (!hand && (e.target.matches('input[type=range]') && e.key.startsWith('Arrow') || e.target.matches('input[type=checkbox]') && e.key === ' ')) return;   // Tab으로 고른 막대와 스위치도 그렇다
  if (e.key === 'Escape') { if (st.open) { e.preventDefault(); pick = null; mark = [null, null]; select({}); drawLayouts(); } return; }   // 풀기는 바꾸지 못한다. 어디서나 빠져나오는 글쇠다
  if (comboOf(e) === 'Space' && overStage && st.open) { e.preventDefault(); if (!e.repeat && !space) { space = { used: false }; stageBox.style.cursor = 'grab'; } return; }   // 미리보기 위에서는 떼는 순간에 재생한다. 누른 채 끌면 그림을 옮긴다
  const id = actOf(comboOf(e)), a = ACT[id];
  if (!a || !st.open && a[3] !== 'home') return;
  if (id === 'copy' && String(getSelection())) return;   // 글을 골라 두었으면 그 글을 복사한다
  e.preventDefault(); if (!e.repeat || a[3] === 'hold') a[2]();
});
addEventListener('contextmenu', e => { if (!e.target.matches('textarea,input')) e.preventDefault(); });
// 마우스로 누른 단추·스위치·막대는 초점을 놓는다. 그래야 다음 스페이스가 재생으로 간다.
document.addEventListener('click', e => { if (e.target.closest('button') && e.detail) e.target.closest('button').blur(); });
document.addEventListener('change', e => { if (hand && e.target.matches('input[type=range],input[type=checkbox]')) e.target.blur(); });

// 파일 끌어다 놓기: 영상 줄 위면 이어 붙이고, 미리보기 위면 그 자리에, 타임라인 위면 그 시간에 얹는다.
// 자리는 맥에서는 화면의 점으로, 윈도우에서는 실제 화소로 온다.
const spot = p => { const k = MAC ? 1 : devicePixelRatio, x = p.position.x / k, y = p.position.y / k, t = $('tlbox').getBoundingClientRect(), s = $('stage').getBoundingClientRect(), seen = stageSeen(), a = { paths: p.paths }; if (!st.open) return a;
  if (y >= t.top && x >= t.left + GUT) { a.time = clamp(T(x - t.left), 0, st.standalone ? 7200 : proj().duration); const r = rows().find(r => y - t.top + $('tlbox').scrollTop < r.y + r.h); a.main = ['clip', 'video'].includes(r?.k); if (a.main) a.time = [0, ...st.clips.map(c => c.end)].reduce((b, v) => Math.abs(v - a.time) < Math.abs(b - a.time) ? v : b); }
  else if (x >= seen.left && x <= seen.right && y >= seen.top && y <= seen.bottom) { a.pos = [(x - s.left) / s.width, (y - s.top) / s.height]; a.time = now; } else a.time = now;
  return a; };
listen('tauri://drag-enter', () => document.body.classList.add('dropping'));
listen('tauri://drag-leave', () => document.body.classList.remove('dropping'));
listen('tauri://drag-drop', e => { document.body.classList.remove('dropping'); if (!e.payload.paths?.length) return; if (rankAdd) rankAdd(e.payload.paths); else if (!$('modals').childElementCount) run('drop', spot(e.payload)); });

listen('busy', e => { st.busy = e.payload; if ($('busy')) $('busy').textContent = told(e.payload) || ''; });
listen('error', e => toast(e.payload, null, null, true));
listen('settings', () => { if (!$('modals').childElementCount) settings(); });   // 맥의 위쪽 메뉴
listen('seek', e => { now = sought = e.payload; wake(); tl(); nowWord(); });
// 오른쪽에서 글을 쓰는 중이면 AI가 넣은 것으로 옮겨 가지 않는다. 쓰던 칸이 사라진다.
listen('select', async e => { await refresh(); if (!($('right').contains(document.activeElement) && document.activeElement.matches('textarea,input:not([type=checkbox])'))) select(e.payload); });
listen('export', e => { const b = $('export'); if (b) { b.disabled = true; b.textContent = outText({ progress: e.payload, label: st.export?.label }); } });
let lastOut = null;
listen('state', async () => {
  wake(); await refresh(); const x = st.export || {}, id = x.error || x.last ? x.seconds + (x.error || x.last) : null;
  if (!id || id === lastOut) return; lastOut = id;
  if (x.error) toast(tx('내보내지 못했습니다: ') + x.error); else { if (prefs.reveal) reveal(x.last); toast(tx`내보냈습니다 (${Math.round(x.seconds)}초): ${base(x.last)}`, MAC ? tx('Finder에서 보기') : tx('폴더에서 보기'), () => reveal(x.last)); }
});
// 다른 앱에서 녹화하고 돌아오면 시작 화면의 목록을 새로 읽는다.
listen('tauri://focus', () => { if (!st.open && homeData && !$('modals').childElementCount) freshHome(); });
loadPrefs().then(refresh).then(() => { if (!st.open) loadHome(); if (st.thinking) setThinking(true); const p = sessionStorage.getItem('page'); sessionStorage.removeItem('page'); if (p) settings(p); }); who(); tick();
