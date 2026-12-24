import React from 'react';
import {AbsoluteFill, interpolate, spring, useCurrentFrame, useVideoConfig} from 'remotion';
const font = "'Apple SD Gothic Neo', 'Malgun Gothic', sans-serif";
const shadow = '0 4px 24px rgba(0,0,0,.55)';
const useOut = () => { const f = useCurrentFrame(); const {durationInFrames: d} = useVideoConfig(); return interpolate(f, [d - 12, d - 1], [1, 0], {extrapolateLeft: 'clamp', extrapolateRight: 'clamp'}); };
export default ({lines, accent}: any) => {
  const f = useCurrentFrame(); const {fps, durationInFrames, width} = useVideoConfig(); const out = useOut();
  const items = lines.slice(1), gap = Math.max(8, Math.min(28, (durationInFrames * 0.55) / Math.max(1, items.length)));
  const size = items.length > 5 ? 46 : 58, t = spring({frame: f, fps, config: {damping: 16}});
  return <AbsoluteFill style={{justifyContent: 'center', alignItems: 'center', fontFamily: font, opacity: out}}>
    <div style={{background: 'rgba(12,12,16,.88)', borderRadius: 28, padding: '64px 84px', minWidth: Math.min(900, width * .84), maxWidth: Math.min(1500, width * .9), boxSizing: 'border-box', transform: `scale(${0.9 + 0.1 * t})`, opacity: Math.min(1, t)}}>
      <div style={{fontSize: 76, fontWeight: 800, color: 'white', marginBottom: 34}}>{lines[0]}</div>
      {items.map((x: string, i: number) => { const s = spring({frame: f - 12 - i * gap, fps, config: {damping: 15}});
        return <div key={i} style={{display: 'flex', alignItems: 'center', gap: 26, margin: '18px 0', opacity: Math.min(1, s), transform: `translateX(${(1 - s) * 60}px)`}}>
          <div style={{width: 48, height: 48, borderRadius: 24, background: accent, color: '#0c0c10', fontSize: 28, fontWeight: 800, display: 'flex', alignItems: 'center', justifyContent: 'center', flexShrink: 0}}>{i + 1}</div>
          <div style={{fontSize: size, fontWeight: 600, color: 'white'}}>{x}</div></div>; })}
    </div>
  </AbsoluteFill>;
};
