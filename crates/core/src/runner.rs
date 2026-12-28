use crate::languages::Language;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const OUTPUT_LIMIT: u64 = 256 * 1024;

/// Windows: все дочерние процессы помещаются в задание и завершаются вместе с ним.
#[cfg(windows)]
mod job {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    type Handle = *mut c_void;

    #[repr(C)]
    #[derive(Default)]
    struct BasicLimits {
        process_time: i64,
        job_time: i64,
        limit_flags: u32,
        minimum_working_set: usize,
        maximum_working_set: usize,
        active_processes: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct ExtendedLimits {
        basic: BasicLimits,
        io_counters: [u64; 6],
        process_memory: usize,
        job_memory: usize,
        peak_process_memory: usize,
        peak_job_memory: usize,
    }

    const KILL_ON_JOB_CLOSE: u32 = 0x2000;
    const EXTENDED_LIMIT_INFORMATION: i32 = 9;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(attributes: *const c_void, name: *const u16) -> Handle;
        fn SetInformationJobObject(
            job: Handle,
            class: i32,
            info: *const c_void,
            length: u32,
        ) -> i32;
        fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
        fn CloseHandle(object: Handle) -> i32;
    }

    pub struct Job(Handle);

    impl Job {
        pub fn attach(child: &Child) -> Option<Job> {
            // SAFETY: структура соответствует JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            // дескриптор процесса действителен, пока жив `child`.
            unsafe {
                let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if handle.is_null() {
                    return None;
                }
                let job = Job(handle);
                let mut limits = ExtendedLimits::default();
                limits.basic.limit_flags = KILL_ON_JOB_CLOSE;
                let size = std::mem::size_of::<ExtendedLimits>() as u32;
                let info = std::ptr::addr_of!(limits).cast();
                let ready = SetInformationJobObject(job.0, EXTENDED_LIMIT_INFORMATION, info, size)
                    != 0
                    && AssignProcessToJobObject(job.0, child.as_raw_handle().cast()) != 0;
                ready.then_some(job)
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: дескриптор создан в `attach` и закрывается один раз.
            unsafe { CloseHandle(self.0) };
        }
    }
}

/// Windows сам находит только .exe, поэтому .cmd и .bat ищутся по PATH вручную.
fn resolve(program: &str) -> PathBuf {
    let path = Path::new(program);
    if cfg!(windows) && path.components().count() == 1 && path.extension().is_none() {
        let paths = std::env::var_os("PATH").unwrap_or_default();
        let found = std::env::split_paths(&paths)
            .flat_map(|dir| ["exe", "cmd", "bat"].map(|ext| dir.join(program).with_extension(ext)))
            .find(|candidate| candidate.is_file());
        if let Some(found) = found {
            return found;
        }
    }
    path.into()
}

#[derive(Debug)]
pub struct RunResult {
    pub output: String,
    pub success: bool,
    pub timed_out: bool,
}

fn work_dir() -> std::io::Result<PathBuf> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!(
        "editor-run-{}-{}-{nanos}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&dir)?;
    Ok(dir)
}

/// Завершает всю группу процессов, чтобы после запуска ничего не осталось в фоне.
fn kill_group(pid: u32) {
    #[cfg(unix)]
    let _ = Command::new("kill")
        .args(["-KILL", "--", &format!("-{pid}")])
        .stderr(Stdio::null())
        .status();
    #[cfg(not(unix))]
    let _ = pid;
}

fn step(
    template: &str,
    vars: &[(&str, &str)],
    cwd: &Path,
    log: &Path,
    timeout: Duration,
) -> Result<RunResult, String> {
    // Команда разбивается до подстановки, поэтому пробелы в путях безопасны.
    let argv: Vec<String> = template
        .split_whitespace()
        .map(|t| vars.iter().fold(t.to_string(), |s, (k, v)| s.replace(k, v)))
        .collect();
    let (program, args) = argv.split_first().ok_or("Пустая команда")?;
    let out = File::create(log).map_err(|e| e.to_string())?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    let mut cmd = Command::new(resolve(program));
    cmd.args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Не удалось запустить {program}: {e}"))?;
    #[cfg(windows)]
    let job = job::Job::attach(&child);
    let start = Instant::now();
    let (success, timed_out) = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break (status.success(), false);
        }
        if start.elapsed() >= timeout {
            kill_group(child.id());
            let _ = child.kill();
            let _ = child.wait();
            break (false, true);
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    kill_group(child.id());
    #[cfg(windows)]
    drop(job);
    let mut bytes = Vec::new();
    File::open(log)
        .and_then(|f| f.take(OUTPUT_LIMIT).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    Ok(RunResult {
        output: String::from_utf8_lossy(&bytes).into_owned(),
        success,
        timed_out,
    })
}

pub fn run(
    lang: &Language,
    source: &str,
    project: Option<&Path>,
    timeout: Duration,
) -> Result<RunResult, String> {
    let tmp = work_dir().map_err(|e| e.to_string())?;
    let result = (|| {
        let file = tmp.join(format!("main.{}", lang.ext));
        let cwd = if lang.project {
            project
                .filter(|p| p.is_dir())
                .ok_or("Укажите каталог проекта")?
        } else {
            fs::write(&file, source).map_err(|e| e.to_string())?;
            tmp.as_path()
        };
        let (file, out, dir) = (
            file.display().to_string(),
            tmp.join(if cfg!(windows) { "out.exe" } else { "out" })
                .display()
                .to_string(),
            cwd.display().to_string(),
        );
        let name = format!("main.{}", lang.ext);
        let vars = [
            ("{name}", name.as_str()),
            ("{file}", file.as_str()),
            ("{out}", out.as_str()),
            ("{dir}", dir.as_str()),
        ];
        let log = tmp.join("output.log");
        if !lang.build.is_empty() {
            let built = step(&lang.build, &vars, cwd, &log, timeout)?;
            if !built.success {
                return Ok(built);
            }
        }
        step(&lang.run, &vars, cwd, &log, timeout)
    })();
    let _ = fs::remove_dir_all(&tmp);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages::builtin;

    fn exec(id: &str, src: &str) -> RunResult {
        let lang = builtin().into_iter().find(|l| l.id == id).unwrap();
        run(&lang, src, None, Duration::from_secs(60)).unwrap()
    }

    #[test]
    fn runs_interpreted_and_compiled() {
        assert_eq!(exec("python", "print(6*7)").output.trim(), "42");
        assert_eq!(exec("bash", "echo ok").output.trim(), "ok");
        assert_eq!(
            exec("cpp", "#include <cstdio>\nint main(){puts(\"cpp\");}")
                .output
                .trim(),
            "cpp"
        );
        assert_eq!(
            exec("rust", "fn main(){println!(\"rs\")}").output.trim(),
            "rs"
        );
    }

    #[test]
    fn stops_on_timeout() {
        let lang = builtin().into_iter().find(|l| l.id == "bash").unwrap();
        let started = Instant::now();
        let r = run(&lang, "sleep 30", None, Duration::from_millis(200)).unwrap();
        assert!(r.timed_out && started.elapsed() < Duration::from_secs(5));
    }
}
