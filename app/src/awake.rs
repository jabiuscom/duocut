//! 일하는 동안 컴퓨터가 저절로 잠들지 않게 한다. 휴대폰으로 시킨 일은 컴퓨터 앞에 아무도 없을 때 돌아서, 그냥 두면 도중에 잠든다.
//! 이것이 안 되어도 하던 일은 그대로 한다. 화면이 꺼지는 것은 막지 않는다.

/// 들고 있는 동안만 깨어 있게 한다.
#[cfg(target_os = "macos")]
pub struct Awake(Option<std::process::Child>);
#[cfg(target_os = "macos")]
impl Awake {
    pub fn hold() -> Awake {
        use std::process::{Command, Stdio};
        // -w: 앱이 갑자기 꺼져도 혼자 남아 맥을 계속 깨워 두지 않는다.
        Awake(Command::new("/usr/bin/caffeinate").args(["-i", "-w", &std::process::id().to_string()]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok())
    }
}
#[cfg(target_os = "macos")]
impl Drop for Awake { fn drop(&mut self) { if let Some(p) = &mut self.0 { let _ = p.kill(); let _ = p.wait(); } } }

#[cfg(windows)]
pub struct Awake(#[allow(dead_code)] std::sync::mpsc::Sender<()>);
#[cfg(windows)]
impl Awake {
    pub fn hold() -> Awake {
        use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
        let (tx, rx) = std::sync::mpsc::channel();
        // 윈도우는 이것을 부른 줄기(thread)에 적어 둔다. 비동기로 도는 일은 줄기를 옮겨 다니므로, 줄기 하나를 따로 두고 거기서 켜고 끈다.
        let _ = std::thread::Builder::new().spawn(move || unsafe {
            SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
            let _ = rx.recv();   // 들고 있던 쪽이 버려지면 깨어난다
            SetThreadExecutionState(ES_CONTINUOUS);
        });
        Awake(tx)
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    #[test]
    fn 들고_있는_동안만_깨어_있게_한다() {
        let a = Awake::hold();
        let id = a.0.as_ref().unwrap().id();
        let held = || String::from_utf8_lossy(&std::process::Command::new("/usr/bin/pmset").args(["-g", "assertions"]).output().unwrap().stdout).lines().any(|l| l.contains(&format!("pid {id}(caffeinate)")) && l.contains("PreventUserIdleSystemSleep"));
        assert!((0..50).any(|_| held() || { std::thread::sleep(std::time::Duration::from_millis(100)); false }), "잠들지 않게 하고 있다");
        drop(a);
        assert!(!held(), "버리면 바로 풀린다");
    }
}
