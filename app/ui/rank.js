'use strict';
// 순위 쇼츠: 영상 여러 개를 한꺼번에 넣고, 끌어서 순위를 정하면 제목·순위표·효과음까지 놓인 세로 영상을 만든다.
const FILLS = { fit: tx('다 보이게'), half: tx('조금 키우기'), full: tx('꽉 채우기') }, FILL = { fit: 0, half: .5, full: 1 }, fillName = v => v > .75 ? 'full' : v > .25 ? 'half' : 'fit';
const RANK_SOUNDS = { '': tx('없음'), whoosh: tx('휙'), pop: tx('뽁'), ding: tx('딩'), boom: tx('쿵') }, RANK_MUSIC = { '': tx('없음'), bright: tx('밝은'), calm: tx('잔잔한'), lofi: tx('로파이'), tense: tx('긴장감') };
const newRank = () => ({ title: '', items: [], countdown: true, seconds: 8, list: true, sound: 'whoosh', music: '', even: true, fill: 0, accent: 'yellow' });
/** 만들다 닫아도 넣은 영상과 적은 글은 남는다. rankAdd는 창이 떠 있을 때 파일을 끌어다 놓으면 받는 일. */
let rankDraft = null, rankAdd = null;
async function rankBox(old) {
  const d = old ? { ...newRank(), ...structuredClone(old) } : rankDraft ||= newRank();
  let timed = !!old, busy = false;   // timed: 초를 직접 골랐다. 고르지 않았으면 1분 안에 들게 저절로 맞춘다
  const list = el('div', { className: 'ranks' }), opts = el('div', { className: 'rankopts' }), sum = el('span', { className: 'ranksum', id: 'ranksum' }), ends = el('div', { className: 'ends' });
  const used = i => Math.min(i.seconds || d.seconds, i.len || 1e9), total = () => d.items.reduce((a, i) => a + used(i), 0);
  const tally = () => {
    const n = d.items.length, t = total();
    sum.textContent = n < 2 ? tx('영상을 두 개 이상 넣어 주세요') : tx`${n}개 · 모두 ${Math.round(t)}초${t > 180.5 ? tx(' · 쇼츠는 3분까지입니다') : n > 10 && d.list ? tx(' · 순위표는 10개까지만 나옵니다') : ''}`;
    sum.classList.toggle('warn', t > 180.5);
    const off = busy || n < 2;
    ends.replaceChildren(...[sum, el('span', { className: 'gap' }), old ? btn(tx('새 프로젝트로 만들기'), () => go(false), '', off) : null, btn(busy ? tx('만드는 중…') : old ? tx('고쳐 만들기') : tx('만들기'), () => go(!!old), 'main', off)].filter(Boolean)); };
  const auto = () => { if (!timed && d.items.length) d.seconds = clamp(Math.floor(59 / d.items.length), 2, 8); };
  const move = (from, to) => { if (to < 0 || to >= d.items.length || to === from) return false; d.items.splice(to, 0, d.items.splice(from, 1)[0]); return true; };
  /** 손잡이를 끌면 순위가 바뀐다. 윈도우의 웹 화면은 파일 끌어 놓기 때문에 보통의 끌기를 쓸 수 없어 직접 한다 */
  const grip = i => {
    const g = el('button', { className: 'grip', title: tx('끌어서 순위 바꾸기 (위·아래 화살표도 됩니다)') }, icon('grip', 15)); g.setAttribute('aria-label', tx('순위 바꾸기'));
    g.onkeydown = e => { const k = d.items.indexOf(i), to = k + (e.key === 'ArrowUp' ? -1 : e.key === 'ArrowDown' ? 1 : 0); if (to === k) return; e.preventDefault(); e.stopPropagation(); if (move(k, to)) { draw(); list.children[to].querySelector('.grip').focus(); } };
    g.onpointerdown = e => { e.preventDefault(); g.setPointerCapture(e.pointerId); g.closest('.rankrow').classList.add('on'); g.onpointermove = m => {
      const box = list.getBoundingClientRect(); if (m.clientY < box.top + 24) list.scrollTop -= 8; else if (m.clientY > box.bottom - 24) list.scrollTop += 8;
      const to = [...list.children].findIndex(r => { const b = r.getBoundingClientRect(); return m.clientY < b.bottom; }), k = d.items.indexOf(i);
      if (move(k, to < 0 ? d.items.length - 1 : to)) { const me = list.children[k], n = d.items.indexOf(i); list.insertBefore(me, n > k ? list.children[n].nextSibling : list.children[n]); g.setPointerCapture(e.pointerId); number(); } }; };
    g.onpointerup = g.onpointercancel = () => { g.onpointermove = null; g.closest('.rankrow')?.classList.remove('on'); };
    return g; };
  const number = () => [...list.children].forEach((r, k) => { const n = r.querySelector('.rankno'); if (n) n.textContent = k + 1 + tx('위'); });
  const num = (i, k, hold, title, max) => el('input', { type: 'number', min: 0, max, step: .5, value: i[k] ?? '', placeholder: hold, title, oninput: e => { const v = parseFloat(e.target.value); if (Number.isFinite(v) && v >= 0 && (k === 'start' || v > 0)) i[k] = v; else delete i[k]; tally(); } });
  const draw = () => {
    list.replaceChildren(...(d.items.length ? d.items.map(i => el('div', { className: 'rankrow' }, grip(i), el('b', { className: 'rankno' }), thumb(i.path),
      el('div', { className: 'rankname' }, el('input', { type: 'text', value: i.name, placeholder: tx('이름 (순위표에 나옵니다)'), oninput: e => i.name = e.target.value }), el('small', { textContent: base(i.path) + (i.len ? ` · ${mmss(i.len, 0)}` : ''), title: i.path })),
      el('label', {}, tx('시작'), num(i, 'start', tx('자동'), tx('이 영상의 몇 초부터 쓸지. 비워 두면 소리가 가장 큰 곳을 고릅니다'), i.len)), el('label', {}, tx('길이'), num(i, 'seconds', String(d.seconds), tx('몇 초 동안 보여 줄지. 비워 두면 아래에서 고른 초'), i.len)),
      tool(i.mute ? 'mute' : 'sound', i.mute ? tx('소리 켜기') : tx('소리 끄기'), () => { i.mute = !i.mute; draw(); }, { cls: i.mute ? 'dim' : '' }), tool('close', tx('빼기'), () => { d.items.splice(d.items.indexOf(i), 1); auto(); draw(); paint(); })))
      : [el('div', { className: 'rankempty' }, icon('media', 30), el('b', { textContent: tx('영상을 여기에 끌어다 놓으세요') }), hint(tx('한꺼번에 여러 개, 폴더째로도 됩니다. 넣은 다음 끌어서 순위를 정합니다.')))]));
    number(); tally(); };
  const paint = () => {
    const set = (k, v) => { d[k] = v; paint(); }, song = d.music && !(d.music in RANK_MUSIC);
    opts.replaceChildren(
      line(tx('보여 줄 차례'), chips({ down: tx('꼴찌부터 1위까지'), up: tx('1위부터') }, d.countdown ? 'down' : 'up', v => set('countdown', v === 'down'))),
      line(tx('영상마다'), chips({ 3: tx('3초'), 5: tx('5초'), 8: tx('8초'), 10: tx('10초'), 15: tx('15초'), ...({ 3: 0, 5: 0, 8: 0, 10: 0, 15: 0 }[d.seconds] === 0 ? {} : { [d.seconds]: d.seconds + tx('초') }) }, String(d.seconds), v => { timed = true; d.seconds = +v; draw(); paint(); })),
      line(tx('가로 영상은'), chips(FILLS, fillName(d.fill), v => set('fill', FILL[v]))),
      line(tx('순위표'), chips({ on: tx('내내 보이기'), off: tx('숫자만 크게') }, d.list ? 'on' : 'off', v => set('list', v === 'on'))),
      line(tx('강조 색'), accents(d.accent, v => set('accent', v))),
      line(tx('효과음'), chips(RANK_SOUNDS, d.sound, v => set('sound', v))),
      line(tx('배경 음악'), chips({ ...RANK_MUSIC, file: song ? base(d.music) : tx('파일…') }, song ? 'file' : d.music, async v => { if (v !== 'file') return set('music', v); const f = await pickFiles(tx('배경 음악을 고르세요'), ['sound']); if (f[0]) set('music', f[0]); })),
      row(tx('소리 크기 맞추기'), el('input', { type: 'checkbox', className: 'switch', checked: d.even, onchange: e => d.even = e.target.checked })));
    tally(); };
  const add = async paths => {
    if (!paths?.length || busy) return;
    busy = true; sum.textContent = tx('영상을 살펴보는 중…');
    let got = []; try { got = await invoke('look', { paths }); } catch (e) { toast(String(e)); }
    busy = false;
    const bad = got.filter(x => x.error), ok = got.filter(x => !x.error), room = 50 - d.items.length;
    d.items.push(...ok.slice(0, room).map(x => ({ path: x.path, name: x.name, mute: false, len: x.seconds })));
    auto(); draw(); paint();
    const say = [bad.length && tx`쓸 수 없는 파일 ${bad.length}개는 뺐습니다: ${bad.slice(0, 3).map(x => x.error).join(', ')}${bad.length > 3 ? tx(' 등') : ''}`, ok.length > room && tx`한 번에 50개까지라서 ${ok.length - room}개는 넣지 않았습니다`, !got.length && tx('그 폴더에는 영상이 없습니다')].filter(Boolean).join('\n');
    if (say) toast(say); };
  const go = async again => {
    busy = true; tally();
    const r = await run('make_ranking', { ...d, items: d.items.map(({ len, ...i }) => i), again }, true);
    busy = false; if (!r) return tally();
    if (!old) rankDraft = null;
    m.shut(); toast(r + (r.includes('더 줄여야') ? '' : tx('. 글자와 영상은 하나씩 고칠 수 있습니다'))); };
  const m = modal(old ? tx('순위 쇼츠 고치기') : tx('순위 쇼츠 만들기'), el('div', { className: 'pad rankpad' },
    el('input', { type: 'text', value: d.title, placeholder: tx('제목 (예: 세상에서 가장 빠른 동물 TOP 5)'), title: tx('별표로 감싼 말은 강조 색이 됩니다. 예: 가장 *빠른* 동물'), oninput: e => d.title = e.target.value }),
    el('div', { className: 'two' }, btn(tx('영상 고르기… (여러 개 가능)'), async () => add(await pickFiles(tx('순위에 넣을 영상을 모두 고르세요'), ['video'], true)), 'main'), btn(tx('폴더째 넣기…'), async () => { const f = await pickFolder(tx('영상이 든 폴더를 고르세요')); if (f) add([f]); }),
      btn(tx('소리 모두 끄기'), () => { const off = d.items.some(i => !i.mute); d.items.forEach(i => i.mute = off); draw(); })),
    list, opts, old ? hint(tx('직접 넣은 글자와 소리는 남고, 이 기능이 넣은 영상과 글자는 새로 놓입니다. 되돌리기로 돌아갈 수 있습니다.')) : hint(tx('다른 사람의 영상은 허락을 받았거나 써도 되는 것만 쓰세요.')), ends), { cls: 'rank', onclose: () => { rankAdd = null; } });
  rankAdd = add; draw(); paint();
  if (old) { const got = await invoke('look', { paths: d.items.map(i => i.path) }).catch(() => []); for (const i of d.items) i.len = got.find(x => x.path === i.path)?.seconds; draw(); }
}
