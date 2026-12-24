import React from 'react';
import {AbsoluteFill, interpolate, spring, useCurrentFrame, useVideoConfig} from 'remotion';
const font = "'Apple SD Gothic Neo', 'Malgun Gothic', sans-serif";
const shadow = '0 4px 24px rgba(0,0,0,.55)';
const useOut = () => { const f = useCurrentFrame(); const {durationInFrames: d} = useVideoConfig(); return interpolate(f, [d - 12, d - 1], [1, 0], {extrapolateLeft: 'clamp', extrapolateRight: 'clamp'}); };
export default ({lines, accent}: any) => {
  const f = useCurrentFrame(); const {fps, width} = useVideoConfig();
  const s = spring({frame: f, fps, config: {damping: 13}}), b = spring({frame: f - 14, fps, config: {damping: 14}});
  return <AbsoluteFill style={{justifyContent: 'center', alignItems: 'center', fontFamily: font, textShadow: shadow}}>
    <div style={{fontSize: Math.min(130, width * 1.2 / Math.max(5, String(lines[0]).length)), textAlign: 'center', fontWeight: 900, color: 'white', transform: `scale(${0.6 + 0.4 * s})`, opacity: Math.min(1, s)}}>{lines[0]}</div>
    <div style={{width: 520 * b, height: 10, borderRadius: 5, background: accent, margin: '34px 0'}} />
    {lines[1] ? <div style={{fontSize: 58, fontWeight: 700, color: accent, opacity: Math.min(1, b), transform: `translateY(${(1 - b) * 40}px)`}}>{lines.slice(1).join(' ')}</div> : null}
  </AbsoluteFill>;
};
