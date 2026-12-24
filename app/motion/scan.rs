//! AI가 쓴 컴포넌트가 그림만 그리는지 훑어본다. 마지막 벽은 draw.cjs이고, 여기서는 돌리기 전에 걸러서 무엇을 고치면 되는지 알려 준다.
//! 글자만 찾으면 빈칸·주석·\u 글자로 빠져나가고 화면에 적는 글까지 걸리므로, 먼저 코드를 조각으로 나눈 뒤 조각을 본다. 헷갈리는 모양은 받지 않는다.
use crate::state::Res;

/// 조각의 종류. Str은 따옴표 안의 글과 화면에 적는 글, Tpl은 ` ` 안의 글, Attr은 "태그이름 속성이름"
#[derive(Clone, Copy, PartialEq, Debug)]
enum K { Id, Str, Tpl, Num, Re, Op, Tag, Attr }
#[derive(Debug)]
struct Tok { k: K, s: String, line: usize, top: bool }
/// 지금 들어와 있는 자리. Code(닫는 괄호, if·while·for의 조건인지), Tag·Kids(태그 이름, 코드에서 바로 연 태그인지)
#[derive(Clone)]
enum In { Code(char, bool), Tpl, Tag(String, bool), Kids(String, bool) }
/// 바로 앞이 값인지 기호인지. '/'가 나눗셈인지 정규식인지, '<'가 부등호인지 태그인지가 여기에 달려 있다. Odd는 확실하지 않을 때.
#[derive(Clone, Copy, PartialEq)]
enum Was { Val, Op, Odd }
/// 뒤에 '/'나 '<'가 오면 무슨 뜻인지 확실하지 않은 낱말
const ODD: &str = "typeof instanceof in of new delete void throw case do else yield await extends implements class function import export default const let var enum interface if while for with switch catch finally try break continue debugger";
fn has(list: &str, w: &str) -> bool { list.split_ascii_whitespace().any(|x| x == w) }
fn eol(c: char) -> bool { matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}') }
fn starts(c: char) -> bool { c.is_alphabetic() || c == '_' || c == '$' }
/// 16진수 번호로 적은 글자. 글자가 될 수 없는 번호는 물음표로 본다.
fn hex(h: &str) -> Option<char> { u32::from_str_radix(h, 16).ok().map(|n| char::from_u32(n).unwrap_or('?')) }

struct Lex { c: Vec<char>, i: usize, line: usize, from: usize, out: Vec<Tok>, nest: Vec<In>, was: Was }
impl Lex {
    fn at(&self, n: usize) -> Option<char> { self.c.get(self.i + n).copied() }
    fn sees(&self, s: &str) -> bool { s.chars().enumerate().all(|(n, c)| self.at(n) == Some(c)) }
    fn next(&mut self) -> Option<char> { let c = self.at(0)?; self.i += 1; self.line += (c == '\n') as usize; Some(c) }
    fn no<T>(&self, why: &str) -> Res<T> { Err(format!("{}번째 줄: {why}", self.line)) }
    fn put(&mut self, k: K, s: impl Into<String>) { self.out.push(Tok { k, s: s.into(), line: self.from, top: self.nest.is_empty() }); }
    /// 뒤에서 n번째 조각이 낱말이나 기호면 그 글자
    fn back(&self, n: usize) -> &str { self.out.len().checked_sub(n).map(|i| &self.out[i]).filter(|t| matches!(t.k, K::Id | K::Op)).map_or("", |t| &t.s) }
    fn word(&mut self, more: &str) -> String {
        let from = self.i;
        while self.at(0).is_some_and(|c| starts(c) || c.is_alphanumeric() || more.contains(c)) { self.i += 1; }
        self.c[from..self.i].iter().collect()
    }
    /// 빈칸과 주석을 넘긴다. 줄이 바뀌었으면 true
    fn skip(&mut self) -> Res<bool> {
        let mut nl = false;
        while let Some(c) = self.at(0) {
            let from = self.i;
            if c.is_whitespace() || c == '\u{feff}' { nl |= eol(c); self.next(); continue; }
            if self.sees("//") { while self.at(0).is_some_and(|c| !eol(c)) { self.i += 1; } }
            else if self.sees("/*") {
                self.i += 2;
                while !self.sees("*/") { let Some(c) = self.next() else { return self.no("주석이 닫히지 않았습니다") }; nl |= eol(c); }
                self.i += 2;
            } else { break; }
            // "@jsx 이름" 주석은 모든 태그를 그 이름의 함수 부르기로 바꾼다.
            if self.c[from..self.i].iter().collect::<String>().contains("@jsx") { return self.no("@jsx 주석은 쓸 수 없습니다"); }
        }
        self.from = self.line;
        Ok(nl)
    }
    /// 역슬래시 뒤의 글자를 푼다('\x66etch' → 'fetch').
    fn escape(&mut self, s: &mut String) -> Res<()> {
        let c = match self.next() {
            Some('u') if self.at(0) == Some('{') => { self.i += 1; let h = self.word(""); if self.next() == Some('}') { hex(&h) } else { None } }
            Some(c @ ('u' | 'x')) => { let to = (self.i + if c == 'u' { 4 } else { 2 }).min(self.c.len()); let h: String = self.c[self.i..to].iter().collect(); self.i = to; hex(&h) }
            Some('\r') => { if self.at(0) == Some('\n') { self.next(); } return Ok(()) }
            Some(c) if eol(c) => return Ok(()),
            Some('0') if !self.at(0).is_some_and(|c| c.is_ascii_digit()) => Some('\0'),
            Some(c) if c.is_ascii_digit() => None, // 옛날식 8진수 글자. 어차피 실행되지 않는다.
            Some(c) => Some(match c { 'n' => '\n', 't' => '\t', 'r' => '\r', 'b' => '\u{8}', 'f' => '\u{c}', 'v' => '\u{b}', c => c }),
            None => None,
        };
        match c { Some(c) => { s.push(c); Ok(()) } None => self.no("따옴표 안의 \\ 표시가 잘못되었습니다") }
    }

    fn code(&mut self) -> Res<bool> {
        let nl = self.skip()?;
        let Some(c) = self.at(0) else { return if self.nest.is_empty() { Ok(false) } else { self.no("괄호나 태그가 닫히지 않은 채 끝났습니다") } };
        let val = self.was == Was::Val && !nl;
        if self.sees("<!--") || self.sees("-->") { return self.no("<!-- 와 --> 는 쓸 수 없습니다"); }
        match c {
            '"' | '\'' => {
                self.next();
                let mut s = String::new();
                loop { match self.next() { Some('\\') => self.escape(&mut s)?, Some(x) if x == c => break, Some(x) if x != '\n' && x != '\r' => s.push(x), _ => return self.no("따옴표가 닫히지 않았습니다") } }
                self.put(K::Str, s); self.was = Was::Val;
            }
            // 함수 뒤에 붙이면 \ 표시를 풀지 않은 글이 넘어가서, 아래에서 본 글과 달라진다.
            '`' if self.was != Was::Op && self.back(1) != "..." => return self.no("함수 바로 뒤에 ` `를 붙여 쓸 수 없습니다. 그냥 글이면 ( )로 감싸고, 앞 줄에서 이어진 것이면 앞 줄 끝에 ;를 적어 주세요"),
            '`' => { self.next(); self.nest.push(In::Tpl); }
            _ if c.is_ascii_digit() || c == '.' && self.at(1).is_some_and(|c| c.is_ascii_digit()) => {
                let digits = |l: &mut Self| while l.at(0).is_some_and(|c| c.is_ascii_digit() || c == '_') { l.i += 1; };
                if c == '0' && self.at(1).is_some_and(|c| "xXoObB".contains(c)) { self.word(""); } else {
                    digits(self);
                    if self.at(0) == Some('.') { self.i += 1; digits(self); }
                    if self.at(0).is_some_and(|c| "eE".contains(c)) { self.i += 1; if self.at(0).is_some_and(|c| "+-".contains(c)) { self.i += 1; } digits(self); }
                    if self.at(0) == Some('n') { self.i += 1; }
                }
                if self.at(0).is_some_and(starts) { return self.no("숫자 바로 뒤에 글자가 붙어 있습니다"); }
                self.put(K::Num, ""); self.was = Was::Val;
            }
            _ if starts(c) => {
                let dot = [".", "?."].contains(&self.back(1));
                let w = self.word("");
                self.was = if dot { Was::Val } else if w == "return" { Was::Op } else if has(ODD, &w) { Was::Odd } else { Was::Val };
                self.put(K::Id, w);
            }
            '(' | '[' | '{' => {
                let cond = c == '(' && ![".", "?."].contains(&self.back(2)) && (has("if while for with", self.back(1)) || self.back(1) == "await" && self.back(2) == "for");
                self.next(); self.put(K::Op, c);
                self.nest.push(In::Code(match c { '(' => ')', '[' => ']', _ => '}' }, cond)); self.was = Was::Op;
            }
            ')' | ']' | '}' => {
                let Some(In::Code(want, cond)) = self.nest.pop() else { return self.no("여는 괄호가 없습니다") };
                if want != c { return self.no("괄호의 짝이 맞지 않습니다"); }
                self.next(); self.put(K::Op, c);
                self.was = match c { ')' if cond => Was::Op, '}' => Was::Odd, _ => Was::Val };
            }
            '/' if self.was == Was::Op => {
                let mut set = false;
                self.next();
                loop { match self.next() {
                    Some('/') if !set => break,
                    Some('[') => set = true,
                    Some(']') => set = false,
                    Some('\\') if self.at(0).is_some_and(|c| !eol(c)) => { self.next(); }
                    Some(c) if c != '\\' && !eol(c) => {}
                    _ => return self.no("정규식이 닫히지 않았습니다"),
                } }
                self.word(""); self.put(K::Re, ""); self.was = Was::Val;
            }
            '<' if self.was == Was::Op => { self.next(); self.open(true)?; }
            '/' | '<' if !val => return self.no(&format!("여기 있는 {c} 가 무슨 뜻인지 확실하지 않습니다. 나눗셈이나 부등호면 앞의 식과 같은 줄에 적고, 태그나 정규식이면 ( )로 감싸 주세요")),
            _ if "/<>=!+-*%&|^~?:;,.".contains(c) => {
                let s = ["=>", "...", "++", "--", "<<", "&&", "||", "??"].into_iter().find(|s| self.sees(s)).or((self.sees("?.") && !self.at(2).is_some_and(|c| c.is_ascii_digit())).then_some("?.")).map_or(c.to_string(), String::from);
                self.i += s.len(); self.put(K::Op, &*s);
                self.was = match &*s {
                    "++" | "--" if val => Was::Val,
                    "!" if val && self.at(0) != Some('=') => Was::Val, // 타입스크립트의 값! 표시
                    "!" if self.was == Was::Odd => Was::Odd,
                    "++" | "--" | "." | "?." | "..." | "<" | "<<" | ">" => Was::Odd,
                    _ => Was::Op,
                };
            }
            _ => return self.no(&format!("쓸 수 없는 기호입니다: {c}")),
        }
        Ok(true)
    }
    fn tpl(&mut self) -> Res<()> {
        let mut s = String::new();
        self.from = self.line;
        loop { match self.next() {
            Some('\\') => self.escape(&mut s)?,
            Some('`') => { self.put(K::Tpl, s); self.nest.pop(); self.was = Was::Val; return Ok(()) }
            Some('$') if self.at(0) == Some('{') => { self.put(K::Tpl, s); return self.hole() }
            Some(c) => s.push(c),
            None => return self.no("`로 연 글이 닫히지 않았습니다"),
        } }
    }
    /// 글이나 태그 안에 { }로 끼운 코드
    fn hole(&mut self) -> Res<()> { self.next(); self.put(K::Op, "{"); self.nest.push(In::Code('}', false)); self.was = Was::Op; Ok(()) }
    /// '<' 뒤의 태그 이름. root: 다른 태그의 안이 아니라 코드에서 바로 연 것
    fn open(&mut self, root: bool) -> Res<()> {
        self.skip()?;
        let name = self.word("-.:");
        self.put(K::Tag, &*name);
        self.skip()?;
        if has("const in out", &name) || self.at(0).is_some_and(|c| ",=<".contains(c)) { return self.generic(); }
        self.nest.push(In::Tag(name, root));
        Ok(())
    }
    /// <T>(x: T) => … 는 태그와 모양이 같아서, 뒤의 코드를 화면에 적는 글로 잘못 보게 된다.
    fn generic<T>(&self) -> Res<T> { self.no("<T>(…) 꼴의 함수나 타입은 쓸 수 없습니다. 타입을 빼거나 function 이름<T>(…)으로 적어 주세요. 태그라면 바로 뒤의 ( 를 {'('} 로 적어 주세요") }
    fn tag(&mut self) -> Res<()> {
        self.skip()?;
        let Some(In::Tag(name, root)) = self.nest.last().cloned() else { unreachable!() };
        match self.at(0) {
            Some('>') => {
                self.next();
                if root && !name.is_empty() && self.out.last().is_some_and(|t| t.k == K::Tag) {
                    let (i, line) = (self.i, self.line);
                    self.skip()?;
                    if self.at(0) == Some('(') && !has("&& || ??", self.back(2)) { return self.generic(); } // 이 셋의 뒤에는 타입이 올 수 없으니 태그가 맞다.
                    (self.i, self.line) = (i, line);
                }
                self.nest.pop(); self.nest.push(In::Kids(name, root));
            }
            Some('/') => {
                self.next(); self.skip()?;
                if self.next() != Some('>') { return self.no("태그가 닫히지 않았습니다"); }
                self.nest.pop();
                if root { self.was = Was::Val; }
            }
            Some('{') if !name.is_empty() => return self.hole(),
            Some(c) if !name.is_empty() && starts(c) => {
                let a = self.word("-:");
                if a == "extends" { return self.generic(); }
                self.put(K::Attr, format!("{name} {a}"));
                self.skip()?;
                if self.at(0) != Some('=') { return Ok(()); }
                self.next(); self.skip()?;
                match self.at(0) {
                    Some('{') => {}
                    Some(q @ ('"' | '\'')) => {
                        self.next();
                        let mut s = String::new();
                        loop { match self.next() { Some(c) if c == q => break, Some(c) => s.push(c), None => return self.no("따옴표가 닫히지 않았습니다") } }
                        self.put(K::Str, entity(&s));
                    }
                    _ => return self.no("태그 속성의 값은 따옴표나 { }로 감싸 주세요"),
                }
            }
            _ => return self.no("태그를 알아볼 수 없습니다"),
        }
        Ok(())
    }
    fn kids(&mut self) -> Res<()> {
        let Some(In::Kids(name, root)) = self.nest.last().cloned() else { unreachable!() };
        let mut s = String::new();
        self.from = self.line;
        loop { match self.at(0) {
            Some('<' | '{') => break,
            Some(c @ ('>' | '}')) => return self.no(&format!("화면에 적는 글 안의 {c} 는 {{'{c}'}} 로 적어 주세요")),
            Some(c) => { s.push(c); self.next(); }
            None => return self.no("태그가 닫히지 않았습니다"),
        } }
        if !s.trim().is_empty() { self.put(K::Str, entity(&s)); }
        if self.at(0) == Some('{') { return self.hole(); }
        self.next(); self.skip()?;
        if self.at(0) != Some('/') { return self.open(false); }
        self.next(); self.skip()?;
        let end = self.word("-.:");
        self.skip()?;
        if end != name || self.next() != Some('>') { return self.no("태그의 짝이 맞지 않습니다"); }
        self.nest.pop();
        if root { self.was = Was::Val; }
        Ok(())
    }
}
/// 태그 속성과 화면 글에서는 &#117; 같은 번호도 글자가 된다.
fn entity(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("&#") {
        let n = rest[i + 2..].find(';').map(|e| &rest[i + 2..i + 2 + e]);
        let c = n.and_then(|n| match n.strip_prefix(['x', 'X']) { Some(h) => hex(h), None => n.parse().ok().map(|n| char::from_u32(n).unwrap_or('?')) });
        out += &rest[..i];
        match c { Some(c) => { out.push(c); rest = &rest[i + 3 + n.unwrap().len()..]; } None => { out += "&#"; rest = &rest[i + 2..]; } }
    }
    out + rest
}
fn lex(code: &str) -> Res<Vec<Tok>> {
    let mut l = Lex { c: code.chars().collect(), i: 0, line: 1, from: 1, out: vec![], nest: vec![], was: Was::Op };
    loop {
        if l.nest.len() > 200 { return l.no("괄호나 태그가 너무 깊이 겹쳤습니다. 컴포넌트를 나눠 주세요"); }
        match l.nest.last() { Some(In::Tpl) => l.tpl()?, Some(In::Tag(..)) => l.tag()?, Some(In::Kids(..)) => l.kids()?, _ => if !l.code()? { return Ok(l.out); } }
    }
}

/// 어디에 나오든 쓸 수 없는 이름과, 대신 할 일
const BANNED: [(&str, &str); 6] = [
    ("require module exports eval Function importScripts WebAssembly Worker SharedWorker Worklet addModule Reflect Proxy getPrototypeOf getOwnPropertyDescriptors", "다른 코드를 불러오거나 글을 코드로 돌릴 수 없습니다. react와 remotion만 import해서 적어 주세요"),
    ("fetch fetchLater XMLHttpRequest WebSocket WebSocketStream WebTransport EventSource sendBeacon navigator", "인터넷에 연결할 수 없습니다. 필요한 값은 코드에 직접 적어 주세요"),
    ("Img Image Video OffthreadVideo Html5Video Audio Html5Audio AnimatedImage CanvasImage HtmlInCanvas IFrame Artifact staticFile getStaticFiles watchStaticFile prefetch FontFace URL FileReader src srcSet srcset srcObject", "그림·영상·소리·글꼴 파일은 불러올 수 없습니다. 태그와 CSS, SVG, canvas로 직접 그려 주세요"),
    ("window self globalThis global process document opener defaultView ownerDocument contentWindow contentDocument getRootNode Internals", "브라우저를 직접 다룰 수 없습니다. 화면 크기와 길이는 useVideoConfig(), 지금 장면은 useCurrentFrame()으로 알아내 주세요"),
    ("innerHTML outerHTML insertAdjacentHTML dangerouslySetInnerHTML setHTML setHTMLUnsafe parseHTMLUnsafe srcdoc srcDoc DOMParser createContextualFragment createElementNS", "HTML 글을 그대로 넣을 수 없습니다. 태그로 적고, CSS는 <style>{`…`}</style>로 적어 주세요"),
    ("setTimeout setInterval", "시간을 재는 함수는 영상에서 맞지 않습니다. 장면 번호(useCurrentFrame)로 계산해 주세요"),
];
fn banned(w: &str) -> Option<&'static str> {
    if ["__", "remotion_", "RTC", "webkitRTC"].iter().any(|p| w.starts_with(p)) { return Some("브라우저나 Remotion의 안쪽에서 쓰는 이름입니다"); }
    BANNED.iter().find(|b| has(b.0, w)).map(|b| b.1)
}
/// 파일이나 주소를 불러오는 태그
const TAGS: &str = "script iframe frame object embed link meta base img image feimage video audio source track picture form portal";
/// remotion에서 불러올 수 있는 것. 새 판에 파일을 읽는 것이 늘어도 저절로 열리지 않게 되는 것만 적는다.
const REMOTION: &str = "AbsoluteFill Sequence Series Loop Freeze Solid Easing interpolate interpolateColors spring measureSpring random useCurrentFrame useVideoConfig useCurrentScale usePixelDensity useBufferState delayRender continueRender cancelRender useDelayRender getInputProps getRemotionEnvironment useRemotionEnvironment VERSION";
/// 값으로 쓰지 않는 타입 이름. type을 붙이지 않고 불러오는 일이 많다.
const TYPES: &str = "VideoConfig SpringConfig SequenceProps InterpolateOptions InterpolateColorsOptions ExtrapolateType EasingFunction RandomSeed AbsoluteFillLayout LayoutAndStyle CalculateMetadataFunction";
fn part(w: &str) -> bool { has(REMOTION, w) || has(TYPES, w) }

/// CSS가 바깥 것을 불러오는지. CSS에도 \75 rl( 처럼 번호로 적는 길이 있어 먼저 푼다.
fn css(s: &str) -> Option<&'static str> {
    let (mut t, mut it) = (String::new(), s.chars().peekable());
    while let Some(c) = it.next() {
        if c != '\\' { t.push(c); continue; }
        let mut h = String::new();
        while h.len() < 6 { let Some(c) = it.next_if(|c| c.is_ascii_hexdigit()) else { break }; h.push(c); }
        if h.is_empty() { continue; }
        t.extend(hex(&h)); it.next_if(|c| c.is_whitespace());
    }
    let t = t.to_lowercase();
    if t.contains("@import") || t.contains("image-set(") { return Some("CSS로 다른 파일을 불러올 수 없습니다. 글꼴은 컴퓨터에 있는 것을 이름으로 적고, 모양은 직접 적어 주세요"); }
    let ok = |s: &str| { let s = s.trim_start_matches(|c: char| c.is_whitespace() || c == '"' || c == '\''); ["data:", "#", "%23"].iter().any(|p| s.starts_with(p)) }; // %23은 data: 그림 안에 적은 #
    (!t.split("url(").skip(1).all(ok)).then_some("url( ) 안에는 data: 나 #이름 만 쓸 수 있습니다. 그림은 CSS나 SVG로 직접 그려 주세요")
}

pub fn check(code: &str) -> Res<()> {
    if code.len() > 60_000 { return Err("코드가 너무 깁니다".into()); }
    let t = lex(code)?;
    let at = |i: usize| t.get(i).filter(|t| matches!(t.k, K::Id | K::Op)).map_or("", |t| &*t.s);
    let text = |i: usize| t.get(i).filter(|t| matches!(t.k, K::Str | K::Tpl)).map(|t| &*t.s);
    // 여는 괄호 i의 짝
    let close = |i: usize| { let mut n = 0; (i..t.len()).find(|j| { if t[*j].k == K::Op { match &*t[*j].s { "(" | "[" | "{" => n += 1, ")" | "]" | "}" => n -= 1, _ => {} } } n == 0 }).unwrap_or(t.len()) };
    // 장소나 여는 값이라는 뜻으로도 흔한 이름이라, 페이지를 옮기거나 새 창을 여는 모양만 막는다. j는 이름의 바로 뒤
    let moves = |w: &str, j: usize| match w {
        "location" => has("[ as", at(j)) || at(j) == "=" && at(j + 1) != "=" || has(". ?. !", at(j)) && has("href assign replace reload hash search host hostname pathname port protocol . [", at(j + 1)),
        "open" | "navigate" => at(j) == "(" || at(j) == "?." && at(j + 1) == "(",
        _ => false,
    };
    // 내보냈는지, import * as 이름 의 이름들, 이미 본 import 줄의 끝
    let (mut out, mut all, mut seen) = (false, vec![], 0);
    for (i, x) in t.iter().enumerate() {
        let no = |why: &str| Err(format!("{}번째 줄: {why}", x.line));
        let deny = |w: &str| match banned(w) { Some(why) => no(&format!("{w}은(는) 쓸 수 없는 이름입니다. {why}. 직접 만든 이름이면 다른 이름으로 바꿔 주세요")), None => Ok(()) };
        let (s, last) = (&*x.s, at(i.wrapping_sub(1)));
        let page = || no(&format!("{s}은(는) 페이지를 옮기거나 새 창을 여는 이름이라 이렇게 쓸 수 없습니다. 직접 만든 이름이면 다른 이름으로 바꿔 주세요"));
        if i < seen { if s == "createElement" && at(i + 1) == "as" { return no("createElement는 다른 이름으로 바꾸지 말고 그대로 써 주세요"); } continue; } // import 줄의 이름은 아래에서 한꺼번에 보았다.
        match x.k {
            K::Id => match s {
                "import" => {
                    let end = (i + 1..t.len()).find(|j| t[*j].k == K::Str).unwrap_or(t.len());
                    let (from, names) = (text(end).unwrap_or(""), &t[(i + 1).min(end)..end]);
                    if !x.top || last == "." || !(names.is_empty() || at(end - 1) == "from") || names.iter().any(|t| t.k != K::Id && !has("{ } , *", &t.s)) || has("with assert", at(end + 1)) { return no("import는 파일 맨 위에 import {이름} from 'remotion'; 꼴로만 적을 수 있습니다"); }
                    if from != "react" && from != "remotion" { return no(&format!("react와 remotion만 불러올 수 있습니다: {from}")); }
                    seen = end;
                    if from == "react" || names.is_empty() || at(i + 1) == "type" && !has("from ,", at(i + 2)) { continue; }
                    if at(i + 1) == "*" { all.push(at(i + 3)); continue; }
                    if at(i + 1) != "{" { return no("remotion은 import {이름} from 'remotion'; 꼴로 필요한 것을 골라 불러와 주세요"); }
                    for n in names[1..].split(|t| t.s == ",").filter_map(|n| n.first().filter(|f| f.s != "type" || n.get(1).is_none_or(|t| t.s == "as")).filter(|t| t.k == K::Id)) {
                        deny(&n.s)?;
                        if !part(&n.s) { return no(&format!("remotion의 {}은(는) 쓸 수 없습니다. 그릴 컴포넌트 하나만 내보내면 되고, 쓸 수 있는 것은 다음과 같습니다: {REMOTION}", n.s)); }
                    }
                }
                "export" => {
                    let j = i + 1 + (at(i + 1) == "type" && has("{ *", at(i + 2))) as usize;
                    let end = if at(j) == "{" { close(j) } else { j };
                    if !x.top || last == "." || has("* = import as", at(j)) || at(end) == "}" && at(end + 1) == "from" { return no("다른 파일의 것을 내보낼 수 없습니다. 컴포넌트를 export default로 내보내 주세요"); }
                    out |= at(j) == "default" || (j..end).any(|k| at(k) == "as" && at(k + 1) == "default");
                }
                // 클래스를 만들 때 적는 constructor(…) { }는 두고, 함수의 constructor를 꺼내 쓰는 길만 막는다.
                "constructor" if at(i + 1) != "(" || has(". ?. new", last) => return no("constructor는 꺼내 쓸 수 없습니다"),
                "createElement" => {
                    let safe = match t.get(i + 2) { Some(a) if a.k == K::Id => a.s.starts_with(char::is_uppercase), Some(a) if a.k == K::Str => !has(TAGS, &a.s.to_lowercase()), _ => false };
                    if at(i + 1) != "(" || !safe || !has(", ) .", at(i + 3)) { return no("createElement에는 'div'나 'canvas' 같은 그리는 태그 이름을 바로 적어 주세요. 파일을 불러오는 태그는 쓸 수 없습니다"); }
                }
                // 있는지만 묻거나 숫자를 읽거나 canvas를 만드는 것은 괜찮다.
                "window" | "document" if last == "typeof" && has("= !", at(i + 1)) && at(i + 2) == "=" || at(i + 1) == "." && has("devicePixelRatio innerWidth innerHeight createElement fonts", at(i + 2)) => {}
                _ if moves(s, i + 1) && !(at(i + 1) == "=" && has("const let var", last)) => return page(),
                _ if all.contains(&s) && !(at(i + 1) == "." && part(at(i + 2))) => return no(&format!("{s}에서 쓸 수 있는 것은 다음과 같습니다: {REMOTION}")),
                _ => deny(s)?,
            },
            K::Tag => {
                for p in s.split(['.', ':']) { deny(p)?; }
                if s.starts_with(char::is_lowercase) && has(TAGS, &s.to_lowercase()) { return no(&format!("<{s}> 태그는 쓸 수 없습니다. 파일이나 주소를 불러오지 말고 태그와 CSS, SVG, canvas로 직접 그려 주세요")); }
                if s.split_once('.').is_some_and(|(a, b)| all.contains(&a) && !part(b.split('.').next().unwrap())) { return no(&format!("<{s}>는 쓸 수 없습니다. remotion에서 쓸 수 있는 것은 다음과 같습니다: {REMOTION}")); }
            }
            K::Attr => {
                let (tag, a) = s.split_once(' ').unwrap();
                deny(a)?;
                if has("href xlinkHref xlink:href", a) && !text(i + 1 + (at(i + 1) == "{") as usize).is_some_and(|v| v.starts_with('#')) { return no("href에는 이 그림 안을 가리키는 #이름 만 쓸 수 있습니다"); }
                if has("background ping action formAction data poster", a) && tag.starts_with(char::is_lowercase) { return no(&format!("<{tag}>의 {a} 속성은 쓸 수 없습니다. 모양은 style로 적어 주세요")); }
            }
            K::Str | K::Tpl => {
                if let Some(why) = css(s) { return no(why); }
                if has("{ ,", last) && at(i + 1) == ":" { deny(s)?; }
                if has("constructor __proto__ innerHTML dangerouslySetInnerHTML", s) { return no(&format!("'{s}'은(는) 쓸 수 없습니다")); }
            }
            // 값['이름']과 {['이름']: 값}. 이름을 이어 붙이면 위에서 막은 이름을 숨길 수 있다.
            K::Op if s == "[" => {
                let end = close(i);
                let value = |j: usize| t.get(j).is_some_and(|t| matches!(t.k, K::Str | K::Tpl) || has(") ] }", at(j)) || t.k == K::Id && !has(ODD, &t.s) && t.s != "return");
                let member = value(i.wrapping_sub(1)) || last == "?." || last == "!" && value(i.wrapping_sub(2)) || has("{ ,", last) && at(end + 1) == ":";
                if !member { continue; }
                for (j, v) in (i + 1..end).filter_map(|j| Some((j, text(j)?))) {
                    deny(v)?;
                    if v == "createElement" { return no("createElement는 점(.)으로 이어 그대로 적어 주세요"); }
                    if moves(v, end + 1) { return no(&format!("['{v}']은(는) 페이지를 옮기거나 새 창을 여는 이름이라 이렇게 쓸 수 없습니다. 직접 만든 이름이면 다른 이름으로 바꿔 주세요")); }
                    if has("+ , .", at(j - 1)) || has("+ , .", at(j + 1)) || t[j].k == K::Tpl && at(j + 1) == "{" { return no("[ ] 안에서 글을 이어 붙여 이름을 만들 수 없습니다. 이름을 그대로 적거나 번호로 꺼내 주세요. 새로 만드는 목록이면 앞 줄 끝에 ;를 적어 주세요"); }
                }
            }
            _ => {}
        }
    }
    if out { Ok(()) } else { Err("컴포넌트를 export default로 내보내야 합니다".into()) }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    /// test 폴더의 글을 "//// 이름" 줄로 나눈다.
    pub fn parts(s: &str) -> Vec<(&str, &str)> { s.split("\n//// ").skip(1).map(|p| p.split_once('\n').unwrap()).collect() }
    #[test]
    fn 그림만_그리는_코드는_받는다() {
        let samples = format!("\n{}", include_str!("test/samples.txt"));
        let samples = parts(&samples);
        assert!(samples.len() >= 12);
        for (name, code) in samples { assert_eq!(check(code), Ok(()), "{name}"); }
        for t in super::super::TEMPLATES { assert_eq!(check(t.3), Ok(()), "{}", t.0); }
        // 막는 이름과 비슷하거나 글과 주석에만 나오는 것
        for ok in [
            "// import x from 'fs'; require('fs') url(http://a)\n/* import(\"fs\") eval('1') */",
            "const t = 'https://example.com/a'; const u = \"fetch('x')\"; const v = `require('fs')`;",
            "const f = () => <p>fetch, eval, import, require('fs'), window.open 이라고 적은 글</p>;",
            "import React, * as All from 'react'; import {type VideoConfig, spring as s, SpringConfig} from 'remotion'; import type {FC} from 'react';",
            "import React, {createElement} from 'react'; const f = () => createElement('div', null);",
            "import * as R from 'remotion'; const f = (c: R.VideoConfig) => <R.Series.Sequence durationInFrames={R.random(1)}/>;",
            "const w = typeof window !== 'undefined' ? window.innerWidth : 1920;",
            "const items = [{location: '서울', open: 1}]; const f = items.map(({location, open}) => location + open).concat(items.map((d) => d.location));",
            "const top = [3, 2, 1].slice(0, 2), frames = [0, 10]; const y = frames[1] + top[0];",
            "const y = !['a', 'b'].includes('a'); const c = {a: 1}['a'];",
            "const f = (n?: string, m?: string) => <b>{n && <i>({n} 'a' /)</i>}{m || <i>(없음)</i>}</b>;",
            "const f = (n: number) => [...`${n}%`].map((c) => c + (n > 9 ? `a` : `b`)).join(``);",
            "const g = `url(\"data:image/svg+xml,%3Csvg filter='url(%23n)'/%3E\")`; const f = <rect fill=\"url(#g)\" style={{mask: `url(#${1})`}}/>;",
            "const r = 'a/b'.split(/\\//).map((s) => s.replace(/[/'\"`]/g, '')); const a = (3 + 4) / 2 / 'a'.length;",
        ] { assert_eq!(check(&format!("{ok}\nexport default () => null;")), Ok(()), "{ok}"); }
    }
    #[test]
    fn 그_밖의_것은_거른다() {
        let bad = |name: &str, code: &str| { let e = check(code).expect_err(name); assert!(!e.contains("내보내야 합니다"), "{name}: {e}"); };
        let list: Vec<_> = include_str!("test/refuse.txt").lines().filter(|l| !l.is_empty() && !l.starts_with("# ")).collect();
        assert!(list.len() > 200);
        for l in list { bad(l, &(l.replace('⏎', "\n") + if l.contains("export default") { "" } else { "\nexport default () => null;" })); }
        // 돌려 보는 시험(motion.rs)에 쓰는 것도 모두 여기서 먼저 걸린다.
        let attacks = parts(include_str!("test/attacks.txt"));
        for (name, code) in attacks[1..].iter().filter(|a| !a.0.starts_with('*')) { bad(name, &format!("{}\n{code}\nexport default Ok;", if name.starts_with('!') { "" } else { attacks[0].1.split("const w: any").next().unwrap() })); }
        for (name, code) in [("줄바꿈 글자", "// a\u{2028}fetch('x');"), ("줄바꿈 글자 2", "// a\rfetch('x');"), ("깊이", &"[".repeat(5000)), ("길이", &"/".repeat(60_001))] { bad(name, &format!("{code}\nexport default 1;")); }
        for code in ["", "export const a = 1;", "const a = 'export default 1';", "// export default\nconst a = 1;"] { assert!(check(code).unwrap_err().contains("내보내야"), "{code}"); }
        for code in ["export default () => <b>x;", "export default (() => null;", "export default () => null);", "export default '", "export default `${", "export default /a", "export default <", "export default <a b=", "export default '\\u{"] { check(code).unwrap_err(); }
    }
    #[test]
    fn 고칠_곳을_알려_준다() {
        let e = check("import React from 'react';\nimport {Img} from 'remotion';\nexport default () => <Img/>;").unwrap_err();
        assert!(e.starts_with("2번째 줄: Img") && e.contains("SVG"), "{e}");
        let e = check("export default () => {\n  /* 한\n 줄 */ const a = `\n`; return fetch;\n};").unwrap_err();
        assert!(e.starts_with("4번째 줄: fetch"), "{e}");
    }
}
