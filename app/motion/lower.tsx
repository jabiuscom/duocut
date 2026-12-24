import React from 'react';
import {AbsoluteFill, interpolate, spring, useCurrentFrame, useVideoConfig} from 'remotion';
const font = "'Apple SD Gothic Neo', 'Malgun Gothic', sans-serif";
const shadow = '0 4px 24px rgba(0,0,0,.55)';
const useOut = () => { const f = useCurrentFrame(); const {durationInFrames: d} = useVideoConfig(); return interpolate(f, [d - 12, d - 1], [1, 0], {extrapolateLeft: 'clamp', extrapolateRight: 'clamp'}); };
export default ({lines, accent}: any) => {
  const f = useCurrentFrame(); const {fps} = useVideoConfig(); const out = useOut();
  const a = spring({frame: f, fps, config: {damping: 18}}), b = spring({frame: f - 7, fps, config: {damping: 18}});
  return <AbsoluteFill style={{justifyContent: 'flex-end', padding: '0 0 110px 100px', fontFamily: font, opacity: out}}>
    <div style={{display: 'flex', alignItems: 'stretch'}}>
      <div style={{width: 12, background: accent, transform: `scaleY(${a})`, borderRadius: 6}} />
      <div style={{overflow: 'hidden', marginLeft: 20}}>
        <div style={{background: 'rgba(12,12,16,.86)', padding: '22px 44px', borderRadius: 12, transform: `translateX(${(b - 1) * 110}%)`}}>
          <div style={{fontSize: 64, fontWeight: 800, color: 'white'}}>{lines[0]}</div>
          {lines[1] ? <div style={{fontSize: 36, fontWeight: 500, color: accent, marginTop: 6}}>{lines.slice(1).join(' ')}</div> : null}
        </div>
      </div>
    </div>
  </AbsoluteFill>;
};
