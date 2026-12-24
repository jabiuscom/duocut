# 개인정보 안내

DuoCut은 회원가입이 없고, 만든 사람에게 아무것도 보내지 않습니다. 편집한 것과 설정은 자기 컴퓨터에만 있습니다. AI를 연결했을 때 무엇이 어디로 가는지는 [README](../README.md)의 표에 있습니다.

## 유튜브를 연결하면

DuoCut은 YouTube API 서비스를 씁니다. 연결하면 [유튜브 서비스 약관](https://www.youtube.com/t/terms)이 적용되고, 구글이 받는 것은 [구글 개인정보처리방침](https://policies.google.com/privacy)을 따릅니다.

- **받는 권한**: 유튜브에 동영상 올리기(`youtube.upload`), 채널 이름 보기(`youtube.readonly`). 영상을 지우거나 고치는 권한은 받지 않습니다.
- **읽는 것**: 연결한 채널의 이름과 번호. 어느 채널에 올라가는지 보여 주는 데만 씁니다.
- **보내는 것**: `올리기`를 눌러 확인했을 때, 고른 영상과 표지, 제목과 설명, 공개 범위 같은 설정. 구글에만 보냅니다.
- **이 컴퓨터에 두는 것**: 채널 이름과 번호, 구글 클라이언트 ID는 저장 폴더의 `youtube.json`에, 로그인 열쇠와 클라이언트 보안 비밀번호는 맥의 키체인이나 윈도우의 자격 증명 관리자에 둡니다. 비밀번호는 앱이 보지 않습니다.
- **AI와 메신저**는 유튜브에 올리거나 이 정보를 볼 수 없습니다.

**끊기**: `설정 > 유튜브 > 연결 끊기`를 누르면 구글에 권한을 거두어 달라고 알리고, 이 컴퓨터의 열쇠와 채널 이름을 바로 지웁니다. [구글 계정의 연결 화면](https://myaccount.google.com/connections)에서도 끊을 수 있습니다. 이미 올린 영상은 유튜브에 그대로 있습니다.

## 인스타그램을 연결하면

- **받는 권한**: 릴스 올리기(`instagram_content_publish`)와, 그에 필요한 계정과 페이지의 이름 보기(`instagram_basic`, `pages_show_list`, `pages_read_engagement`). 메시지와 댓글은 보지 않습니다.
- **보내는 것**: `올리기`를 눌러 확인했을 때, 고른 영상과 설명, 표지로 쓸 시간, 설정. 메타에만 보냅니다. [메타 개인정보처리방침](https://www.facebook.com/privacy/policy/)을 따릅니다.
- **이 컴퓨터에 두는 것**: 계정 이름과 번호, 메타 앱 ID는 저장 폴더의 `instagram.json`에, 열쇠와 앱 시크릿 코드는 맥의 키체인이나 윈도우의 자격 증명 관리자에 둡니다.
- **끊기**: `설정 > 인스타그램 > 연결 끊기`를 누르면 메타에 권한을 거두어 달라고 알리고, 이 컴퓨터에 둔 것을 바로 지웁니다.

틱톡에는 앱이 아무것도 보내지 않습니다.

물어볼 것은 [이슈](https://github.com/jabiuscom/duocut/issues)에 남겨 주세요. 개인적인 내용은 적지 마세요.

## In English

DuoCut has no accounts and sends nothing to its makers. If you connect YouTube, it uses YouTube API Services: it asks only for permission to upload videos and to read your channel's name, sends your video, cover, title, description and settings to Google when you press upload, and keeps the sign-in tokens in your computer's own key store. The AI features cannot upload or see this. *Settings > YouTube > Disconnect* revokes the access and deletes the tokens and channel name at once; you can also do it on [your Google account page](https://myaccount.google.com/connections). Instagram works the same way: your video, description and settings go to Meta only when you press upload, and disconnecting revokes the access and deletes the keys. Nothing is sent to TikTok. The [YouTube Terms of Service](https://www.youtube.com/t/terms) and the [Google Privacy Policy](https://policies.google.com/privacy) apply.
