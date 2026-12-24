// 움직이는 그래픽 하나를 그린다: node <작업 폴더>/draw.cjs <Remotion 폴더>
// 작업 폴더의 Motion.tsx는 AI가 쓴 코드라 믿지 않는다. Remotion의 render 명령은 코드를 묶으면서 적힌 대로 내 파일을 넣거나
// Node 안에서 실행하기도 해서 쓰지 않는다. 코드는 글자로만 바꾸고, 파일도 인터넷도 없는 화면 안에서 돌린다.
// 그래서 앞의 검사(motion.rs의 check)를 빠져나간 코드라도 그림밖에 그리지 못한다.
'use strict';
const fs = require('fs'), path = require('path'), http = require('http'), cp = require('child_process');
fs.writeSync(1, '그리기를 시작합니다\n'); // motion.rs는 이 글이 나오면 여기까지는 왔다고 본다.
const job = __dirname, root = process.argv[2], tmp = path.join(job, 'tmp');
fs.mkdirSync(tmp, {recursive: true});
process.env.TMPDIR = process.env.TEMP = process.env.TMP = tmp; // 크롬과 Remotion이 만드는 임시 파일도 작업 폴더와 함께 지워지게
// 앱이 꺼지면 적은 것을 읽을 쪽이 없어 여기서 오류가 난다. 혼자 남아 계속 그리지 않고, 치워 줄 앱이 없으니 작업 폴더도 스스로 치운다.
process.stdout.on('error', () => { process.on('exit', () => fs.rmSync(job, {recursive: true, force: true, maxRetries: 3})); process.exit(1); });
process.chdir(root); // Remotion은 지금 폴더를 보고 브라우저를 찾는다.
const need = require('module').createRequire(path.join(root, 'node_modules/@remotion/cli/remotion-cli.js'));
const inside = path.dirname(need.resolve('@remotion/renderer'));
// Remotion 안쪽의 함수를 바꿔 끼운다. 판이 달라 그 함수가 없으면 벽이 빠진 채 도는 대신 멈춘다.
const swap = (file, name, to) => { const m = require(path.join(inside, file)); if (typeof m[name] !== 'function') throw new Error(`Remotion의 판이 다릅니다: ${name}`); m[name] = to; };
swap('assets/read-file.js', 'readFile', async () => { throw new Error('내려받지 않습니다'); }); // 화면이 Remotion의 서버(/proxy)에 부탁해도 Node가 대신 받아 오지 않게
swap('collect-assets.js', 'collectAssets', async () => []); // 화면이 적어 낸 소리와 영상의 주소도 마찬가지
// Remotion은 빈 포트를 3000번부터 모든 주소에서 들어 보며 찾는다. 그러면 방화벽이 허락을 물을 수 있고, 한 주소에서만 찾게 하면 3000번에 켜 둔 내 개발 서버를 가린다. 컴퓨터가 골라 주는 것을 쓴다.
swap('get-port.js', 'getDesiredPort', async () => ({port: 0, unlockPort() {}}));
const {spawn} = cp;
cp.spawn = (...a) => { for (const o of a) if (o && o.detached) o.detached = false; return spawn(...a); }; // 크롬이 따로 떨어져 나가면 작업을 멈춰도 혼자 계속 돈다.
const {renderMedia} = need('@remotion/renderer'), {BundlerInternals: {esbuild, indexHtml}} = need('@remotion/bundler');

// 화면에 줄 권한. sandbox는 저장소·새 창·내려받기를 막고, connect-src가 없으므로 어디에도 연결하지 못한다.
// 카메라·마이크·클립보드·위치는 켜도 되는지 묻지도 못하게 한다.
const rules = "default-src 'none'; script-src 'self' 'unsafe-inline'; worker-src 'none'; style-src 'unsafe-inline'; img-src data: blob:; media-src data: blob:; font-src data:; sandbox allow-scripts", off = 'camera=(), microphone=(), clipboard-read=(), geolocation=()';
let code = '';
(async () => {
  const {size: [width, height], frames, clear, props} = JSON.parse(fs.readFileSync(path.join(job, 'job.json'), 'utf8'));
  const read = (name) => fs.readFileSync(path.join(job, name), 'utf8'), target = 'chrome85', tsconfigRaw = '{}';
  ({code} = await esbuild.transform(read('Motion.tsx'), {loader: 'tsx', format: 'cjs', charset: 'utf8', target, tsconfigRaw, sourcefile: 'Motion.tsx'}));
  // internals.mjs는 편집 화면이라 크기만 하고 쓰이지 않는다.
  const stage = await esbuild.build({stdin: {contents: read('stage.tsx'), loader: 'tsx', resolveDir: path.join(root, 'node_modules/@remotion/cli')}, bundle: true, write: false, format: 'iife', target, tsconfigRaw, define: {'process.env.NODE_ENV': '"production"'}, external: ['./internals.mjs'], logLevel: 'silent'});
  const html = indexHtml({publicPath: './', staticHash: './public', outputHash: null, remotionRoot: '', numberOfAudioTags: 0, publicFiles: [], title: '', projectName: '', publicFolderExists: null, installedDependencies: null, packageManager: 'unknown', audioLatencyHint: 'playback', audioContextMode: 'suspend-when-idle', sampleRate: 48000, logLevel: 'info', mode: 'bundle'});
  const files = {
    '/index.html': ['text/html', html.replace('<script src=', '<script crossorigin src="./motion.js"></script><script crossorigin src=')], // crossorigin이 없으면 오류의 까닭이 가려진다.
    '/motion.js': ['text/javascript', `window.motion = function (require, module, exports) {\n${code}\n};`],
    '/bundle.js': ['text/javascript', stage.outputFiles[0].contents],
  };
  const server = http.createServer((q, s) => { const [type, body] = files[q.url] || ['text/plain', '']; s.writeHead(files[q.url] ? 200 : 404, {'content-type': `${type}; charset=utf-8`, 'content-security-policy': rules, 'permissions-policy': off, 'access-control-allow-origin': 'null'}).end(body); }).on('connect', (q, s) => s.destroy());
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  const at = `127.0.0.1:${server.address().port}`;
  // 위의 권한은 페이지를 옮기는 것까지는 막지 못한다. 크롬이 밖으로 보내는 것은 모두 이 서버를 거치게 하고(없는 주소로 답한다) 이름도 찾지 못하게 한다.
  const flags = {'no-proxy-server': false, 'proxy-server': `http://${at}`, 'proxy-bypass-list': `<-loopback>;${at}`, 'host-resolver-rules': 'MAP * ~NOTFOUND, EXCLUDE 127.0.0.1', 'force-webrtc-ip-handling-policy': 'disable_non_proxied_udp', 'allow-chrome-scheme-url': false};
  await renderMedia({
    serveUrl: `http://${at}/index.html`, composition: {id: 'Motion', width, height, fps: 30, durationInFrames: frames, props, defaultProps: {}}, inputProps: props, chromiumOptions: {flags}, logLevel: 'error',
    ...(clear ? {codec: 'prores', proResProfile: '4444', pixelFormat: 'yuva444p10le', imageFormat: 'png'} : {codec: 'h264'}), outputLocation: path.join(job, clear ? 'out.mov' : 'out.mp4'),
    onProgress: ({renderedFrames}) => console.log(`Rendered ${renderedFrames}/${frames}`),
  });
  process.exit(0);
})().catch((e) => {
  // 고쳐 쓸 수 있게 까닭과 그 줄만 적어 둔다. 화면이 콘솔에 찍은 글과 섞이지 않게 파일로 넘긴다.
  const s = String(e && e.stack || e), line = e && e.errors && e.errors[0] && e.errors[0].location ? e.errors[0].location.lineText : code.split('\n')[(/motion\.js:(\d+)/.exec(s) || [0, 0])[1] - 2];
  const hint = /delayRender\(\)/.test(s) ? 'delayRender()로 기다리게 했으면 continueRender()를 불러야 합니다.' : /timed out|timeout/i.test(s) ? '끝나지 않는 반복이 있거나 한 장면에서 하는 계산이 너무 많습니다.' : /crashed|disconnected|Target closed/.test(s) ? '그리던 화면이 꺼졌습니다. 메모리를 너무 많이 썼을 수 있으니 개수나 크기를 줄여 주세요.' : '';
  fs.writeFileSync(path.join(job, 'error.txt'), [s.split('\n    at ')[0].slice(0, 600), line && `문제가 난 줄: ${line.trim().slice(0, 200)}`, hint].filter(Boolean).join('\n'));
  process.exit(1);
});
