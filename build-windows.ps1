# 윈도우용 앱을 만든다. 이 폴더에서:
#   powershell -ExecutionPolicy Bypass -File build-windows.ps1
# 결과: build\DuoCut\DuoCut.exe. 이 파일 하나로 돌고, 이 파일만 나눠 줘도 된다. 안에 든 남의 코드의 라이선스 글도 이 안에 들어 있다(설정 > 일반 > 쓰인 공개 소프트웨어).
# 필요한 것: Rust(https://rustup.rs), Visual Studio 빌드 도구의 "C++를 사용한 데스크톱 개발", WebView2(윈도우 11에는 들어 있다)
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { throw "Rust가 없습니다. https://rustup.rs 에서 설치하고 창을 새로 연 뒤 다시 실행해 주세요." }
# 암호화 라이브러리(aws-lc)가 어셈블러(NASM)를 찾는다. 없으면 미리 만들어 둔 것을 쓰게 한다.
if (-not $env:AWS_LC_SYS_PREBUILT_NASM) { $env:AWS_LC_SYS_PREBUILT_NASM = "1" }
$target = (rustc -vV | Select-String '^host: (.+)$').Matches[0].Groups[1].Value
$out = Join-Path $PSScriptRoot "build\DuoCut"
$exe = Join-Path $out "DuoCut.exe"
New-Item -ItemType Directory -Force $out | Out-Null
# 라이선스 글을 먼저 모아 두면 앱을 지을 때 실행 파일 안에 들어간다(app/build.rs).
$env:DUOCUT_NOTICES = Join-Path $out "THIRD-PARTY-NOTICES.txt"
cargo run -q --locked -p duocut-notices -- $target $env:DUOCUT_NOTICES
if ($LASTEXITCODE -ne 0) { throw "라이선스 글을 만들지 못했습니다. 위의 오류를 확인해 주세요. 이 글 없이 앱을 나눠 주면 안 됩니다." }
# 오류 자리를 알리는 글로 소스 경로가 실행 파일에 들어간다. 만든 사람의 이름이 든 홈 폴더 경로를 ~로 바꾼다.
# 따옴표가 세 개인 것은 폴더 이름에 작은따옴표가 든 사람(O'Brien)도 있기 때문이다.
cargo build --release --locked -p duocut --config "target.$target.rustflags=['''--remap-path-prefix=$env:USERPROFILE=~''']"
if ($LASTEXITCODE -ne 0) {
    throw @"
빌드에 실패했습니다. 위의 오류를 확인해 주세요.
  link.exe가 없다고 나오면: Visual Studio 설치 관리자에서 "C++를 사용한 데스크톱 개발"을 설치합니다.
  NASM이나 CMake가 없다고 나오면: winget install NASM.NASM Kitware.CMake
"@
}
$made = Join-Path $(if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "target" }) "release\duocut.exe"
try { Copy-Item $made $exe -Force } catch { throw "앱 파일을 바꾸지 못했습니다. DuoCut이 켜져 있으면 끄고 다시 실행해 주세요. ($_)" }
# 암호화 라이브러리(aws-lc)의 C 코드에는 소스 경로가 그대로 들어가는데, 마이크로소프트 컴파일러에는 이것을 바꾸는 공식 설정이 없다.
# 그래서 만든 파일 안의 홈 폴더 이름을 같은 길이의 ~로 덮는다. C 코드의 글은 UTF-8이 아니라 윈도우의 기본 글자(한국어 윈도우는 CP949)로 적힌다.
$bytes = [Text.Encoding]::GetEncoding(28591)   # 바이트 하나를 글자 하나로 읽고 쓴다
$text = $bytes.GetString([IO.File]::ReadAllBytes($exe))
foreach ($e in [Text.Encoding]::UTF8, [Text.Encoding]::Default) {
    $path = $bytes.GetString($e.GetBytes($env:USERPROFILE))
    $text = $text.Replace($path, "~" * $path.Length)
}
[IO.File]::WriteAllBytes($exe, $bytes.GetBytes($text))
# 파일 하나만 받은 사람의 컴퓨터에서도 돌아야 한다. 따로 깔아야 하는 마이크로소프트의 실행 부품을 찾거나, 라이선스 글이 빠졌으면 멈춘다.
if ($text -match "(VCRUNTIME|MSVCP)\d+(_\d)?\.dll") { throw "이 앱은 다른 컴퓨터에서 $($Matches[0])이 없으면 켜지지 않습니다." }
if (-not $text.Contains($bytes.GetString([IO.File]::ReadAllBytes($env:DUOCUT_NOTICES)))) { throw "실행 파일 안에 라이선스 글이 들어가지 않았습니다." }
Write-Host "완성: $exe"
