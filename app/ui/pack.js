'use strict';
// 고른 말의 언어팩을 lang.js보다 먼저 불러온다. 영어는 언어팩에 빠진 글을 채우느라 늘 함께 부른다. 새 언어팩은 app/src/lang.rs의 LANGS에도 적는다.
{ const l = sessionStorage.getItem('lang') || window.LANG || 'ko'; if (l !== 'ko') for (const f of new Set(['en', l.replace(/[^\w-]/g, '')])) document.write(`<script src="lang/${f}.js"><\/script>`); }
