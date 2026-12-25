'use strict';
// 화면의 말. 코드에는 한국어로 적고, 다른 말로 볼 때는 lang/<말>.js에서 옮긴 것을 찾는다(없으면 영어, 그것도 없으면 한국어). 언어팩은 pack.js가 먼저 불러 둔다.
// 앱이 시작할 때 창에 LANG을 적어 둔다. 설정에서 바꾸면 그 말을 적어 두고 화면을 새로 연다.
const LANG = sessionStorage.getItem('lang') || window.LANG || 'ko', FOREIGN = LANG !== 'ko', EN = { ...window.EN, ...window.PACK };
document.documentElement.lang = LANG; if (FOREIGN) document.getElementById('tl')?.setAttribute('aria-label', EN['타임라인']);
/** 화면에 적힌 글. tx('저장') 또는 tx`${n}개`처럼 쓴다. en.js의 열쇠에는 끼워 넣는 값이 {0}, {1}로 적혀 있다 */
const tx = (s, ...v) => {
  if (typeof s === 'string') return FOREIGN ? EN[s] ?? s : s;
  const k = s.reduce((a, x, i) => `${a}{${i - 1}}${x}`);
  return (FOREIGN ? EN[k] ?? k : k).replace(/\{(\d+)\}/g, (m, i) => i < v.length ? String(v[i]) : m);
};
// 앱(Rust)이 만든 글은 값이 이미 끼워져 있어서, 틀을 찾아 맞춘다. 같은 일을 하는 것이 app/src/lang.rs에도 있다.
const hangul = s => (s.match(/[가-힣]/g) || []).length;
const FRAMES = !FOREIGN ? [] : Object.keys(EN).filter(k => /\{\d+\}/.test(k)).map(k => { const p = k.split(/\{(\d+)\}/); return { k, said: p.filter((_, i) => i % 2 === 0), at: p.filter((_, i) => i % 2), size: hangul(k) }; }).filter(f => f.size).sort((a, b) => b.size - a.size || b.k.length - a.k.length || (a.k < b.k ? -1 : 1));
function fits({ said, at }, t) {
  const last = said.length - 1, end = t.length - said[last].length, got = {};
  if (!t.startsWith(said[0]) || !t.endsWith(said[last])) return null;
  let i = said[0].length;
  for (let n = 1; n <= last; n++) {
    const j = n === last ? end : t.indexOf(said[n], i);
    if (j < i) return null;
    // 빈 줄 다음에 오는 것은 옮겨 적은 내용(보낼 글, 코드)이다. 통째로 아는 글이 아니면 손대지 않는다.
    const x = t.slice(i, j); got[at[n - 1]] = said[n - 1].endsWith('\n\n') ? EN[x] ?? x : told(x);
    i = j + said[n].length;
  }
  return got;
}
const heardOf = new Map();
/** 앱이 보낸 글을 화면의 말로 옮긴다. 모르는 글은 그대로 둔다 */
function told(t) {
  if (!FOREIGN || typeof t !== 'string' || !hangul(t)) return t;
  let r = heardOf.get(t);
  if (r == null) { if (heardOf.size > 2000) heardOf.clear(); heardOf.set(t, r = seekWord(t)); }
  return r;
}
function seekWord(t) {
  if (EN[t] != null) return EN[t];
  const frame = weak => { for (const f of FRAMES) if (f.size < 4 === weak) { const g = fits(f, t); if (g) return EN[f.k].replace(/\{(\d+)\}/g, (_, i) => g[i]); } };
  const whole = frame(false); if (whole != null) return whole;
  for (const by of ['\n', '. ', ': ']) if (t.includes(by)) return t.split(by).map((x, i, l) => by === '. ' && i < l.length - 1 ? EN[x + '.']?.replace(/\.$/, '') ?? told(x) : told(x)).join(by);
  return (t.length <= 60 && frame(true)) || t;
}
/** 앱이 준 값 속의 글을 모두 옮긴다. 사용자가 지은 이름과 경로는 건드리지 않는다 */
const OWN = new Set(['name', 'path', 'owner', 'channel', 'id', 'model']);
const inside = v => typeof v === 'string' ? told(v) : Array.isArray(v) ? v.map(inside) : v && typeof v === 'object' ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, OWN.has(k) ? x : inside(x)])) : v;
