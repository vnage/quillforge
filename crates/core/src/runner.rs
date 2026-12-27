use crate::languages::Language;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const OUTPUT_LIMIT: u64 = 256 * 1024;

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
    let mut cmd = Command::new(program);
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
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Не удалось запустить {program}: {e}"))?;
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
            tmp.join("out").display().to_string(),
            cwd.display().to_string(),
        );
        let vars = [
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
