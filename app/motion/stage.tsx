// AI가 쓴 그림을 올리는 무대. draw.cjs가 Remotion과 함께 묶는 것은 이 파일뿐이고, AI의 코드는 window.motion이라는 함수로 따로 들어온다.
import React from 'react';
import * as remotion from 'remotion';
import '@remotion/studio/renderEntry';

const w = window as any, parts: any = {react: React, remotion}, box = {exports: {} as any};
w.React = React; // import React를 빼먹은 코드도 그려지게
let Motion: any;
try {
  // 그 코드가 불러올 수 있는 것은 이 둘뿐이다. 파일이나 다른 묶음은 이 화면에 아예 없다.
  w.motion((name: string) => { if (!Object.hasOwn(parts, name)) throw new Error(`react와 remotion만 불러올 수 있습니다: ${name}`); return parts[name]; }, box, box.exports);
  Motion = box.exports.default;
  if (!Motion) throw new Error('컴포넌트를 export default로 내보내야 합니다');
} catch (e) { Motion = () => { throw e; }; } // 여기서 멈추면 Remotion이 까닭도 모른 채 기다리기만 하므로 그릴 때 알린다.
// Remotion은 뒤쪽 장면에서 난 오류를 가끔 놓치고 빈 장면을 넣는다. 오류가 나면 곧바로 멈추게 한다.
class Stage extends React.Component<any, {bad?: boolean}> {
  state = {} as {bad?: boolean};
  static getDerivedStateFromError() { return {bad: true}; }
  componentDidCatch(e: Error) { remotion.cancelRender(e); }
  render() { return this.state.bad ? null : <Motion {...this.props} />; }
}
const s = document.createElement('style');
s.textContent = '* { word-break: keep-all; overflow-wrap: break-word; }';
document.head.appendChild(s);
// 크기와 길이는 draw.cjs가 정한다. 여기 숫자는 자리만 채운다.
remotion.registerRoot(() => <remotion.Composition id="Motion" component={Stage} durationInFrames={1} fps={30} width={2} height={2} />);
