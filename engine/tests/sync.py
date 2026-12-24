#!/usr/bin/env python3
"""tests/sync.mov를 만든다. 같은 소리가 두 트랙에 들어 있고, 2번 트랙이 0.4초 늦다.
1번 트랙은 ffmpeg의 압축기, 2번 트랙은 애플의 압축기로 만들어 두 가지를 읽는 자리가 같은지 볼 수 있다. 맥에서 ffmpeg가 있어야 한다."""
import array, math, os, random, subprocess, tempfile, wave

random.seed(7)
RATE, LATE = 48000, int(0.4 * 48000)
n = 12 * RATE + LATE
# 높이와 크기가 제멋대로 바뀌는 두 음
x, phase, now, goal, level, to = [0.0] * n, [0.0, 0.0], [300.0, 900.0], [300.0, 900.0], 0.0, 0.5
for i in range(n):
    if i % 2400 == 0:
        goal = [random.uniform(150, 600), random.uniform(500, 1400)]
        if i % 7200 == 0: to = random.choice([0, 0.4, 0.8, 0.8])
    level += (to - level) * 0.002
    for j in (0, 1):
        now[j] += (goal[j] - now[j]) * 0.0006
        phase[j] += 2 * math.pi * now[j] / RATE
    x[i] = level * (0.6 * math.sin(phase[0]) + 0.35 * math.sin(phase[1]))

with tempfile.TemporaryDirectory() as d:
    for name, part in (('a.wav', x[LATE:]), ('b.wav', x[:n - LATE])):
        with wave.open(f'{d}/{name}', 'wb') as w:
            w.setnchannels(1); w.setsampwidth(2); w.setframerate(RATE)
            w.writeframes(array.array('h', [int(v * 28000) for v in part]).tobytes())
    subprocess.run(['ffmpeg', '-v', 'error', '-y', '-i', f'{d}/a.wav', '-i', f'{d}/b.wav', '-map', '0', '-map', '1', '-c:a:0', 'aac', '-b:a:0', '24k', '-c:a:1', 'aac_at', '-b:a:1', '24k',
                    '-map_metadata', '-1', '-fflags', '+bitexact', os.path.join(os.path.dirname(os.path.abspath(__file__)), 'sync.mov')], check=True)
