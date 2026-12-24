"""만든 앱이 실제로 도는지 확인한다. 앱을 켜고, MCP로 짧은 영상을 만들어 내보내 보고, 끈다.

    python3 tools/smoke.py                  build 폴더에 만들어 둔 앱으로
    python3 tools/smoke.py <실행 파일>      다른 앱으로

앱 창이 잠깐 떴다가 사라진다. 편집과 결과는 임시 폴더에만 두고 끝나면 지운다. 키 보관함과 인터넷은 쓰지 않는다.
파이썬에 들어 있는 것만 쓴다(맥에 딸려 오는 3.9에서도 돈다).
"""
import base64, json, os, pathlib, re, shutil, socket, subprocess, sys, tempfile, time, urllib.error, urllib.request

APP = pathlib.Path(__file__).resolve().parent.parent / ("build/DuoCut/DuoCut.exe" if os.name == "nt" else "build/DuoCut.app/Contents/MacOS/duocut")
TOOLS = {"new_project", "add_text", "add_effect", "generate_sound_effect", "wait_job", "snapshot", "export", "get_state"}
START, WORK = 90, 240  # 앱이 켜질 때까지, 만들기와 내보내기가 끝날 때까지 기다리는 시간(초). 자동 시험 컴퓨터는 느리다.
DIRECT = urllib.request.build_opener(urllib.request.ProxyHandler({}))  # 회사 프록시가 켜져 있어도 이 컴퓨터 안의 주소로 바로 간다


class Fail(Exception): pass


def free_port():
    """비어 있는 포트를 고른다. DUOCUT_PORT로 정해 주었으면 그 번호가 비었는지 본다. 이미 켜 둔 앱을 건드리지 않기 위해서다."""
    want = int(os.environ.get("DUOCUT_PORT", 0))
    with socket.socket() as s:
        try: s.bind(("127.0.0.1", want))
        except OSError: raise Fail(f"{want}번 포트를 다른 프로그램이 쓰고 있습니다. DuoCut이 켜져 있으면 끄거나 DUOCUT_PORT로 다른 번호를 정해 주세요.")
        return s.getsockname()[1]


class Client:
    def __init__(self, port, key): self.url, self.key, self.count = f"http://127.0.0.1:{port}/mcp", key, 0

    def call(self, method, params=None):
        self.count += 1
        body = json.dumps({"jsonrpc": "2.0", "id": self.count, "method": method, "params": params or {}}).encode()
        head = {"Content-Type": "application/json", **({"Authorization": f"Bearer {self.key}"} if self.key else {})}
        with DIRECT.open(urllib.request.Request(self.url, body, head), timeout=120) as r: got = json.load(r)
        if "error" in got: raise Fail(f"{method}: {got['error']}")
        return got["result"]

    def tool(self, tool, **args):
        got = self.call("tools/call", {"name": tool, "arguments": args})
        text = "\n".join(c["text"] for c in got["content"] if c["type"] == "text")
        if got.get("isError"): raise Fail(f"{tool}: {text}")
        return text, [base64.b64decode(c["data"]) for c in got["content"] if c["type"] == "image"]


def refused(port):
    """키 없이 부르면 거절하는가."""
    try: Client(port, "").call("ping")
    except urllib.error.HTTPError as e:
        with e: return e.code in (401, 403)
    return False


def boxes(d, at, end):
    """mp4를 이루는 상자를 차례로 (이름, 내용의 시작, 끝)으로 준다."""
    while at < end:
        size, name, head = int.from_bytes(d[at:at + 4], "big"), d[at + 4:at + 8], 8
        if size == 1: size, head = int.from_bytes(d[at + 8:at + 16], "big"), 16
        if size == 0: size = end - at
        if size < head or at + size > end: raise Fail("내보낸 mp4가 중간에 끊겼습니다")
        yield name, at + head, at + size
        at += size


def video(d):
    """내보낸 mp4의 길이(초). 길이는 moov 안의 mvhd에 적혀 있다. 화면과 소리가 다 들어 있지 않으면 실패한다."""
    top = {n: (a, b) for n, a, b in boxes(d, 0, len(d))}
    if b"ftyp" not in top or b"moov" not in top: raise Fail("내보낸 파일이 mp4가 아닙니다")
    a, b = top[b"moov"]
    for kind, what in ((b"vide", "화면이"), (b"soun", "소리가")):
        if kind not in d[a:b]: raise Fail(f"내보낸 mp4에 {what} 없습니다")
    for name, at, _ in boxes(d, a, b):
        if name != b"mvhd": continue
        long = d[at] == 1  # 판 1은 날짜와 길이를 8바이트로 적는다
        at += 20 if long else 12
        return int.from_bytes(d[at + 4:at + (12 if long else 8)], "big") / int.from_bytes(d[at:at + 4], "big")
    raise Fail("내보낸 mp4에 길이가 적혀 있지 않습니다")


def until(limit, what, test):
    """test가 값을 줄 때까지 기다린다."""
    end = time.monotonic() + limit
    while time.monotonic() < end:
        got = test()
        if got: return got
        time.sleep(0.3)
    raise Fail(f"{limit}초를 기다렸지만 {what}")


def check(app, port, data, exports):
    def ready():
        if app.poll() is not None: raise Fail(f"앱이 켜지다 꺼졌습니다 (종료 코드 {app.returncode})")
        try:
            key = (data / "mcp-key").read_text(encoding="utf-8").strip()
            c = Client(port, key)
            return key and (c, c.call("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "smoke", "version": "1"}})["serverInfo"]["version"])
        except urllib.error.HTTPError as e:
            with e: raise Fail(f"앱이 키를 받고도 거절했습니다 ({e.code} {e.reason})")
        except OSError: return None  # 아직 키 파일이나 서버가 없다
    began = time.monotonic()
    c, version = until(START, "앱이 MCP로 대답하지 않습니다", ready)
    print(f"  앱이 켜졌습니다 (판 {version}, {time.monotonic() - began:.1f}초)")

    if not refused(port): raise Fail("키가 없어도 앱을 조종할 수 있습니다")
    print("  키가 없으면 거절합니다")

    names = {t["name"] for t in c.call("tools/list")["tools"]}
    if TOOLS - names: raise Fail(f"도구가 빠졌습니다: {', '.join(sorted(TOOLS - names))}")
    print(f"  도구 {len(names)}개를 알려 줍니다")

    c.tool("new_project", name="확인용 영상", shape="wide")
    c.tool("add_text", kind="title", text="안녕하세요. *확인용* 영상입니다", start=0, end=3)
    c.tool("add_effect", start=0.5, end=2.5, effect="zoom", scale=1.3)
    print("  새 프로젝트에 한글 제목과 확대 효과를 넣었습니다")

    said, _ = c.tool("generate_sound_effect", sound="whoosh", at=0.5, provider="system")
    job = re.search(r"\b[0-9a-f]{8}\b", said)
    if not job: raise Fail(f"작업 번호를 받지 못했습니다: {said[:200]}")
    def made():
        j = json.loads(c.tool("wait_job", id=job.group())[0])
        if j["state"] in ("failed", "cancelled"): raise Fail(f"효과음을 만들지 못했습니다: {j['note']}")
        return j["state"] == "done"
    until(WORK, "효과음이 만들어지지 않습니다", made)
    print("  효과음을 만들어 넣었습니다")

    _, pictures = c.tool("snapshot", time=1.5)
    if not pictures or pictures[0][:2] != b"\xff\xd8": raise Fail("장면 그림을 받지 못했습니다")
    print(f"  장면 그림을 받았습니다 ({len(pictures[0]) // 1024}KB)")

    c.tool("export")
    def exported():
        s = json.loads(c.tool("get_state")[0])
        e = s["export"]   # 빈 값은 적혀 오지 않는다
        if e.get("error"): raise Fail(f"내보내지 못했습니다: {e['error']}")
        return s if e.get("last") else None
    state = until(WORK, "내보내기가 끝나지 않습니다", exported)
    files = [f for f in exports.iterdir() if f.is_file()]
    if len(files) != 1 or files[0].suffix != ".mp4": raise Fail(f"내보낸 폴더에 mp4 하나만 있어야 하는데 이렇습니다: {[f.name for f in files]}")
    d = files[0].read_bytes()
    got, want = video(d), state["outputDuration"]
    if want < 2.9 or abs(got - want) > 0.3: raise Fail(f"영상 길이가 다릅니다: 타임라인 {want:.2f}초, 파일 {got:.2f}초")
    if len(d) < 20_000: raise Fail(f"내보낸 파일이 너무 작습니다 ({len(d)}바이트)")
    print(f"  영상을 내보냈습니다 ({got:.1f}초, {len(d) // 1024}KB, {state['export']['seconds']:.1f}초 걸림)")

    # 앱이 스스로 만든 빈 화면과 효과음도 임시 폴더 안에 있어야 한다. 밖이면 쓰는 사람의 진짜 자료 폴더를 건드린 것이다.
    # 맥의 엔진은 한글을 풀어 쓴 경로로 답하므로 글자를 견주지 않고 같은 폴더인지 본다.
    for path in [c["path"] for c in state["clips"]] + [p["path"] for p in state["project"]["proposals"] if p.get("path")]:
        if not any(f.samefile(data.parent) for f in pathlib.Path(path).parents): raise Fail(f"앱이 임시 폴더 밖에 파일을 두었습니다: {path}")
    print("  만든 파일이 모두 임시 폴더 안에 있습니다")


def tail(f, n): return "\n".join(f.read_text(encoding="utf-8", errors="replace").splitlines()[-n:]) if f.is_file() else ""


def main(command):
    print(f"앱 확인: {command[0]}")
    # 한글과 띄어쓰기가 든 폴더에서도 되는지 함께 본다. 사용자 이름이 한글이면 폴더도 한글이다.
    work = pathlib.Path(tempfile.mkdtemp(prefix="DuoCut 확인 ")).resolve()
    data, app = work / "data", None
    try:
        port, folders = free_port(), {n: work / n for n in ("data", "exports", "assets", "recordings")}
        for f in folders.values(): f.mkdir()
        env = {**os.environ, "DUOCUT_KEYS": "memory", "DUOCUT_MCP": "1", "DUOCUT_PORT": str(port), **{f"DUOCUT_{n.upper()}": str(f) for n, f in folders.items()}}
        with open(work / "output.txt", "wb") as out: app = subprocess.Popen(command, env=env, cwd=work, stdin=subprocess.DEVNULL, stdout=out, stderr=out)
        check(app, port, data, folders["exports"])
        print("모두 잘 됩니다.")
        return 0
    except Exception as e:
        print(f"실패: {e if isinstance(e, Fail) else repr(e)}")
        for title, text in (("앱의 기록(duocut.log)", tail(data / "duocut.log", 40)), ("앱이 화면에 쓴 글", tail(work / "output.txt", 20))):
            if text: print(f"--- {title} 끝부분 ---\n{text}")
        return 1
    finally:
        # 여기서 켠 앱만 끈다. 다른 DuoCut이 켜져 있어도 건드리지 않는다.
        if app:
            app.terminate()
            try: app.wait(10)
            except subprocess.TimeoutExpired: app.kill(); app.wait()
        for _ in range(20):  # 윈도우는 앱이 꺼진 뒤에도 파일을 잠깐 붙잡고 있다
            shutil.rmtree(work, ignore_errors=True)
            if not work.exists(): break
            time.sleep(0.5)
        else: print(f"임시 폴더를 지우지 못했습니다: {work}")


if __name__ == "__main__":
    for s in (sys.stdout, sys.stderr): s.reconfigure(encoding="utf-8", errors="replace")  # 윈도우에서 한글을 찍다 멈추지 않게
    command = sys.argv[1:] or [str(APP)]
    if not pathlib.Path(command[0]).is_file(): sys.exit(f"앱이 없습니다: {command[0]}\n먼저 build-mac.sh나 build-windows.ps1로 앱을 만들어 주세요.")
    sys.exit(main(command))
