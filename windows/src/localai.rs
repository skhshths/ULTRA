//! ULTRA's free AI: a portable copy of Ollama that ULTRA downloads into its own folder the first
//! time the AI chat is used, runs hidden while it's needed (it closes with ULTRA), and the model it
//! talks to. Nothing is installed on the computer itself, and nothing leaves it once it's set up.

use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// ULTRA's own port, so it never clashes with an Ollama the person may run themselves.
const PORT: u16 = 11439;
/// The model ULTRA sets up: good at using tools, and fits an 8 GB graphics card.
pub const DEFAULT_MODEL: &str = "qwen3:8b";
/// About how big the model download is, for the setup button.
pub const MODEL_GB: f64 = 5.2;
const VERSION: &str = "v0.40.19";
/// Pinned build and its SHA-256 (from that release's sha256sum.txt).
#[cfg(windows)]
const ASSET: (&str, &str, u64) =
    ("ollama-windows-amd64.zip", "0114b9f103d783b96f14390cf7f11d0fa360040b3ee9941f370fdee503cca308", 1_718_000_000);
#[cfg(not(windows))]
const ASSET: (&str, &str, u64) =
    ("ollama-darwin.tgz", "c335802128e9ac33fc0599fa9da661c3d44fbe0dc0176bb6a2f4134386205942", 189_000_000);

pub fn engine_gb() -> f64 {
    ASSET.2 as f64 / 1e9
}

fn dir(data: &Path) -> PathBuf {
    data.join("ai")
}

fn exe(data: &Path) -> PathBuf {
    dir(data).join("bin").join(if cfg!(windows) { "ollama.exe" } else { "ollama" })
}

/// Tests point ULTRA at a fake Ollama instead.
pub fn test_port() -> Option<u16> {
    crate::edition::TEST_SWITCHES.then(|| std::env::var("ULTRA_OLLAMA_TEST_PORT").ok()?.parse().ok()).flatten()
}

pub fn port() -> u16 {
    test_port().unwrap_or(PORT)
}

pub fn installed(data: &Path) -> bool {
    test_port().is_some() || exe(data).exists()
}

fn hidden(c: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
}

fn sha256(path: &Path) -> Option<String> {
    use sha2::Digest;
    let mut f = std::fs::File::open(path).ok()?;
    let mut h = sha2::Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Download, check and unpack the engine into ULTRA's folder. Blocking: run it off the UI thread.
/// `progress(step, done, total)` is called along the way. A broken-off download resumes.
pub fn install(data: &Path, progress: &dyn Fn(&str, u64, u64)) -> Result<(), String> {
    let d = dir(data);
    let bin = d.join("bin");
    std::fs::create_dir_all(&bin).map_err(|e| format!("couldn't make ULTRA's AI folder ({e})"))?;
    let part = d.join(format!("{}.part", ASSET.0));
    let have = |p: &Path| sha256(p).is_some_and(|h| h == ASSET.1);
    if !(part.exists() && have(&part)) {
        let url = format!("https://github.com/ollama/ollama/releases/download/{VERSION}/{}", ASSET.0);
        let mut c = crate::updater::curl();
        c.args(["-sS", "-L", "-f", "-C", "-", "--retry", "3", "-H", "User-Agent: ULTRA", "-o"]).arg(&part).arg(&url);
        let mut child = hidden(&mut c).spawn().map_err(|e| format!("couldn't start the download ({e})"))?;
        let ok = loop {
            match child.try_wait() {
                Ok(Some(s)) => break s.success(),
                Ok(None) => {}
                Err(_) => break false,
            }
            progress("downloading the AI engine", std::fs::metadata(&part).map_or(0, |m| m.len()), ASSET.2);
            std::thread::sleep(Duration::from_millis(400));
        };
        progress("checking the download", 0, 0);
        if !ok || !have(&part) {
            if ok {
                let _ = std::fs::remove_file(&part);
            }
            return Err("the AI engine didn't download completely: check your internet and try again (it carries on where it stopped)".into());
        }
    }
    progress("unpacking the AI engine", 0, 0);
    #[cfg(windows)]
    let mut tar = {
        let sys = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let mut t = Command::new(sys.join(r"System32\tar.exe"));
        t.arg("-xf");
        t
    };
    #[cfg(not(windows))]
    let mut tar = {
        let mut t = Command::new("/usr/bin/tar");
        t.arg("-xzf");
        t
    };
    tar.arg(&part).arg("-C").arg(&bin);
    let ok = hidden(&mut tar).status().is_ok_and(|s| s.success());
    if !ok || !exe(data).exists() {
        return Err("couldn't unpack the AI engine".into());
    }
    let _ = std::fs::remove_file(&part);
    Ok(())
}

/// Start the engine hidden (it's tied to ULTRA: it closes when ULTRA does).
pub fn start(data: &Path) -> Option<Child> {
    if test_port().is_some() || !exe(data).exists() {
        return None;
    }
    let mut c = Command::new(exe(data));
    c.arg("serve")
        .env("OLLAMA_HOST", format!("127.0.0.1:{PORT}"))
        .env("OLLAMA_MODELS", dir(data).join("models"))
        .env("OLLAMA_KEEP_ALIVE", "30m")
        // Faster, and a smaller memory for the conversation, so it all fits on the graphics card.
        .env("OLLAMA_FLASH_ATTENTION", "1")
        .env("OLLAMA_KV_CACHE_TYPE", "q8_0")
        .current_dir(dir(data));
    let child = hidden(&mut c).spawn().ok()?;
    #[cfg(windows)]
    tie_to_ultra(&child);
    Some(child)
}

/// Windows: put the engine in a job that ends when ULTRA's process does, even if ULTRA crashes.
#[cfg(windows)]
fn tie_to_ultra(child: &Child) {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    unsafe {
        let Ok(job) = CreateJobObjectW(None, None) else { return };
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let _ = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const _,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        let _ = AssignProcessToJobObject(job, HANDLE(child.as_raw_handle()));
        // The job handle stays open for ULTRA's lifetime; Windows closes it (and the engine) on exit.
    }
}

/// Wait until the engine answers (it takes a moment after starting).
pub fn wait_ready(max: Duration) -> bool {
    let end = Instant::now() + max;
    loop {
        if crate::agent::local_get("/api/version").is_ok() {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Download a model through the engine, reporting progress. Blocking.
pub fn pull(model: &str, progress: &dyn Fn(&str, u64, u64)) -> Result<(), String> {
    use std::io::{BufRead, BufReader, Write};
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port()));
    let mut s = std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(|_| "the AI engine isn't running".to_string())?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(120)));
    let body = serde_json::json!({ "model": model, "stream": true }).to_string();
    let head = format!(
        "POST /api/pull HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    s.write_all(head.as_bytes()).and_then(|_| s.write_all(body.as_bytes())).map_err(|e| e.to_string())?;
    // Progress comes as one JSON object per line (inside chunked encoding: other lines are skipped).
    // A line split across chunks is skipped; whether the model arrived is checked at the end.
    let stopped = |e: String| {
        let have = crate::agent::ollama_models().iter().any(|m| m == model || *m == format!("{model}:latest"));
        if have {
            Ok(())
        } else {
            Err(e)
        }
    };
    for line in BufReader::new(s).lines() {
        let line = match line {
            Ok(l) => l,
            Err(e) => return stopped(format!("the model download stopped ({e}); try again, it carries on")),
        };
        let Ok(v) = serde_json::from_str::<Value>(line.trim()) else { continue };
        if let Some(e) = v["error"].as_str() {
            return Err(format!("couldn't download the model: {e}"));
        }
        let status = v["status"].as_str().unwrap_or("");
        if status == "success" {
            return Ok(());
        }
        let (done, total) = (v["completed"].as_u64().unwrap_or(0), v["total"].as_u64().unwrap_or(0));
        progress(if total > 0 { "downloading the AI model" } else { status }, done, total);
    }
    stopped("the model download stopped; try again, it carries on".into())
}
