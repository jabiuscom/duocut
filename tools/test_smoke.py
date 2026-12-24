"""smoke.py가 될 것은 되고 안 될 것은 안 된다고 하는지, 이 파일로 흉내 낸 앱을 켜서 본다:  python3 tools/test_smoke.py"""
import base64, contextlib, http.server, io, json, os, pathlib, struct, sys, time, unicodedata, unittest

sys.dont_write_bytecode = True
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import smoke


def box(name, *inside): body = b"".join(inside); return struct.pack(">I4s", 8 + len(body), name) + body


def mp4(seconds, kinds=(b"vide", b"soun"), long=False):
    if long: head = box(b"mvhd", b"\1\0\0\0" + bytes(16), struct.pack(">IQ", 600, int(seconds * 600)), bytes(80))
    else: head = box(b"mvhd", bytes(12), struct.pack(">II", 600, int(seconds * 600)), bytes(80))
    return box(b"ftyp", b"mp42" + bytes(4)) + box(b"mdat", bytes(30000)) + box(b"moov", head, *(box(b"trak", box(b"hdlr", bytes(8), k)) for k in kinds))


def fake_app(how):
    """앱 대신 도는 서버. how는 어디가 고장 났는지다."""
    env = {k: v for k, v in os.environ.items() if k.startswith("DUOCUT_")}
    data, key, state = pathlib.Path(env["DUOCUT_DATA"]), "비밀 아닌 시험 키 1234".encode().hex(), {"progress": None, "last": None, "error": None, "seconds": 0.4}
    (data / "duocut.log").write_text("흉내 낸 앱의 기록\n", encoding="utf-8")
    if how == "꺼짐" or env["DUOCUT_KEYS"] != "memory" or not all(pathlib.Path(env[f"DUOCUT_{n}"]).is_dir() for n in ("EXPORTS", "ASSETS", "RECORDINGS")): sys.exit("켜지 못했습니다")
    (data / "mcp-key").write_text(key + "\n", encoding="utf-8")
    blank = data / "blank" / "빈 화면 101014.mp4"
    blank.parent.mkdir(); blank.touch()
    # 맥의 진짜 엔진처럼 한글을 풀어 쓴 경로로 답한다. 다른 운영체제에서는 그것이 다른 파일이다.
    made = __file__ if how == "바깥" else unicodedata.normalize("NFD", str(blank)) if sys.platform == "darwin" else str(blank)

    def tool(name, a):
        if name == "generate_sound_effect": return "만들기를 시작했습니다. 작업 번호: 0a1b2c3d\n{\"id\": \"ffffffff\"}", None
        if name == "wait_job": return json.dumps({"id": a["id"], "state": "failed" if how == "효과음" or a["id"] != "0a1b2c3d" else "done", "note": "소리가 없습니다"}), None
        if name == "snapshot": return "snapshot.jpg", None if how == "그림" else b"\xff\xd8\xff" + bytes(2000)
        if name == "get_state": return json.dumps({"export": {k: v for k, v in state.items() if v is not None}, "outputDuration": 3.0, "clips": [{"path": made}], "project": {"proposals": [{"text": "글자"}, {"path": str(blank)}]}}), None
        if name == "export":
            if how == "내보내기": state["error"] = "디스크가 가득 찼습니다"
            else:
                f = pathlib.Path(env["DUOCUT_EXPORTS"]) / "확인용 영상_edit.mp4"
                d = mp4(1.0 if how == "길이" else 3.02, (b"vide",) if how == "소리" else (b"vide", b"soun"), long=how == "")
                f.write_bytes(d[:-50] if how == "끊김" else d)
                state["last"] = str(f)
        return "했습니다\n{}", None

    class Server(http.server.BaseHTTPRequestHandler):
        def log_message(self, *_): pass
        def do_POST(self):
            q = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            if how == "키" or self.headers["Authorization"] != f"Bearer {key}" and how != "열림": return self.send_error(401)
            if q["method"] == "tools/list": got = {"tools": [{"name": n} for n in smoke.TOOLS if how != "도구" or n != "export"]}
            elif q["method"] == "tools/call":
                text, image = tool(q["params"]["name"], q["params"]["arguments"])
                got = {"content": [{"type": "text", "text": text}] + ([{"type": "image", "data": base64.b64encode(image).decode(), "mimeType": "image/jpeg"}] if image else []), "isError": how == "거절" and q["params"]["name"] == "add_effect"}
            else: got = {"serverInfo": {"version": "1.2.3"}}
            body = json.dumps({"jsonrpc": "2.0", "id": q["id"], "result": got}).encode()
            self.send_response(200); self.send_header("Content-Length", str(len(body))); self.end_headers(); self.wfile.write(body)

    if how == "멈춤": time.sleep(60)
    http.server.ThreadingHTTPServer(("127.0.0.1", int(env["DUOCUT_PORT"])), Server).serve_forever()


class Smoke(unittest.TestCase):
    def run_with(self, how):
        made, said, real, start = [], io.StringIO(), smoke.tempfile.mkdtemp, smoke.subprocess.Popen
        apps = []
        smoke.tempfile.mkdtemp = lambda **k: made.append(real(**k)) or made[-1]
        smoke.subprocess.Popen = lambda *a, **k: apps.append(start(*a, **k)) or apps[-1]
        try:
            with contextlib.redirect_stdout(said): code = smoke.main([sys.executable, __file__, "app", how])
        finally: smoke.tempfile.mkdtemp, smoke.subprocess.Popen = real, start
        self.assertFalse(pathlib.Path(made[0]).exists(), "임시 폴더가 남았다")
        self.assertTrue(all(a.poll() is not None for a in apps), "켠 앱이 남았다")
        return code, said.getvalue()

    def test_다_되면_통과한다(self):
        code, said = self.run_with("")
        self.assertEqual(code, 0, said)
        self.assertIn("영상을 내보냈습니다 (3.0초", said)

    def test_고장마다_까닭을_말하고_실패한다(self):
        for how, why in (("꺼짐", "앱이 켜지다 꺼졌습니다"), ("키", "키를 받고도 거절했습니다 (401"), ("열림", "키가 없어도"), ("도구", "도구가 빠졌습니다: export"), ("거절", "add_effect: "), ("효과음", "효과음을 만들지 못했습니다: 소리가 없습니다"), ("그림", "장면 그림을 받지 못했습니다"),
                         ("내보내기", "디스크가 가득 찼습니다"), ("길이", "영상 길이가 다릅니다"), ("소리", "내보낸 mp4에 소리가 없습니다"), ("끊김", "중간에 끊겼습니다"), ("바깥", "임시 폴더 밖에 파일을 두었습니다: ")):
            with self.subTest(how):
                code, said = self.run_with(how)
                self.assertEqual(code, 1, said)
                self.assertIn(why, said)
                self.assertIn("흉내 낸 앱의 기록", said)

    def test_대답이_없으면_기다리다_끝낸다(self):
        before, smoke.START = smoke.START, 2
        try: code, said = self.run_with("멈춤")
        finally: smoke.START = before
        self.assertEqual(code, 1)
        self.assertIn("2초를 기다렸지만", said)

    def test_쓰는_중인_포트는_건드리지_않는다(self):
        with smoke.socket.socket() as s:
            s.bind(("127.0.0.1", 0)); s.listen()
            os.environ["DUOCUT_PORT"] = str(s.getsockname()[1])
            try: code, said = self.run_with("")
            finally: del os.environ["DUOCUT_PORT"]
        self.assertEqual(code, 1)
        self.assertIn("다른 프로그램이 쓰고 있습니다", said)

    def test_길이를_읽는다(self):
        self.assertAlmostEqual(smoke.video(mp4(2.5)), 2.5)
        self.assertAlmostEqual(smoke.video(mp4(2.5, long=True)), 2.5)
        for bad in (b"", b"not a video at all", mp4(1)[:-1]):
            with self.assertRaises(smoke.Fail): smoke.video(bad)


if __name__ == "__main__":
    if sys.argv[1:2] == ["app"]: fake_app(sys.argv[2])
    else: unittest.main()
