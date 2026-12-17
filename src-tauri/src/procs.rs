//! 子进程登记与清理：保证 Lumigloss 退出（正常退出、被信号终止、崩溃、被强制杀死）后，
//! llama-server、下载用的 curl 等子进程都不会残留。
//!
//! - 正常退出：`kill_all()` 同步结束所有子进程（先 SIGTERM，最多等 0.8 秒再 SIGKILL）。
//! - 收到 SIGTERM / SIGINT / SIGHUP / SIGQUIT（活动监视器「退出」、kill 命令、注销等）：信号处理函数里结束子进程再退出。
//! - 崩溃（panic）：panic 钩子里结束子进程。
//! - 被 kill -9 强制杀死（任何程序都拦截不到）：每个 llama-server 配一个极小的看门狗 shell，
//!   发现 Lumigloss 不在了就结束它（约 1 秒内）。
//! - 兜底：启动时清理上次残留的 llama-server（按 pid 文件 + 进程名确认）。
//! - Windows：所有子进程放进一个「关闭即结束」的 Job Object，Lumigloss 以任何方式退出（包括被任务管理器结束），
//!   系统都会自动结束这些子进程。

use std::path::Path;
use std::sync::atomic::{AtomicI32, Ordering};

const SLOTS: usize = 32;
/// 固定大小的原子数组：信号处理函数里只能做「异步信号安全」的事，不能加锁、不能分配内存。
static PIDS: [AtomicI32; SLOTS] = [const { AtomicI32::new(0) }; SLOTS];

pub fn register(pid: u32) {
    #[cfg(windows)]
    win::adopt(pid);
    let pid = pid as i32;
    for s in &PIDS {
        if s.compare_exchange(0, pid, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
            return;
        }
    }
    log::warn!("child registry full, pid {pid} not tracked");
}

pub fn unregister(pid: u32) {
    let pid = pid as i32;
    for s in &PIDS {
        let _ = s.compare_exchange(pid, 0, Ordering::SeqCst, Ordering::SeqCst);
    }
}

pub fn registered() -> Vec<u32> {
    PIDS.iter().map(|s| s.load(Ordering::SeqCst)).filter(|p| *p > 0).map(|p| p as u32).collect()
}

#[cfg(unix)]
fn alive(pid: i32) -> bool {
    unsafe { libc::kill(pid, 0) == 0 }
}

#[cfg(windows)]
mod win {
    use std::sync::OnceLock;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE};

    struct Job(HANDLE);
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    fn job() -> Option<HANDLE> {
        static JOB: OnceLock<Option<Job>> = OnceLock::new();
        JOB.get_or_init(|| unsafe {
            let h = CreateJobObjectW(None, None).ok()?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(h, JobObjectExtendedLimitInformation, &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32).ok()?;
            Some(Job(h)) // 句柄故意不关闭：进程结束时系统关闭它，Job 里的进程随之结束
        })
        .as_ref()
        .map(|j| j.0)
    }

    pub fn adopt(pid: u32) {
        let Some(j) = job() else { return };
        unsafe {
            if let Ok(p) = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, false, pid) {
                if let Err(e) = AssignProcessToJobObject(j, p) {
                    log::warn!("job object for {pid}: {e}");
                }
                let _ = CloseHandle(p);
            }
        }
    }

    /// 把 Lumigloss 自己也放进这个 Job：之后启动的所有子进程（llama-server、curl、WebView2 进程等）自动属于它，
    /// Lumigloss 以任何方式结束时，系统都会把它们一并结束。
    pub fn adopt_self() {
        use windows::Win32::System::Threading::GetCurrentProcess;
        let Some(j) = job() else { return };
        unsafe {
            if let Err(e) = AssignProcessToJobObject(j, GetCurrentProcess()) {
                log::warn!("job object for self: {e}");
            }
        }
    }

    pub fn terminate(pid: u32) {
        unsafe {
            if let Ok(p) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                let _ = TerminateProcess(p, 1);
                let _ = CloseHandle(p);
            }
        }
    }

    /// 按 pid 结束残留进程（先确认可执行文件名，避免误杀复用了 pid 的其它程序）。
    pub fn kill_if_named(pid: u32, name: &str) -> bool {
        use windows::Win32::System::Threading::{QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
        unsafe {
            let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, false, pid) else { return false };
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len).is_ok()
                && String::from_utf16_lossy(&buf[..len as usize]).to_lowercase().contains(&name.to_lowercase());
            if ok {
                let _ = TerminateProcess(p, 1);
            }
            let _ = CloseHandle(p);
            ok
        }
    }
}

/// 同步结束所有登记的子进程。可以重复调用。
pub fn kill_all() {
    #[cfg(windows)]
    {
        let pids: Vec<i32> = PIDS.iter().map(|s| s.swap(0, Ordering::SeqCst)).filter(|p| *p > 0).collect();
        for &p in &pids {
            win::terminate(p as u32);
        }
        if !pids.is_empty() {
            log::info!("stopped child processes: {pids:?}");
        }
    }
    #[cfg(unix)]
    {
        let pids: Vec<i32> = PIDS.iter().map(|s| s.swap(0, Ordering::SeqCst)).filter(|p| *p > 0).collect();
        if pids.is_empty() {
            return;
        }
        for &p in &pids {
            unsafe { libc::kill(p, libc::SIGTERM) };
        }
        let t0 = std::time::Instant::now();
        while pids.iter().any(|&p| alive(p)) && t0.elapsed() < std::time::Duration::from_millis(800) {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        for &p in &pids {
            if alive(p) {
                unsafe { libc::kill(p, libc::SIGKILL) };
            }
        }
        log::info!("stopped child processes: {pids:?}");
    }
}

#[cfg(unix)]
extern "C" fn on_signal(sig: libc::c_int) {
    // 只用异步信号安全的调用：读原子变量 + kill + signal + raise
    for s in &PIDS {
        let p = s.load(Ordering::SeqCst);
        if p > 0 {
            unsafe { libc::kill(p, libc::SIGKILL) };
        }
    }
    unsafe {
        libc::signal(sig, libc::SIG_DFL);
        libc::raise(sig);
    }
}

/// 安装信号处理和 panic 钩子。程序启动时调用一次。
pub fn install_handlers() {
    #[cfg(unix)]
    unsafe {
        for sig in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP, libc::SIGQUIT] {
            libc::signal(sig, on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t);
        }
    }
    #[cfg(windows)]
    win::adopt_self();
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("panic: {info}");
        kill_all();
        prev(info);
    }));
}

/// 给子进程配一个看门狗：Lumigloss 进程消失（包括被 kill -9）后结束该子进程。
/// 用两层 shell「双 fork」：外层立即退出（被我们回收，不留僵尸进程），内层被系统接管继续值守；
/// 子进程自己正常结束时，看门狗也会在 1 秒内退出。
#[cfg(unix)]
pub fn watchdog(child: u32) {
    let me = std::process::id();
    let script = format!(
        "( while kill -0 {me} 2>/dev/null && kill -0 {child} 2>/dev/null; do sleep 1; done; \
           kill -TERM {child} 2>/dev/null; sleep 2; kill -KILL {child} 2>/dev/null ) >/dev/null 2>&1 &"
    );
    match std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(script)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(mut c) => {
            let _ = c.wait();
        }
        Err(e) => log::warn!("watchdog for {child} failed: {e}"),
    }
}

/// Windows：Job Object 已经保证子进程随 Lumigloss 结束，不需要看门狗。
#[cfg(not(unix))]
pub fn watchdog(_child: u32) {}

/// 记录 llama-server 的 pid，供下次启动时清理残留。
pub fn write_pidfile(path: &Path, pid: u32) {
    let _ = std::fs::write(path, pid.to_string());
}

/// 启动时清理上次残留的子进程：pid 文件里的进程还活着、且进程名匹配才结束它（避免误杀复用了 pid 的其它程序）。
pub fn cleanup_stale(pidfile: &Path, name: &str) {
    let Ok(s) = std::fs::read_to_string(pidfile) else { return };
    let _ = std::fs::remove_file(pidfile);
    let Ok(pid) = s.trim().parse::<u32>() else { return };
    #[cfg(unix)]
    {
        let comm = std::process::Command::new("ps")
            .args(["-o", "comm=", "-p", &pid.to_string()])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
        if comm.contains(name) {
            unsafe {
                libc::kill(pid as i32, libc::SIGTERM);
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
            if alive(pid as i32) {
                unsafe {
                    libc::kill(pid as i32, libc::SIGKILL);
                }
            }
            log::info!("killed stale {name} (pid {pid}) from a previous run");
        }
    }
    #[cfg(windows)]
    if win::kill_if_named(pid, name) {
        log::info!("killed stale {name} (pid {pid}) from a previous run");
    }
    #[cfg(not(any(unix, windows)))]
    let _ = (pid, name);
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::process::Command;
    use std::time::{Duration, Instant};

    fn wait_dead(pid: u32, ms: u64) -> bool {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_millis(ms) {
            // 子进程结束后是僵尸进程，kill(0) 仍然成功；用 ps 看状态
            let st = Command::new("ps").args(["-o", "stat=", "-p", &pid.to_string()]).output().unwrap();
            let s = String::from_utf8_lossy(&st.stdout);
            if s.trim().is_empty() || s.contains('Z') {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }

    #[test]
    fn kill_all_stops_registered_children() {
        let c = Command::new("sleep").arg("100").spawn().unwrap();
        register(c.id());
        assert!(registered().contains(&c.id()));
        kill_all();
        assert!(wait_dead(c.id(), 2000));
        assert!(!registered().contains(&c.id()));
    }

    #[test]
    fn watchdog_kills_child_when_parent_dies() {
        // 模拟：一个「父进程」(sh) 启动 sleep 并给它配看门狗，然后父进程被 kill -9
        let mut parent = Command::new("/bin/sh").arg("-c").arg("sleep 100 & echo $!; wait").stdout(std::process::Stdio::piped()).spawn().unwrap();
        let pid_parent = parent.id();
        let mut out = parent.stdout.take().unwrap();
        let mut buf = [0u8; 32];
        let n = std::io::Read::read(&mut out, &mut buf).unwrap();
        let child: u32 = String::from_utf8_lossy(&buf[..n]).trim().parse().unwrap();
        // 看门狗盯的是 pid_parent（这里手动拼同样的脚本）
        let script = format!(
            "( while kill -0 {pid_parent} 2>/dev/null && kill -0 {child} 2>/dev/null; do sleep 1; done; kill -TERM {child} 2>/dev/null ) >/dev/null 2>&1 &"
        );
        Command::new("/bin/sh").arg("-c").arg(script).status().unwrap();
        unsafe { libc::kill(pid_parent as i32, libc::SIGKILL) };
        let _ = parent.wait(); // 真实场景里被杀的 Lumigloss 会被 launchd 立即回收，这里手动回收
        assert!(wait_dead(child, 4000), "watchdog did not stop the orphan");
    }
}
