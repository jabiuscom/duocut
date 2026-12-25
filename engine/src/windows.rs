//! 윈도우 엔진. 영상을 읽고 쓰는 일은 윈도우에 들어 있는 Media Foundation으로, 합성은 공통 코드(soft)로 한다.
//!
//! - 읽기: Source Reader. 그래픽 카드가 있으면 그것으로 풀고(DXVA) 크기도 줄여 받는다. 안 되면 CPU로 푼다.
//! - 쓰기: Sink Writer로 H.264 + AAC(mp4).
//! - 목소리: 윈도우에 들어 있는 음성 합성(WinRT).
//! - 없는 것: 얼굴 배경 지우기(모델이 있어야 한다). 받아쓰기는 윈도우에 그런 기능이 없어, 말소리만 뽑아 바깥 서비스에 맡긴다.
//!
//! 깃허브의 윈도우 컴퓨터(그래픽 카드 없음)에서 시험한다. 그래픽 카드로 풀고 압축하는 길은 아직 해 보지 못했다.
use crate::{soft::{boxes::{self, boxed}, image::{shrink, square, Img}, media::{Audio, Media, Sink, Video}, mix::pcm, pick::{Picker, Reel}, run, small, stage::SoftStage}, *};
use ::windows::{core::*, Win32::{Foundation::{E_FAIL, HMODULE}, Graphics::{Direct3D::D3D_DRIVER_TYPE_HARDWARE, Direct3D11::*}, Media::MediaFoundation::*, System::Com::{StructuredStorage::{CreateStreamOnHGlobal, PROPVARIANT}, *}}};
use std::{path::PathBuf, ptr::null_mut, sync::{Arc, Mutex, OnceLock}};

fn why(e: Error) -> String {
    // 윈도우에 그 영상을 푸는 기능이 없을 때는, 무엇을 하면 되는지 알려 준다.
    if e.code() == MF_E_TOPO_CODEC_NOT_FOUND {
        "이 영상의 압축 방식을 푸는 기능이 윈도우에 없습니다. 아이폰으로 찍은 영상(HEVC)이면 Microsoft Store에서 \"HEVC 비디오 확장\"을, AV1 영상이면 \"AV1 비디오 확장\"을 설치한 뒤 다시 해 보세요.".into()
    } else if e.code() == MF_E_UNSUPPORTED_BYTESTREAM_TYPE {
        "윈도우가 읽지 못하는 파일 형식입니다. mp4나 mov로 바꿔서 넣어 주세요.".into()
    } else { format!("영상을 읽지 못했습니다: {e}") }
}
const WROTE: &str = "영상을 쓰지 못했습니다";
fn wrote(e: Error) -> String { format!("{WROTE}: {e}") }
fn bad() -> Error { Error::from(E_FAIL) }

/// Media Foundation을 켠다. 프로그램에서 한 번이면 된다.
/// 줄기마다 COM을 따로 켜지는 않는다. 남의 줄기의 COM 방식을 정해 버리면, 그 줄기에서 다른 기능(휴지통으로 보내기 등)이 COM을 켜지 못한다.
/// 대신 "여럿이 함께 쓰는 방"을 프로그램이 끝날 때까지 열어 둔다. COM을 켜지 않은 줄기는 그 방에 든 것으로 친다.
fn start() -> Result<()> {
    static ON: OnceLock<Result<()>> = OnceLock::new();
    ON.get_or_init(|| unsafe { let _ = CoIncrementMTAUsage(); MFStartup(MF_VERSION, MFSTARTUP_LITE) }).clone()
}

struct Gpu(IMFDXGIDeviceManager);
// Media Foundation의 장치 관리자는 여러 줄기에서 함께 쓰게 만들어져 있다.
unsafe impl Send for Gpu {}
unsafe impl Sync for Gpu {}
/// 그래픽 카드로 영상을 풀 때 쓰는 장치. 만들지 못했거나 DUOCUT_CPU_DECODE가 켜져 있으면 CPU로 푼다.
fn gpu() -> Option<&'static IMFDXGIDeviceManager> {
    static G: OnceLock<Option<Gpu>> = OnceLock::new();
    G.get_or_init(|| {
        if std::env::var_os("DUOCUT_CPU_DECODE").is_some() || start().is_err() { return None; }
        unsafe {
            let mut dev: Option<ID3D11Device> = None;
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, None).ok()?;
            let dev = dev?;
            let _ = dev.cast::<ID3D11Multithread>().ok()?.SetMultithreadProtected(true);
            let (mut token, mut m) = (0u32, None);
            MFCreateDXGIDeviceManager(&mut token, &mut m).ok()?;
            let m: IMFDXGIDeviceManager = m?;
            m.ResetDevice(&dev, token).ok()?;
            Some(Gpu(m))
        }
    }).as_ref().map(|g| &g.0)
}

/// 파일을 연다. video가 Some이면 영상용(색·크기 바꾸기를 켠다)이고, 그 값이 true면 그래픽 카드로 푼다.
fn reader(path: &str, video: Option<bool>) -> Result<IMFSourceReader> {
    start()?;
    unsafe {
        let mut a = None;
        MFCreateAttributes(&mut a, 2)?;
        let a: IMFAttributes = a.ok_or_else(bad)?;
        if let Some(on) = video {
            a.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
            if let Some(g) = gpu().filter(|_| on) { a.SetUnknown(&MF_SOURCE_READER_D3D_MANAGER, g)?; }
        }
        MFCreateSourceReaderFromURL(&HSTRING::from(path), &a)
    }
}
/// 스트림 번호들: (영상, 소리). 파일에 적힌 차례로 놓는다. 앱은 소리 트랙을 "몇 번째"로 고르고, 그 차례가 맥과 같아야 한다(1번은 마이크, 2번은 컴퓨터 소리).
/// 윈도우는 mp4와 mov의 트랙을 거꾸로 늘어놓는다(재어 봤다). mkv는 적힌 차례 그대로다.
unsafe fn streams(r: &IMFSourceReader, path: &str) -> (Vec<u32>, Vec<u32>) {
    let (mut v, mut a) = (vec![], vec![]);
    for i in 0..64 {
        let Ok(t) = (unsafe { r.GetNativeMediaType(i, 0) }) else { break };
        match unsafe { t.GetMajorType() } { Ok(k) if k == MFMediaType_Video => v.push(i), Ok(k) if k == MFMediaType_Audio => a.push(i), _ => {} }
    }
    if boxed(path) { v.reverse(); a.reverse(); }
    (v, a)
}
/// 옛 윈도우(윈도우 10, 서버 2022)는 mp4와 mov에 적힌 "앞에서 건너뛸 시간"을 빼지 않고 더한다. 그대로 두면 OBS나 휴대폰으로 찍은 영상의 화면이 0.13초쯤 늦고 소리도 조금 늦다.
/// 앞의 0.128초를 건너뛰라고 적힌 아주 작은 소리 파일(edit.m4a)을 읽어 보면, 지금의 윈도우가 그러는지 알 수 있다.
fn backward() -> bool {
    static B: OnceLock<bool> = OnceLock::new();
    *B.get_or_init(|| unsafe { first_of(include_bytes!("edit.m4a")) }.is_ok_and(|t| t > 0.064))
}
/// 소리 파일의 첫 묶음이 몇 초에 시작한다고 하는지. 파일을 메모리에서 읽고, 풀지는 않는다.
unsafe fn first_of(bytes: &[u8]) -> Result<f64> { unsafe {
    start()?;
    let s = CreateStreamOnHGlobal(Default::default(), true)?;
    s.Write(bytes.as_ptr() as _, bytes.len() as u32, None).ok()?;
    s.Seek(0, STREAM_SEEK_SET, None)?;
    let b = MFCreateMFByteStreamOnStream(&s)?;
    b.cast::<IMFAttributes>()?.SetString(&MF_BYTESTREAM_CONTENT_TYPE, w!("audio/mp4"))?;
    let (mut flags, mut ts, mut sample) = (0u32, 0i64, None);
    MFCreateSourceReaderFromByteStream(&b, None)?.ReadSample(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32, 0, None, Some(&mut flags), Some(&mut ts), Some(&mut sample))?;
    sample.map(|_| ts as f64 / 1e7).ok_or_else(bad)
} }
/// index번째 영상(또는 소리) 트랙의 시간을 윈도우가 진짜보다 얼마나 늦게 알려 주는지(초). 비워 두었다가 시작하는 트랙이면 옛 윈도우도 제대로 읽는다(재어 봤다).
fn late(path: &str, index: usize, sound: bool) -> f64 {
    if !backward() { return 0.0; }
    let (v, a) = boxes::edits(path);
    (if sound { a } else { v }).get(index).map_or(0.0, |e| if e.wait > 0.0 { 0.0 } else { 2.0 * e.skip })
}
fn pack(a: usize, b: usize) -> u64 { (a as u64) << 32 | b as u64 }
unsafe fn size(t: &IMFMediaType) -> (usize, usize) { let s = unsafe { t.GetUINT64(&MF_MT_FRAME_SIZE) }.unwrap_or(0); ((s >> 32) as usize, (s & 0xFFFF_FFFF) as usize) }
/// 보여 줄 부분(왼쪽, 위, 너비, 높이). 압축 때문에 16의 배수로 늘어난 가장자리를 잘라 낸다.
unsafe fn aperture(t: &IMFMediaType, w: usize, h: usize) -> (usize, usize, usize, usize) {
    let mut b = [0u8; 16];
    if unsafe { t.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, &mut b, None) }.is_ok() {
        let (x, y) = (i16::from_le_bytes([b[2], b[3]]).max(0) as usize, i16::from_le_bytes([b[6], b[7]]).max(0) as usize);
        let (cw, ch) = (i32::from_le_bytes([b[8], b[9], b[10], b[11]]).max(0) as usize, i32::from_le_bytes([b[12], b[13], b[14], b[15]]).max(0) as usize);
        if cw > 0 && ch > 0 && x + cw <= w && y + ch <= h { return (x, y, cw, ch); }
    }
    (0, 0, w, h)
}

/// 파일의 길이(초). 모르면 0. 조각으로 저장된 파일은 윈도우가 0이라고 하므로 직접 센다.
unsafe fn length(r: &IMFSourceReader, path: &str) -> f64 {
    let n = unsafe { r.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION) }.ok().and_then(|v| u64::try_from(&v).ok()).unwrap_or(0) as f64 / 1e7;
    if n > 0.0 { n } else { boxes::length(path).unwrap_or(0.0) }
}
/// 바로 세우려면 시계 방향으로 90도씩 몇 번 돌려야 하는지. 휴대폰으로 세워 찍은 영상은 누운 채로 저장되고, 얼마나 누웠는지만 적혀 있다.
unsafe fn turned(t: &IMFMediaType) -> u32 { unsafe { t.GetUINT32(&MF_MT_VIDEO_ROTATION) }.unwrap_or(0) / 90 % 4 }
/// 점 하나의 가로:세로(위 32비트가 가로). 적혀 있지 않으면 0.
unsafe fn ratio(t: &IMFMediaType) -> u64 { unsafe { t.GetUINT64(&MF_MT_PIXEL_ASPECT_RATIO) }.unwrap_or(0) }

fn info(path: &str) -> Result<Probe> {
    unsafe {
        let r = reader(path, None)?;
        let (v, a) = streams(&r, path);
        let (mut w, mut h) = (0, 0);
        if let Some(t) = v.first().and_then(|s| r.GetNativeMediaType(*s, 0).ok()) {
            let (fw, fh) = size(&t);
            (_, _, w, h) = aperture(&t, fw, fh);
            w = square(w, ratio(&t));
            if turned(&t) % 2 == 1 { (w, h) = (h, w); }
        }
        Ok(Probe { duration: length(&r, path), width: w as f64, height: h as f64, audio: a.len() })
    }
}

/// 잠근 버퍼에서 그림을 읽는다. top은 맨 윗줄, pitch는 줄 간격(음수면 메모리에 거꾸로 쌓여 있다). bounds가 있으면 그 안인지 먼저 본다.
unsafe fn rows(top: *const u8, pitch: i32, bounds: Option<(*const u8, usize)>, crop: (usize, usize, usize, usize), k: usize) -> Option<Img> {
    let (x0, y0, w, h) = crop;
    let stride = pitch.unsigned_abs() as usize;
    if top.is_null() || w == 0 || h == 0 || stride < (x0 + w) * 4 { return None; }
    // 메모리에서 가장 앞에 있는 줄: 위에서 아래로 쌓였으면 첫 줄, 거꾸로면 마지막 줄이다.
    let first = if pitch >= 0 { top.wrapping_add(y0 * stride + x0 * 4) } else { top.wrapping_sub((y0 + h - 1) * stride).wrapping_add(x0 * 4) };
    let len = stride * (h - 1) + w * 4;
    if let Some((start, n)) = bounds { if (first as usize) < start as usize || first as usize + len > start as usize + n { return None; } }
    Img::from_bgra_shrunk(unsafe { std::slice::from_raw_parts(first, len) }, w, h, stride, pitch < 0, k)
}

#[derive(Clone, Copy, Default)]
struct Shape { h: usize, stride: i32, crop: (usize, usize, usize, usize) }

/// 풀어 놓은 프레임 하나: 그림이 든 샘플과, 그때 받던 모양.
struct Shot { sample: IMFSample, shape: Shape }

/// 영상 파일을 차례로 푸는 곳. 어느 프레임을 보여 줄지는 공통 코드(Picker)가 고른다.
struct Deck {
    r: IMFSourceReader, s: u32, native: (usize, usize), rate: f64, length: f64,
    /// 윈도우가 알려 주는 시간이 진짜보다 이만큼 늦다(초)
    late: f64,
    /// 앞을 잘라 낸 영상의 첫 장면들의 진짜 시간과, 그다음 키프레임의 시간. 새 윈도우는 잘라 낸 장면의 시간을 모두 0초쯤으로 적어서 어느 것이 첫 장면인지 알 수 없다.
    head: Option<(Vec<f64>, f64)>,
    /// 옮긴 뒤로 푼 장면의 수
    count: usize,
    /// 바로 세우려면 시계 방향으로 90도씩 몇 번 돌려야 하는지
    turn: u32,
    /// 점 하나의 가로:세로(위 32비트가 가로)
    ratio: u64,
    shape: Shape,
    /// 원래 크기를 몇으로 나눠 받고 있는지. 0이면 아직 정하지 않았다
    div: usize,
}

impl Deck {
    /// 받을 모양을 정한다. 원래 크기를 div로 나눈 크기를 청하고(그러면 윈도우가 줄여서 준다), 받아 주지 않으면 원래 크기로 받는다.
    unsafe fn set(&mut self, div: usize) -> Result<()> { unsafe {
        let make = |small: Option<(usize, usize)>, whole: bool| -> Result<()> {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            if let Some((w, h)) = small { t.SetUINT64(&MF_MT_FRAME_SIZE, pack(w, h))?; }
            // 한 줄씩 건너 찍은(인터레이스) 영상은 온전한 한 장으로 만들어 달라고 한다.
            if whole { t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?; }
            // 점이 정사각형이 아닌 영상은 파일에 든 모양대로 받아 직접 펼친다. 적지 않으면 윈도우가 비율을 맞추느라 가장자리에 검은 띠를 넣을 수 있다.
            if whole && square(self.native.0, self.ratio) != self.native.0 { t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, self.ratio)?; }
            self.r.SetCurrentMediaType(self.s, None, &t)
        };
        let (w, h) = self.native;
        // 나누어떨어질 때만 줄여 달라고 한다(아니면 비율이 달라져 가장자리에 검은 줄이 생길 수 있다).
        // 누워 저장된 영상은 줄이지 않을 때도 크기를 적어 준다. 적지 않으면 윈도우가 "세운 크기"로 정해 버릴 수 있다.
        // 한 번 줄여 받은 뒤에도 적어 준다. 적지 않으면 줄인 크기가 그대로 남는다.
        let small = if div > 1 && w % (div * 2) == 0 && h % (div * 2) == 0 { Some((w / div, h / div)) } else if self.turn != 0 || self.div != 0 { Some((w, h)) } else { None };
        // 바라는 것이 많은 쪽부터 청해 보고, 받아 주지 않으면 하나씩 덜어 낸다.
        let mut tries = vec![(None, true), (None, false)];
        if small.is_some() { tries.splice(0..0, [(small, true), (small, false)]); }
        let mut done = Err(bad());
        for (size, whole) in tries { done = make(size, whole); if done.is_ok() { break; } }
        done?;
        self.tame();
        self.div = div.max(1);
        self.shape = self.read_shape()?;
        Ok(())
    } }
    /// 윈도우가 알아서 하는 일 둘을 막는다.
    /// - 장면 수 맞추기: 윈도우는 mkv의 초당 장면 수를 절반으로 잘못 읽고, 거기에 맞추느라 장면을 하나 걸러 하나씩 버린다.
    /// - 누워 저장된 영상 세우기: 가장자리에 검은 띠가 생긴다. 세우지 말라고 하고 직접 돌린다.
    unsafe fn tame(&self) { unsafe {
        let Ok(x) = self.r.cast::<IMFSourceReaderEx>() else { return };
        for i in 0..16 {
            let mut t = None;
            if x.GetTransformForStream(self.s, i, None, &mut t).is_err() { break; }
            let Some((t, c)) = t.and_then(|t| Some((t.clone(), t.cast::<IMFVideoProcessorControl>().ok()?))) else { continue };
            if let Ok(a) = t.GetAttributes() { let _ = a.SetUINT32(&MF_XVP_DISABLE_FRC, 1); }
            if self.turn != 0 { let _ = c.SetRotation(ROTATION_NONE); }
        }
    } }
    unsafe fn read_shape(&self) -> Result<Shape> { unsafe {
        let t = self.r.GetCurrentMediaType(self.s)?;
        let (w, h) = size(&t);
        if w == 0 || h == 0 { return Err(bad()); }
        // 줄 간격이 적혀 있지 않으면 계산한다. 음수면 아래에서 위로 쌓인 그림이다.
        let stride = match t.GetUINT32(&MF_MT_DEFAULT_STRIDE) { Ok(v) => v as i32, Err(_) => MFGetStrideForBitmapInfoHeader(MFVideoFormat_RGB32.data1, w as u32).unwrap_or(w as i32 * 4) };
        Ok(Shape { h, stride, crop: aperture(&t, w, h) })
    } }
    /// 다음 프레임과 그 시작 시간. 파일이 끝났으면 None.
    unsafe fn read(&mut self) -> Result<Option<(f64, Shot)>> { unsafe {
        for _ in 0..100_000 {
            let (mut flags, mut ts, mut sample) = (0u32, 0i64, None);
            self.r.ReadSample(self.s, 0, None, Some(&mut flags), Some(&mut ts), Some(&mut sample))?;
            if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 { return Err(bad()); }
            if flags & (MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 | MF_SOURCE_READERF_NATIVEMEDIATYPECHANGED.0) as u32 != 0 { self.shape = self.read_shape()?; }
            if let Some(sample) = sample {
                let time = self.head.as_ref().and_then(|h| h.0.get(self.count).copied()).unwrap_or(ts as f64 / 1e7 - self.late);
                self.count = self.count.saturating_add(1);
                return Ok(Some((time, Shot { sample, shape: self.shape })));
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 { return Ok(None); }
        }
        Err(bad())
    } }
    /// 풀어 놓은 프레임을 그림으로 바꾼다. 점을 k개씩 묶어 줄이고, 점이 정사각형이 아니면 옆으로 펼치고, 누워 저장된 영상이면 바로 세운다.
    unsafe fn picture(&self, shot: &Shot, k: usize) -> Result<Img> { unsafe {
        let buf = shot.sample.ConvertToContiguousBuffer()?;
        let crop = shot.shape.crop;
        let (mut top, mut pitch) = (null_mut::<u8>(), 0i32);
        // 줄 단위로 잠그면 첫 줄과 줄 간격을 정확히 알 수 있다(그래픽 카드에 있는 그림도 이때 메모리로 온다).
        let img = if let Ok(b) = buf.cast::<IMF2DBuffer2>() {
            let (mut start, mut len) = (null_mut::<u8>(), 0u32);
            b.Lock2DSize(MF2DBuffer_LockFlags_Read, &mut top, &mut pitch, &mut start, &mut len)?;
            let img = rows(top, pitch, Some((start, len as usize)), crop, k);
            b.Unlock2D()?;
            img
        } else if let Ok(b) = buf.cast::<IMF2DBuffer>() {
            b.Lock2D(&mut top, &mut pitch)?;
            let img = rows(top, pitch, None, crop, k);
            b.Unlock2D()?;
            img
        } else {
            // 한 덩어리로 잠그면 메모리의 첫 줄부터 온다. 거꾸로 쌓였으면 맨 윗줄은 마지막 줄이다.
            let mut len = 0u32;
            buf.Lock(&mut top, None, Some(&mut len))?;
            let stride = shot.shape.stride;
            let first = if stride >= 0 { top } else { top.wrapping_add(stride.unsigned_abs() as usize * (shot.shape.h - 1)) };
            let img = rows(first, stride, Some((top, len as usize)), crop, k);
            buf.Unlock()?;
            img
        };
        let mut img = img.ok_or_else(bad)?;
        let w = square(img.w, self.ratio);
        if w != img.w { img = img.scaled(w, img.h); }
        Ok(if self.turn == 0 { img } else { img.turn(self.turn) })
    } }
}
impl Reel for Deck {
    type Frame = Shot;
    type Error = Error;
    /// 옮기면 그 앞의 키프레임부터 다시 풀린다. 끝을 넘겨 찾으면 끝의 조금 앞으로 간다. 거기부터 풀어 나가면 마지막 프레임이 나온다.
    fn jump(&mut self, time: f64) -> bool {
        let to = time + self.late;
        let to = if self.length > 0.0 { to.min(self.length - 1.0 / self.rate) } else { to }.max(0.0);
        self.count = if self.head.as_ref().is_some_and(|h| to + 1e-4 < h.1) { 0 } else { usize::MAX };
        unsafe { self.r.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from((to * 1e7) as i64)) }.is_ok()
    }
    fn next(&mut self) -> Result<Option<(f64, Shot)>> { unsafe { self.read() } }
}

struct MfVideo {
    deck: Deck, pick: Picker<Shot>,
    /// 마지막으로 내준 그림: (프레임 번호, 점을 몇 개씩 묶었는지, 그림)
    cur: Option<(u64, usize, Arc<Img>)>,
    path: String,
    /// 그래픽 카드로 풀고 있다
    card: bool,
}
// Source Reader는 한 번에 한 줄기에서만 부르면 줄기를 옮겨 써도 된다(&mut self로만 쓴다).
unsafe impl Send for MfVideo {}

impl MfVideo {
    unsafe fn open(path: &str, card: bool) -> Result<MfVideo> { unsafe {
        let card = card && gpu().is_some();
        let r = reader(path, Some(card))?;
        let s = *streams(&r, path).0.first().ok_or_else(bad)?;
        r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        r.SetStreamSelection(s, true)?;
        let t = r.GetNativeMediaType(s, 0)?;
        let fr = t.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or(0);
        let rate = if fr & 0xFFFF_FFFF != 0 { (fr >> 32) as f64 / (fr & 0xFFFF_FFFF) as f64 } else { 0.0 };
        let deck = Deck { s, native: size(&t), rate: if rate > 1.0 { rate } else { 30.0 }, length: length(&r, path), late: late(path, 0, false), head: if backward() { None } else { boxes::head(path, 0) }, count: 0, turn: turned(&t), ratio: ratio(&t), shape: Shape::default(), div: 0, r };
        Ok(MfVideo { deck, pick: Picker::default(), cur: None, path: path.to_string(), card })
    } }
    /// time에 보이는 프레임(rough면 그 앞의 키프레임)과 그 프레임의 시간.
    unsafe fn get(&mut self, time: f64, max: (usize, usize), rough: bool) -> Result<(Arc<Img>, f64)> { unsafe {
        let d = &mut self.deck;
        // 누워 저장된 영상은 원하는 크기도 눕혀서 견준다.
        let want = if d.turn % 2 == 1 { (max.1, max.0) } else { max };
        // 더 큰 그림이 필요해질 때만 받을 크기를 다시 정한다. 윈도우에는 4분의 1까지만 줄여 달라고 하고, 그보다 작게는 직접 줄인다.
        let div = shrink(square(d.native.0, d.ratio), d.native.1, want).min(4);
        if d.div == 0 || div < d.div { d.set(div)?; self.pick = Picker::default(); self.cur = None; }
        let shown = if rough { self.pick.near(d, time.max(0.0))? } else { self.pick.at(d, time.max(0.0))? }.ok_or_else(bad)?;
        let (serial, start) = (shown.serial, shown.start);
        let k = shrink(square(shown.frame.shape.crop.2, d.ratio), shown.frame.shape.crop.3, want);
        // 같은 프레임을 충분한 크기로 이미 바꿔 두었으면 그것을 준다.
        if let Some((s, had, img)) = &self.cur { if *s == serial && *had <= k { return Ok((img.clone(), start)); } }
        let img = Arc::new(d.picture(shown.frame, k)?);
        self.cur = Some((serial, k, img.clone()));
        Ok((img, start))
    } }
    /// 그래픽 카드로 풀다가 실패하면(그 카드가 못 푸는 영상이거나 드라이버가 다시 시작됐다) CPU로 바꿔 한 번 더 해 본다.
    fn safe(&mut self, time: f64, max: (usize, usize), rough: bool) -> Res<(Arc<Img>, f64)> {
        let first = unsafe { self.get(time, max, rough) };
        if first.is_ok() || !self.card { return first.map_err(why); }
        *self = unsafe { MfVideo::open(&self.path.clone(), false) }.map_err(why)?;
        unsafe { self.get(time, max, rough) }.map_err(why)
    }
}
impl Video for MfVideo {
    fn frame(&mut self, time: f64, max: (usize, usize)) -> Res<Arc<Img>> { self.safe(time, max, false).map(|x| x.0) }
    fn near(&mut self, time: f64, max: (usize, usize)) -> Res<(Arc<Img>, f64)> { self.safe(time, max, true) }
}

struct MfAudio { r: IMFSourceReader, s: u32, rate: f64, ch: usize, bits: usize, float: bool,
    /// 윈도우가 알려 주는 시간이 진짜보다 이만큼 늦다(초)
    late: f64 }
unsafe impl Send for MfAudio {}
impl MfAudio {
    unsafe fn open(path: &str, index: usize) -> Result<MfAudio> { unsafe {
        let r = reader(path, None)?;
        let s = *streams(&r, path).1.get(index).ok_or_else(bad)?;
        r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        r.SetStreamSelection(s, true)?;
        // 풀린 소리로 받는다. 표본 수와 채널은 파일 그대로 두고, 맞추는 일은 공통 코드가 한다.
        let mut ok = false;
        for sub in [MFAudioFormat_Float, MFAudioFormat_PCM] {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            t.SetGUID(&MF_MT_SUBTYPE, &sub)?;
            if r.SetCurrentMediaType(s, None, &t).is_ok() { ok = true; break; }
        }
        if !ok { return Err(bad()); }
        let mut a = MfAudio { r, s, rate: 48000.0, ch: 2, bits: 16, float: false, late: late(path, index, true) };
        a.format()?;
        // 풀기 시작해야 진짜 모양이 나오는 소리가 있다(HE-AAC는 파일에 적힌 것의 두 배 빠르기로 풀린다).
        // 한 덩어리 풀어 모양을 확인하고 처음으로 돌아간다. 읽는 쪽은 열 때 알려 준 모양을 끝까지 믿기 때문이다.
        if a.read().is_ok() { let _ = a.r.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from(0i64)); }
        Ok(a)
    } }
    unsafe fn format(&mut self) -> Result<()> { unsafe {
        let t = self.r.GetCurrentMediaType(self.s)?;
        self.float = t.GetGUID(&MF_MT_SUBTYPE)? == MFAudioFormat_Float;
        self.rate = t.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)? as f64;
        self.ch = (t.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)? as usize).max(1);
        self.bits = t.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE).unwrap_or(if self.float { 32 } else { 16 }) as usize;
        Ok(())
    } }
    unsafe fn read(&mut self) -> Result<Option<(f64, Vec<f32>)>> { unsafe {
        for _ in 0..100_000 {
            let (mut flags, mut ts, mut sample) = (0u32, 0i64, None);
            self.r.ReadSample(self.s, 0, None, Some(&mut flags), Some(&mut ts), Some(&mut sample))?;
            if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 { return Err(bad()); }
            if flags & (MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 | MF_SOURCE_READERF_NATIVEMEDIATYPECHANGED.0) as u32 != 0 { self.format()?; }
            if let Some(x) = sample {
                let b = x.ConvertToContiguousBuffer()?;
                let (mut p, mut n) = (null_mut(), 0u32);
                b.Lock(&mut p, None, Some(&mut n))?;
                let mut out = pcm(std::slice::from_raw_parts(p, n as usize), self.bits, self.float, self.ch);
                b.Unlock()?;
                // 0초보다 앞의 소리는 건너뛰라고 적힌 것이다. 새 윈도우는 알아서 버린다.
                let (time, ch) = (ts as f64 / 1e7 - self.late, self.ch.min(2));
                let skip = ((-time * self.rate).round().max(0.0) as usize * ch).min(out.len());
                if skip > 0 { out.drain(..skip); if out.is_empty() { continue; } }
                return Ok(Some((time + (skip / ch) as f64 / self.rate, out)));
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 { return Ok(None); }
        }
        Err(bad())
    } }
}
impl Audio for MfAudio {
    fn rate(&self) -> f64 { self.rate }
    fn channels(&self) -> usize { self.ch.min(2) }
    fn seek(&mut self, time: f64) -> Res<()> {
        let go = |t: f64| unsafe { self.r.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from((t.max(0.0) * 1e7) as i64)) };
        // 고친 자리가 파일의 끝을 넘으면 옮기지 못한다. 그때는 조금 더 앞으로 간다(앞에서부터 읽는 것은 괜찮다).
        go(time + self.late).or_else(|_| go(time)).map_err(why)
    }
    fn next(&mut self) -> Res<Option<(f64, Vec<f32>)>> { unsafe { self.read() }.map_err(why) }
}

/// Media Foundation으로 읽는 곳.
pub struct Mf;
impl Media for Mf {
    fn probe(&self, path: &str) -> Res<Probe> { info(path).map_err(why) }
    /// 그래픽 카드로 풀기 시작하고, 풀다가 안 되면 그때 CPU로 바꾼다(MfVideo::safe).
    fn video(&self, path: &str) -> Res<Box<dyn Video>> { unsafe { MfVideo::open(path, true) }.map(|v| Box::new(v) as Box<dyn Video>).map_err(why) }
    fn audio(&self, path: &str, index: usize) -> Res<Box<dyn Audio>> { unsafe { MfAudio::open(path, index) }.map(|a| Box::new(a) as Box<dyn Audio>).map_err(why) }
}
fn media() -> Arc<dyn Media> { Arc::new(Mf) }

/// H.264 + AAC로 mp4를 쓴다. 장면은 30장/초, 소리는 48kHz 두 채널.
struct MfSink { w: IMFSinkWriter, video: u32, audio: u32, size: (usize, usize), frames: i64, heard: i64 }
impl MfSink {
    /// rate: 영상과 소리에 쓸 양(초당 비트). None이면 화질을 먼저 챙긴다.
    /// hard면 그래픽 카드의 압축기가 있을 때 그것을 쓴다. 아니면 윈도우에 들어 있는 압축기(CPU)를 쓴다.
    unsafe fn open(path: &str, size: (usize, usize), rate: Option<(u32, u32)>, hard: bool) -> Result<MfSink> { unsafe {
        start()?;
        let mut a = None;
        MFCreateAttributes(&mut a, 1)?;
        let a: IMFAttributes = a.ok_or_else(bad)?;
        if hard { a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?; }
        let w = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, &a)?;
        let kind = |major: &GUID, sub: &GUID| -> Result<IMFMediaType> { let t = MFCreateMediaType()?; t.SetGUID(&MF_MT_MAJOR_TYPE, major)?; t.SetGUID(&MF_MT_SUBTYPE, sub)?; Ok(t) };
        let picture = |t: &IMFMediaType| -> Result<()> {
            t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            t.SetUINT64(&MF_MT_FRAME_SIZE, pack(size.0, size.1))?;
            t.SetUINT64(&MF_MT_FRAME_RATE, pack(30, 1))?;
            t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1))?;
            // 색은 HD 표준(BT.709, 16~235)이라고 적어 둔다. 장면을 그 표준으로 바꿔 넣기 때문이다.
            let _ = t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32);
            let _ = t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32);
            let _ = t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32);
            let _ = t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32);
            Ok(())
        };
        let out = kind(&MFMediaType_Video, &MFVideoFormat_H264)?;
        picture(&out)?;
        // 화면 녹화의 글자가 뭉개지지 않을 만큼: 1080p에 12Mbps쯤, 크기에 비례.
        let (v, a) = rate.unwrap_or((((size.0 * size.1) as f64 * 30.0 * 0.2).clamp(2e6, 60e6) as u32, 192_000));
        out.SetUINT32(&MF_MT_AVG_BITRATE, v)?;
        let _ = out.SetUINT32(&MF_MT_MPEG2_PROFILE, 100);   // High
        let video = w.AddStream(&out)?;
        let inp = kind(&MFMediaType_Video, &MFVideoFormat_NV12)?;
        picture(&inp)?;
        inp.SetUINT32(&MF_MT_DEFAULT_STRIDE, size.0 as u32)?;
        // 장면의 순서를 바꿔 담지 않게 한다(B 프레임). 바꿔 담으면 윈도우는 첫 장면을 한 장 늦게 적고, 그러면 화면이 소리보다 늦다.
        let mut p = None;
        MFCreateAttributes(&mut p, 1)?;
        let p: IMFAttributes = p.ok_or_else(bad)?;
        p.SetUINT32(&CODECAPI_AVEncMPVDefaultBPictureCount, 0)?;
        w.SetInputMediaType(video, &inp, &p).or_else(|_| w.SetInputMediaType(video, &inp, None))?;
        let sound = |t: &IMFMediaType, bytes: u32| -> Result<()> {
            t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 48000)?;
            t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
            t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, bytes)
        };
        let out = kind(&MFMediaType_Audio, &MFAudioFormat_AAC)?;
        sound(&out, a / 8)?;   // 윈도우의 AAC 압축기는 96, 128, 160, 192kbps만 받는다
        let audio = w.AddStream(&out)?;
        let inp = kind(&MFMediaType_Audio, &MFAudioFormat_PCM)?;
        sound(&inp, 48000 * 4)?;
        inp.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
        inp.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
        w.SetInputMediaType(audio, &inp, None)?;
        w.BeginWriting()?;
        Ok(MfSink { w, video, audio, size, frames: 0, heard: 0 })
    } }
    unsafe fn put(&self, stream: u32, data: &[u8], time: i64, duration: i64) -> Result<()> { unsafe {
        let b = MFCreateMemoryBuffer(data.len() as u32)?;
        let mut p = null_mut();
        b.Lock(&mut p, None, None)?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
        b.Unlock()?;
        b.SetCurrentLength(data.len() as u32)?;
        let s = MFCreateSample()?;
        s.AddBuffer(&b)?;
        s.SetSampleTime(time)?;
        s.SetSampleDuration(duration)?;
        self.w.WriteSample(stream, &s)
    } }
}
impl Sink for MfSink {
    fn video(&mut self, f: &Img) -> Res<()> {
        if (f.w, f.h) != self.size { return Err("장면 크기가 맞지 않습니다".into()); }
        let at = |n: i64| n * 10_000_000 / 30;
        unsafe { self.put(self.video, &f.nv12(), at(self.frames), at(self.frames + 1) - at(self.frames)) }.map_err(wrote)?;
        self.frames += 1;
        Ok(())
    }
    fn audio(&mut self, x: &[f32]) -> Res<()> {
        let bytes: Vec<u8> = x.iter().flat_map(|v| ((v.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes()).collect();
        let (n, at) = ((x.len() / 2) as i64, |n: i64| n * 10_000_000 / 48000);
        unsafe { self.put(self.audio, &bytes, at(self.heard), at(self.heard + n) - at(self.heard)) }.map_err(wrote)?;
        self.heard += n;
        Ok(())
    }
    fn finish(self: Box<Self>) -> Res<()> { unsafe { self.w.Finalize() }.map_err(wrote) }
}

/// 윈도우의 음성 합성을 부른다. 화면 줄기는 COM을 다른 방식으로 켜 두므로, 기다려야 하는 호출은 새 줄기에서 한다.
fn speech<T: Send>(f: impl FnOnce() -> Result<T> + Send) -> Res<T> {
    std::thread::scope(|s| s.spawn(|| { start()?; f() }).join()).map_err(|_| "목소리 기능이 멈췄습니다".to_string())?.map_err(|e| format!("목소리를 만들지 못했습니다: {e}"))
}
fn reads(v: &::windows::Media::SpeechSynthesis::VoiceInformation, l: &str) -> bool { v.Language().is_ok_and(|x| x.to_string().to_lowercase().starts_with(l)) }
/// 쓸 수 있는 목소리의 말. 앞에 있는 것부터 고른다.
fn tongues() -> &'static [&'static str] { if crate::ENGLISH.load(std::sync::atomic::Ordering::Relaxed) { &["en", "ko"] } else { &["ko"] } }

/// 앱이 정해 준 자료 폴더. 정해 주지 않았으면 %APPDATA%\DuoCutRust.
static HOME: Mutex<Option<PathBuf>> = Mutex::new(None);
fn folder() -> PathBuf {
    let home = HOME.lock().unwrap_or_else(|e| e.into_inner()).clone();
    home.unwrap_or_else(|| std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("DuoCutRust")).join("blank")
}

/// 그래픽 카드의 압축기로 먼저 해 보고, 쓰다가 실패하면(드라이버 문제, 그 카드가 못 다루는 크기) 윈도우에 들어 있는 압축기로 처음부터 다시 한다.
fn encode(path: &str, write: impl Fn(bool) -> Res<()>) -> Res<()> {
    let ways: &[bool] = if std::env::var_os("DUOCUT_CPU_ENCODE").is_some() { &[false] } else { &[true, false] };
    let mut r = Ok(());
    for hard in ways {
        r = write(*hard);
        if r.is_err() { let _ = std::fs::remove_file(path); }   // 쓰다 만 파일은 지운다
        if !r.as_ref().is_err_and(|e| e.starts_with(WROTE)) { break; }
    }
    r
}
fn sink(path: &str, size: (usize, usize), rate: Option<(u32, u32)>, hard: bool) -> Res<Box<dyn Sink>> { unsafe { MfSink::open(path, size, rate, hard) }.map(|s| Box::new(s) as Box<dyn Sink>).map_err(wrote) }

#[derive(Default)]
pub struct WinEngine;
impl Engine for WinEngine {
    fn name(&self) -> &'static str { "윈도우 (Media Foundation · CPU 합성)" }
    fn lacks(&self) -> &'static [&'static str] { &["matte", "clear", "record"] }
    fn home(&self, dir: &str) { *HOME.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir.into()); }
    fn probe(&self, path: &str) -> Res<Probe> { run::probe(&Mf, path) }
    fn envelopes(&self, path: &str) -> Res<Vec<Vec<f32>>> { run::envelopes(&Mf, path) }
    fn sync(&self, screen: &str, track: usize, face: &str) -> Res<Option<(f64, f64)>> { run::sync(&Mf, screen, track, face) }
    fn activity(&self, path: &str, duration: f64) -> Res<Activity> { run::activity(&Mf, path, duration) }
    fn transcribe(&self, _: &Project, _: &[(f64, f64)], _: &str, _: Progress) -> Res<Vec<Heard>> {
        Err("윈도우에는 녹화 파일을 받아쓰는 기능이 들어 있지 않습니다. 설정의 AI에서 \"말소리를 글자로\"를 ElevenLabs로 골라 주세요.".into())
    }
    fn voice(&self, p: &Project, path: &str) -> Res<()> { run::voice(&Mf, p, path) }
    fn pcm(&self, path: &str, track: usize, to: &str) -> Res<usize> { run::pcm(&Mf, path, track, to) }
    fn snapshot(&self, p: &Project, time: f64, height: Option<f64>, path: &str) -> Res<()> { run::snapshot(media(), p, time, height, path) }
    fn export(&self, p: &Project, path: &str, progress: Progress) -> Res<()> { encode(path, |hard| run::export(media(), p, |size| sink(path, size, None, hard), progress)) }
    fn shrink(&self, path: &str, to: &str, bytes: u64, progress: Progress) -> Res<()> {
        let i = self.probe(path)?;
        small::shrink(&i, path, to, bytes, 96_000.0, progress, &|part, r, f| encode(part, |hard| small::copy(media(), &i, path, r.size, sink(part, r.size, Some((r.video, r.audio)), hard)?, f)))
    }
    fn strip(&self, path: &str, count: usize) -> Res<Vec<String>> { run::strip(&Mf, path, count) }
    fn thumb(&self, path: &str, at: f64, size: f64) -> Res<String> { run::thumb(&Mf, path, at, size) }
    /// 빈 화면은 색만 칠하면 되므로, 이름에 색을 적은 표시 파일만 둔다.
    fn blank(&self, color: &str) -> Res<String> {
        if color.len() != 7 || !color.starts_with('#') || !color[1..].chars().all(|c| c.is_ascii_hexdigit()) { return Err("색은 #RRGGBB로 적어 주세요".into()); }
        let to = folder().join(format!("빈 화면 {}.mp4", &color[1..]));
        if !to.is_file() {
            std::fs::create_dir_all(folder()).and_then(|_| std::fs::write(&to, b"blank")).map_err(|e| format!("빈 화면을 만들지 못했습니다: {e}"))?;
        }
        Ok(to.to_string_lossy().to_string())
    }
    fn voices(&self) -> Vec<String> {
        speech(|| {
            let mut out = vec![];
            for l in tongues() { for v in ::windows::Media::SpeechSynthesis::SpeechSynthesizer::AllVoices()? { if reads(&v, l) { out.push(v.DisplayName()?.to_string()); } } }
            Ok(out)
        }).unwrap_or_default()
    }
    fn speak(&self, text: &str, voice: &str, speed: f64, path: &str) -> Res<()> {
        use ::windows::{Media::SpeechSynthesis::SpeechSynthesizer, Storage::Streams::DataReader};
        let wav = speech(|| {
            let syn = SpeechSynthesizer::new()?;
            // 고른 목소리, 없으면 한국어 목소리. 그것도 없으면 그만둔다(다른 나라 말 목소리는 한글을 읽지 못한다).
            let all: Vec<_> = SpeechSynthesizer::AllVoices()?.into_iter().collect();
            let Some(v) = all.iter().find(|v| v.DisplayName().is_ok_and(|n| n.to_string() == voice)).or_else(|| tongues().iter().find_map(|l| all.iter().find(|v| reads(v, l)))) else { return Ok(None) };
            syn.SetVoice(v)?;
            if let Ok(o) = syn.Options() { let _ = o.SetSpeakingRate(speed.clamp(0.5, 6.0)); }
            // 답으로 오는 것은 wav 파일의 내용이다.
            let stream = syn.SynthesizeTextToStreamAsync(&HSTRING::from(text))?.join()?;
            let size = stream.Size()? as u32;
            let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
            reader.LoadAsync(size)?.join()?;
            let mut bytes = vec![0u8; size as usize];
            reader.ReadBytes(&mut bytes)?;
            Ok(Some(bytes))
        })?;
        let Some(wav) = wav else { return Err("윈도우에 한국어 목소리가 없습니다. 윈도우 설정 > 시간 및 언어 > 음성에서 한국어 음성을 추가해 주세요.".into()) };
        if wav.len() < 44 { return Err("목소리를 만들지 못했습니다".into()); }
        std::fs::write(path, wav).map_err(|e| format!("목소리를 저장하지 못했습니다: {e}"))
    }
    fn render_ms(&self) -> Option<f64> { stage().render_ms() }
}

/// 미리보기는 하나만 둔다.
pub fn stage() -> &'static SoftStage {
    static S: OnceLock<SoftStage> = OnceLock::new();
    S.get_or_init(|| SoftStage::new(media()))
}

/// 윈도우에서만 도는 시험: 윈도우의 압축기로 영상을 쓰고, 윈도우의 풀기로 다시 읽어 본다.
/// 맥에서는 컴파일 검사만 된다(`./check-windows.sh --tests`). 실제로 도는 곳은 윈도우 PC와 GitHub의 윈도우 빌드다.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::soft::round::{self, *};
    use duocut_core::{Kind, Proposal};

    fn kit() -> Kit { Kit { media: media(), open: Box::new(|path, size, rate| sink(path, size, rate, false)) } }
    #[test]
    fn 제때의_장면이_나온다() { round::제때의_장면이_나온다(&kit()); }
    #[test]
    fn 크기를_바꿔도_같은_장면이다() { round::크기를_바꿔도_같은_장면이다(&kit()); }
    #[test]
    fn 색과_밝기가_그대로다() { round::색과_밝기가_그대로다(&kit()); }
    #[test]
    fn 소리가_제때_난다() { round::소리가_제때_난다(&kit()); }
    #[test]
    fn 다른_곳에서_찍은_영상도_장면이_빠지지_않는다() { round::다른_곳에서_찍은_영상도_장면이_빠지지_않는다(&kit()); }
    #[test]
    fn 시간을_거꾸로_적는_윈도우인지_알아낸다() {
        let first = unsafe { first_of(include_bytes!("edit.m4a")) }.expect("아주 작은 소리 파일을 읽는다");
        assert!(first.abs() < 0.002 || (first - 0.128).abs() < 0.002, "0초도 0.128초도 아니다: {first}");
        assert_eq!(backward(), first > 0.064);
    }
    #[test]
    fn 잘라_내거나_늦춘_영상도_제때_나온다() { round::잘라_내거나_늦춘_영상도_제때_나온다(&kit()); }

    #[test]
    fn 진짜_영상으로_분석하고_다시_내보낸다() {
        let room = Room::new();
        let src = room.film(&kit(), "src.mp4");
        let e = WinEngine;
        let info = e.probe(&src).expect("정보 읽기");
        let p = Project::new(&src, None, info.duration, 0.0);
        // 소리 분석, 화면 변화 분석, 두 소리 맞추기, 말소리 뽑기.
        assert_eq!(e.envelopes(&src).expect("소리 분석").len(), 1);
        assert!(!e.activity(&src, info.duration).expect("화면 변화 분석").values.is_empty());
        e.sync(&src, 0, &src).expect("두 소리 맞추기");
        let pcm = room.path("voice.pcm");
        e.voice(&p, &pcm).expect("말소리 뽑기");
        let heard = std::fs::metadata(&pcm).expect("말소리 파일").len() as f64 / (16000.0 * 2.0);
        assert!((heard - 4.0).abs() < 0.3, "말소리 길이 {heard}초");
        // 장면 한 장을 그림으로.
        let png = room.path("shot.png");
        e.snapshot(&p, 75.5 / 30.0, None, &png).expect("장면 저장");
        let img = Img::open(&png).expect("저장한 장면 열기");
        assert_eq!((img.w, img.h), (W, H));
        assert!((which(&img) - 75).abs() <= 2, "75번째 장면이어야 하는데 {}번째", which(&img));
        assert!(close(img.at(W / 4, H / 8), RED, 12) && close(img.at(W * 3 / 4, H / 8), BLUE, 12), "장면의 색 {:?} {:?}", img.at(W / 4, H / 8), img.at(W * 3 / 4, H / 8));
        // 작은 그림과 타임라인의 장면 줄.
        assert!(e.thumb(&src, 1.0, 120.0).expect("작은 그림").starts_with("data:image/"));
        let strip = e.strip(&src, 4).expect("장면 줄");
        assert!(strip.len() == 4 && strip.iter().all(|s| s.starts_with("data:image/")), "장면 줄에 빈 칸이 있다");
        // 다시 내보내기: 풀기와 압축을 함께 쓴다. 1~2초를 잘라 내고, 길이와 이어 붙인 자리를 본다.
        let mut cut = p.clone();
        cut.proposals = vec![Proposal::manual(Kind::Cut, 1.0, 2.0)];
        let out = room.path("again.mp4");
        let seen = std::sync::Mutex::new(0usize);
        e.export(&cut, &out, &|_| { *seen.lock().unwrap() += 1; }).expect("내보내기");
        assert!(*seen.lock().unwrap() > 0, "진행 상황을 알린다");
        let again = e.probe(&out).expect("내보낸 영상의 정보");
        assert!((again.duration - (info.duration - 1.0)).abs() < 0.25, "1초를 잘랐는데 길이가 {} → {}", info.duration, again.duration);
        // 결과의 1.5초는 원래 영상의 2.5초(75번째 장면)다. 두 번 압축했으니 몇 장의 차이는 봐준다.
        let f = Mf.video(&out).expect("내보낸 영상 열기").frame(45.5 / 30.0, (W, H)).expect("내보낸 장면");
        assert!((which(&f) - 75).abs() <= 4, "자른 뒤 1.5초에는 75번째 장면쯤이어야 하는데 {}번째", which(&f));
    }

    #[test]
    fn 메신저로_보낼_만큼_작게_만든다() {
        // 옛 윈도우의 압축기는 "HD 표준 색"이라는 표시를 파일에 적지 않는다. 그래서 720줄보다 작은 영상은 색이 조금 다르게 읽힌다.
        round::작은_사본을_만든다(&kit(), &|path, to, bytes| WinEngine.shrink(path, to, bytes, &|_| {}), if backward() { 40 } else { 20 });
    }

    /// 빈 화면은 앱이 정한 폴더에 만든다. 시험이 진짜 자료 폴더에 쓰지 않게 임시 폴더로 정한다.
    #[test]
    fn 빈_화면을_정한_폴더에_만든다() {
        let (room, e) = (Room::new(), WinEngine);
        e.home(&room.path(""));
        let file = e.blank("#14213D").expect("빈 화면");
        assert!(file.starts_with(&room.path("")) && std::path::Path::new(&file).is_file(), "{file}");
        assert_eq!(blank_hex(&file).as_deref(), Some("#14213D"));
        assert_eq!(e.probe(&file).unwrap().duration, 600.0);
    }

    /// 한국어 목소리가 없는 PC도 있다. 있으면 읽히는 파일을 만들고, 없으면 무엇을 하면 되는지 알려 준다.
    #[test]
    fn 목소리를_만든다() {
        let room = Room::new();
        let (e, wav) = (WinEngine, room.path("say.wav"));
        match e.speak("안녕하세요", "", 1.0, &wav) {
            Ok(()) => assert!(e.probe(&wav).expect("만든 목소리 읽기").duration > 0.1),
            Err(why) => { assert!(e.voices().is_empty(), "목소리가 있는데 만들지 못했다: {why}"); assert!(why.contains("한국어 음성을 추가"), "{why}"); }
        }
    }
}
