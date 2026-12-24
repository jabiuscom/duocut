'use strict';
// 단축키, 파일 끌어다 놓기, 앱에서 오는 소식. 마지막에 화면을 시작한다.
const SHORTCUTS = [['스페이스', '재생·멈춤'], ['I · O', '구간의 처음·끝'], ['← →', `한 프레임 (${MAC ? '⇧' : 'Shift'}와 함께 1초)`], [CMD + 'A', '전체 구간'], ['Delete', '고른 것 지우기'], [CMD + 'Delete', '구간 자르기'], [CMD + 'B', '나누기'], [CMD + 'C · V · X · D', '복사·붙이기·잘라내기·복제'], [CMD + 'T', '자막 넣기'], [SHIFT + CMD + 'T', '제목 넣기'], [CMD + 'R', '자동 개선'], [CMD + 'Enter', '제안 모두 승인'], [CMD + 'Z', '되돌리기'], [SHIFT + CMD + 'Z', '다시 하기'], [CMD + 'E', '내보내기'], [CMD + 'N · O', '새 프로젝트 · 열기'], [SHIFT + CMD + '0', '시작 화면으로'], ['Esc', '선택 풀기']];
addEventListener('keydown', e => {
  const win = $('modals').lastElementChild;
  if (win) { if (e.key === 'Escape') win.shut?.(); return; }
  if (document.querySelector('.menu')) { if (e.key === 'Escape') document.querySelector('.menu').remove(); return; }
  if (e.target.matches('input[type=text],input[type=password],input[type=number],textarea,select')) { if (e.key === 'Escape') e.target.blur(); return; }
  if (e.isComposing) return;
  if ((e.key === ' ' || e.key === 'Enter') && !e.metaKey && !e.ctrlKey && e.target.closest?.('button,[role=tab]')) return;   // 자판으로 고른 단추는 그 단추를 누른다
  if (!hand && (e.target.matches('input[type=range]') && e.key.startsWith('Arrow') || e.target.matches('input[type=checkbox]') && e.key === ' ')) return;   // Tab으로 고른 막대와 스위치도 그렇다
  // 한글 자판에서도 같은 자리의 키로 듣는다.
  const cmd = MAC ? e.metaKey : e.ctrlKey, k = e.code.startsWith('Key') ? e.code.slice(3).toLowerCase() : e.key, on = f => { e.preventDefault(); if (!e.repeat || ['ArrowLeft', 'ArrowRight', 'z'].includes(k)) f(); };
  if (cmd && k === 'n') return on(() => newBlank());
  if (cmd && k === 'o') return on(openPair);
  if (cmd && k === ',') return on(() => settings());
  if (!st.open || cmd && k === 'c' && String(getSelection())) return;   // 글을 골라 두었으면 그 글을 복사한다
  if (cmd) {
    const m = { z: () => run(e.shiftKey ? 'redo' : 'undo', {}, true), y: () => run('redo', {}, true), x: cutOut, c: copySel, v: () => canPaste() && pasteNow(), d: dupSel, b: splitNow, t: () => addText(e.shiftKey ? 'title' : 'caption'), a: selectAll, e: exportNow, r: () => run('auto_improve'), Backspace: cutMarked, Delete: cutMarked, Enter: () => run('review_proposals', { action: 'accept' }) };
    if (e.shiftKey && (k === '0' || e.code === 'Digit0')) return on(goHome);
    if (m[k]) on(m[k]);
    return;
  }
  if (e.altKey) return;
  if (k === ' ') on(toggle); else if (k === 'i') on(() => setMark(now, mark[1])); else if (k === 'o') on(() => setMark(mark[0], now));
  else if (k === 'Backspace' || k === 'Delete') on(removeSel);
  else if (k === 'Escape') on(() => { pick = null; mark = [null, null]; select({}); drawLayouts(); });
  else if (k === 'ArrowLeft' || k === 'ArrowRight') on(() => seek(now + (k === 'ArrowLeft' ? -1 : 1) * (e.shiftKey ? 1 : 1 / 30)));
});
addEventListener('contextmenu', e => { if (!e.target.matches('textarea,input')) e.preventDefault(); });
// 마우스로 누른 단추·스위치·막대는 초점을 놓는다. 그래야 다음 스페이스가 재생으로 간다.
document.addEventListener('click', e => { if (e.target.closest('button') && e.detail) e.target.closest('button').blur(); });
document.addEventListener('change', e => { if (hand && e.target.matches('input[type=range],input[type=checkbox]')) e.target.blur(); });

// 파일 끌어다 놓기: 영상 줄 위면 이어 붙이고, 미리보기 위면 그 자리에, 타임라인 위면 그 시간에 얹는다.
// 자리는 맥에서는 화면의 점으로, 윈도우에서는 실제 화소로 온다.
const spot = p => { const k = MAC ? 1 : devicePixelRatio, x = p.position.x / k, y = p.position.y / k, t = $('tlbox').getBoundingClientRect(), s = $('stage').getBoundingClientRect(), a = { paths: p.paths }; if (!st.open) return a;
  if (y >= t.top && x >= t.left + GUT) { a.time = clamp(T(x - t.left), 0, st.standalone ? 7200 : proj().duration); const r = rows().find(r => y - t.top + $('tlbox').scrollTop < r.y + r.h); a.main = ['clip', 'video'].includes(r?.k); if (a.main) a.time = [0, ...st.clips.map(c => c.end)].reduce((b, v) => Math.abs(v - a.time) < Math.abs(b - a.time) ? v : b); }
  else if (x >= s.left && x <= s.right && y >= s.top && y <= s.bottom) { a.pos = [(x - s.left) / s.width, (y - s.top) / s.height]; a.time = now; } else a.time = now;
  return a; };
listen('tauri://drag-enter', () => document.body.classList.add('dropping'));
listen('tauri://drag-leave', () => document.body.classList.remove('dropping'));
listen('tauri://drag-drop', e => { document.body.classList.remove('dropping'); if (e.payload.paths?.length && !$('modals').childElementCount) run('drop', spot(e.payload)); });

listen('busy', e => { st.busy = e.payload; if ($('busy')) $('busy').textContent = e.payload || ''; });
listen('error', e => toast(e.payload, null, null, true));
listen('settings', () => { if (!$('modals').childElementCount) settings(); });   // 맥의 위쪽 메뉴
listen('seek', e => { now = sought = e.payload; wake(); tl(); nowWord(); });
// 오른쪽에서 글을 쓰는 중이면 AI가 넣은 것으로 옮겨 가지 않는다. 쓰던 칸이 사라진다.
listen('select', async e => { await refresh(); if (!($('right').contains(document.activeElement) && document.activeElement.matches('textarea,input:not([type=checkbox])'))) select(e.payload); });
listen('export', e => { const b = $('export'); if (b) { b.disabled = true; b.textContent = `내보내는 중 ${Math.round(e.payload * 100)}%`; } });
let lastOut = null;
listen('state', async () => {
  wake(); await refresh(); const x = st.export || {}, id = x.error || x.last ? x.seconds + (x.error || x.last) : null;
  if (!id || id === lastOut) return; lastOut = id;
  if (x.error) toast('내보내지 못했습니다: ' + x.error); else toast(`내보냈습니다 (${Math.round(x.seconds)}초): ${base(x.last)}`, MAC ? 'Finder에서 보기' : '폴더에서 보기', () => reveal(x.last));
});
// 다른 앱에서 녹화하고 돌아오면 시작 화면의 목록을 새로 읽는다.
listen('tauri://focus', () => { if (!st.open && homeData && !$('modals').childElementCount) freshHome(); });
refresh().then(() => { if (!st.open) loadHome(); if (st.thinking) setThinking(true); }); who(); tick();
