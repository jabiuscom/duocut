import React from 'react';
import {AbsoluteFill, interpolate, spring, useCurrentFrame, useVideoConfig} from 'remotion';
const font = "'Apple SD Gothic Neo', 'Malgun Gothic', sans-serif";
const shadow = '0 4px 24px rgba(0,0,0,.55)';
const useOut = () => { const f = useCurrentFrame(); const {durationInFrames: d} = useVideoConfig(); return interpolate(f, [d - 12, d - 1], [1, 0], {extrapolateLeft: 'clamp', extrapolateRight: 'clamp'}); };
export default ({lines, accent}: any) => {
  const f = useCurrentFrame(); const {fps, width} = useVideoConfig(); const out = useOut();
  const size = Math.min(150, width * 1.2 / Math.max(8, String(lines[0]).length));
  return <AbsoluteFill style={{justifyContent: 'center', alignItems: 'center', fontFamily: font, opacity: out, textShadow: shadow}}>
    <div style={{display: 'flex', overflow: 'hidden', padding: '10px 30px', whiteSpace: 'pre'}}>
      {Array.from(String(lines[0])).map((c, i) => { const s = spring({frame: f - i * 2, fps, config: {damping: 14}});
        return <span key={i} style={{fontSize: size, fontWeight: 900, color: 'white', display: 'inline-block', transform: `translateY(${(1 - s) * 120}%)`}}>{c}</span>; })}
    </div>
    <div style={{width: 260 * spring({frame: f - 14, fps, config: {damping: 16}}), height: 10, borderRadius: 5, background: accent, margin: '14px 0 26px'}} />
    {lines[1] ? <div style={{fontSize: 56, fontWeight: 600, color: 'white', opacity: interpolate(f, [22, 36], [0, 1], {extrapolateLeft: 'clamp', extrapolateRight: 'clamp'})}}>{lines.slice(1).join(' ')}</div> : null}
  </AbsoluteFill>;
};
