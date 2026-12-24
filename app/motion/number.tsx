import React from 'react';
import {AbsoluteFill, interpolate, spring, useCurrentFrame, useVideoConfig} from 'remotion';
const font = "'Apple SD Gothic Neo', 'Malgun Gothic', sans-serif";
const shadow = '0 4px 24px rgba(0,0,0,.55)';
const useOut = () => { const f = useCurrentFrame(); const {durationInFrames: d} = useVideoConfig(); return interpolate(f, [d - 12, d - 1], [1, 0], {extrapolateLeft: 'clamp', extrapolateRight: 'clamp'}); };
export default ({lines, accent}: any) => {
  const f = useCurrentFrame(); const {fps, durationInFrames, width} = useVideoConfig(); const out = useOut();
  const m = String(lines[0]).match(/^([^0-9]*)([0-9][0-9,]*\.?[0-9]*)(.*)$/);
  const target = m ? parseFloat(m[2].replace(/,/g, '')) : 0, dec = m && m[2].includes('.') ? m[2].split('.')[1].length : 0;
  const p = 1 - Math.pow(1 - Math.min(1, f / Math.min(45, durationInFrames * 0.5)), 3), s = spring({frame: f, fps, config: {damping: 14}});
  const text = m ? m[1] + (target * p).toLocaleString('en-US', {minimumFractionDigits: dec, maximumFractionDigits: dec}) + m[3] : lines[0];
  return <AbsoluteFill style={{justifyContent: 'center', alignItems: 'center', fontFamily: font, opacity: out, textShadow: shadow}}>
    <div style={{fontSize: Math.min(260, width * 1.5 / Math.max(3, String(text).length)), fontWeight: 900, color: accent, transform: `scale(${s})`, fontVariantNumeric: 'tabular-nums'}}>{text}</div>
    {lines[1] ? <div style={{fontSize: 68, fontWeight: 700, color: 'white', opacity: interpolate(f, [15, 28], [0, 1], {extrapolateLeft: 'clamp', extrapolateRight: 'clamp'})}}>{lines.slice(1).join(' ')}</div> : null}
  </AbsoluteFill>;
};
