"""시험용 영상들을 만든다. ffmpeg가 있어야 한다: python3 engine/tests/samples.py

clock  1280x720, 30장/초, 2초. 장면마다 밝기가 달라 몇 번째 장면인지 알 수 있고, 소리는 1초부터 난다(src/soft/round.rs의 Clock과 같다).
       OBS가 찍은 것처럼 장면의 순서를 바꿔 담는다(B 프레임 2장).
cut    clock.mp4의 앞 0.5초를 다시 압축하지 않고 잘라 낸 것. 앞의 장면은 파일에 남아 있고, 건너뛰라고만 적혀 있다.
pieces clock.mp4를 조각으로 저장한 것(OBS의 Fragmented MP4).
late   clock.mp4의 화면을 0.04초, 소리를 0.01초 늦춘 것.
edit   앞의 0.128초를 건너뛰라고 적힌 조용한 소리(src/edit.m4a). 윈도우가 그 말을 거꾸로 알아듣는지 보는 데 쓴다.
tracks 소리 트랙 셋이 차례대로 큰 소리, 가운데 소리, 작은 소리다.
"""
import os
import subprocess

HERE = os.path.dirname(os.path.abspath(__file__))
W, H = 1280, 720
SOUND = ["-f", "lavfi", "-i"]
H264 = ["-c:v", "libx264", "-preset", "veryfast", "-pix_fmt", "yuv420p"]


def ffmpeg(*args, data=b""):
    subprocess.run(["ffmpeg", "-v", "error", "-y", *args], input=data, check=True)


def frame(n):
    top = bytes((200, 40, 40)) * (W // 2) + bytes((40, 40, 200)) * (W // 2)
    low = bytes((40 + n % 30 * 6,) * 3) * (W // 2) + bytes((40 + n // 30 * 20,) * 3) * (W // 2)
    return top * (H // 4) + low * (H - H // 4)


shots = b"".join(frame(n) for n in range(60))
for name in ("clock.mp4", "clock.mkv"):
    ffmpeg("-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}", "-r", "30", "-i", "-", *SOUND, "aevalsrc='if(lt(t,1),0,0.25*sin(2*PI*440*t))':s=48000:d=2",
           "-vf", "scale=out_color_matrix=bt709:out_range=tv", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709",
           *H264, "-bf", "2", "-g", "30", "-c:a", "aac", "-b:a", "32k", os.path.join(HERE, name), data=shots)
ffmpeg(*SOUND, "anullsrc=r=8000:cl=mono", "-t", "0.4", "-c:a", "aac", "-b:a", "8k", "-map_metadata", "-1", "-fflags", "+bitexact", "-flags:a", "+bitexact",
       os.path.join(HERE, "..", "src", "edit.m4a"))
CLOCK = os.path.join(HERE, "clock.mp4")
ffmpeg("-ss", "0.5", "-i", CLOCK, "-c", "copy", os.path.join(HERE, "cut.mp4"))
ffmpeg("-i", CLOCK, "-c", "copy", "-movflags", "+frag_keyframe+empty_moov+delay_moov", os.path.join(HERE, "pieces.mp4"))
ffmpeg("-itsoffset", "0.04", "-i", CLOCK, "-itsoffset", "0.01", "-i", CLOCK, "-map", "0:v", "-map", "1:a", "-c", "copy", os.path.join(HERE, "late.mp4"))
tones = [x for v in ("0.8", "0.2", "0.05") for x in (*SOUND, f"sine=440:r=48000:d=1,volume={v}")]
ffmpeg("-f", "lavfi", "-i", "color=gray:s=64x36:r=10:d=1", *tones, "-map", "0", "-map", "1", "-map", "2", "-map", "3",
       *H264, "-c:a", "aac", "-b:a", "32k", os.path.join(HERE, "tracks.mov"))
