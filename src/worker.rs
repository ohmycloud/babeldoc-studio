//! A document runs in its own process group, never on the UI thread.
use crate::model::Settings;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};

const BRIDGE: &str = include_str!("../engine/bridge.py");
const DOCUMENTS: &str = include_str!("../engine/documents.py");
const PROVIDERS: &str = include_str!("../engine/providers.py");

#[derive(Serialize)]
pub(crate) struct Request {
    pub action: &'static str,
    pub settings: Settings,
    pub input: String,
    pub job_output: String,
    pub api_key: String,
    pub term_api_key: String,
    #[serde(default)]
    pub page: u32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum Event {
    Progress {
        stage: String,
        progress: Option<f32>,
        #[serde(default)]
        current: u64,
        #[serde(default)]
        total: u64,
    },
    Result {
        files: Vec<String>,
        message: String,
    },
    Checked {
        message: String,
    },
    Models {
        base_url: String,
        models: Vec<String>,
    },
    Error {
        message: String,
    },
    Cancelled,
    Preview {
        image: String,
        pages: u32,
        page: u32,
    },
    Update {
        version: String,
        url: String,
    },
}

pub(crate) struct Running {
    pub events: Receiver<Event>,
    cancel: Arc<AtomicBool>,
    process_id: Arc<Mutex<Option<u32>>>,
}

impl Running {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.cancel();
        // Closing the window must also stop the engine before the app exits.
        if let Some(id) = *self.process_id.lock().expect("process id lock poisoned") {
            stop_group(id);
        }
    }
}

pub(crate) fn start(request: Request) -> Result<Running> {
    let (send, events) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let process_id = Arc::new(Mutex::new(None));
    let worker_id = process_id.clone();
    thread::Builder::new()
        .name("babeldoc-worker".into())
        .spawn(move || {
            let script = format!("{PROVIDERS}\n{DOCUMENTS}\n{BRIDGE}");
            if let Err(error) = run_script(request, &script, flag, worker_id, &send) {
                let _ = send.send(Event::Error {
                    message: format!("{error:#}"),
                });
            }
        })
        .context("无法创建翻译工作线程")?;
    Ok(Running {
        events,
        cancel,
        process_id,
    })
}

fn stop_group(id: u32) {
    #[cfg(unix)]
    {
        // SAFETY: the id belongs to our unreaped child and its isolated group.
        unsafe {
            libc::kill(-(id as i32), libc::SIGKILL);
        }
    }
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/PID", &id.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

struct Process(Child, Arc<Mutex<Option<u32>>>);

impl Process {
    fn terminate(&mut self) {
        if self.1.lock().expect("process id lock poisoned").is_some() {
            stop_group(self.0.id());
            let _ = self.0.kill();
        }
    }

    fn poll(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
        // Serialize reaping with UI teardown so a reused pid is never signalled.
        let mut id = self.1.lock().expect("process id lock poisoned");
        let status = self.0.try_wait()?;
        if status.is_some() {
            *id = None;
        }
        Ok(status)
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if !matches!(self.poll(), Ok(Some(_))) {
            self.terminate();
            *self.1.lock().expect("process id lock poisoned") = None;
            let _ = self.0.wait();
        }
    }
}

fn run_script(
    request: Request,
    script: &str,
    cancel: Arc<AtomicBool>,
    process_id: Arc<Mutex<Option<u32>>>,
    send: &Sender<Event>,
) -> Result<()> {
    let mut command = Command::new(&request.settings.python);
    command
        .args(["-B", "-u", "-c", script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // Keep the provider key out of both the command line and inherited env.
    command.env_remove("OPENAI_API_KEY");
    command.env_remove("PYTHONHOME").env_remove("PYTHONPATH");
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let mut process = Process(
        command
            .spawn()
            .context("无法启动 Python 引擎，请检查 Python 路径")?,
        process_id,
    );
    *process.1.lock().expect("process id lock poisoned") = Some(process.0.id());
    let mut stdin = process.0.stdin.take().context("无法创建引擎输入管道")?;
    let stdout = process.0.stdout.take().context("无法创建引擎事件管道")?;
    serde_json::to_writer(&mut stdin, &request)?;
    stdin.write_all(b"\n")?;
    stdin.flush()?;
    let timeout = timeout_for(&request);
    let mut secrets = [request.api_key, request.term_api_key];
    secrets.sort_by_key(|key| std::cmp::Reverse(key.len()));
    let (lines_send, lines) = mpsc::sync_channel(64);
    let reader = thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        loop {
            let mut line = Vec::new();
            let count = reader.by_ref().take(1_048_576).read_until(b'\n', &mut line);
            match count {
                Ok(0) => break,
                Ok(_) if line.last() == Some(&b'\n') => {
                    if lines_send.send(Ok(line)).is_err() {
                        break;
                    }
                }
                _ => {
                    let _ = lines_send.send(Err(()));
                    break;
                }
            }
        }
    });
    let started = Instant::now();
    let mut cancellation = None;
    let mut terminal = None;
    loop {
        if cancel.load(Ordering::Acquire) && cancellation.is_none() {
            cancellation = Some(Instant::now());
            let _ = stdin.write_all(b"cancel\n");
            let _ = stdin.flush();
        }
        if cancellation.is_some_and(|at: Instant| at.elapsed() > Duration::from_secs(3)) {
            process.terminate();
        }
        if timeout.is_some_and(|limit| started.elapsed() > limit) {
            if request.action == "preview" {
                bail!("预览超时。请确认文件已下载到本机，并通过文件选择器重新选择文档后重试");
            }
            if request.action == "connection" {
                bail!("模型测试超时，请检查服务状态，或调整请求超时后重试");
            }
            bail!("引擎检查超时，请检查安装和网络后重试");
        }
        for line in lines.try_iter() {
            let line = line.map_err(|()| anyhow::anyhow!("引擎事件过长或读取失败"))?;
            let mut event: Event = serde_json::from_slice(&line).context("引擎返回了无效事件")?;
            if let Event::Error { message } = &mut event {
                for secret in &secrets {
                    if !secret.is_empty() {
                        *message = message.replace(secret, "[redacted]");
                    }
                }
            }
            match event {
                Event::Progress { .. } => {
                    if send.send(event).is_err() {
                        cancel.store(true, Ordering::Release);
                    }
                }
                _ => terminal = Some(event),
            }
        }
        if let Some(status) = process.poll()? {
            // EOF flushes the small terminal event; do not publish success before exit.
            for line in &lines {
                let line = line.map_err(|()| anyhow::anyhow!("引擎事件读取失败"))?;
                let event: Event = serde_json::from_slice(&line).context("引擎返回了无效事件")?;
                match event {
                    Event::Progress { .. } => {
                        let _ = send.send(event);
                    }
                    _ => terminal = Some(event),
                }
            }
            let _ = reader.join();
            let event = if cancellation.is_some() || cancel.load(Ordering::Acquire) {
                Event::Cancelled
            } else if let Some(Event::Error { mut message }) = terminal {
                for secret in &secrets {
                    if !secret.is_empty() {
                        message = message.replace(secret, "[redacted]");
                    }
                }
                Event::Error { message }
            } else if !status.success() {
                Event::Error {
                    message: format!("翻译进程异常退出（{status}），请检查引擎安装"),
                }
            } else {
                terminal.context("引擎结束但未返回结果")?
            };
            let _ = send.send(event);
            return Ok(());
        }
        thread::sleep(Duration::from_millis(40));
    }
}

fn timeout_for(request: &Request) -> Option<Duration> {
    match request.action {
        "translate" => None,
        "preview" => Some(Duration::from_secs(30)),
        // Allow the SDK's initial attempt plus two automatic retries and backoff.
        "connection" => Some(Duration::from_secs(
            u64::from(request.settings.request_timeout_seconds.unwrap_or(60)) * 3 + 30,
        )),
        _ => Some(Duration::from_secs(90)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request() -> Request {
        Request {
            action: "check",
            settings: Settings {
                python: if cfg!(windows) { "python" } else { "python3" }.into(),
                ..Settings::default()
            },
            input: String::new(),
            job_output: String::new(),
            api_key: "test-secret".into(),
            term_api_key: "term-test-secret".into(),
            page: 1,
        }
    }
    #[test]
    fn connection_checks_allow_configured_network_timeout_without_limiting_translation() {
        let mut request = request();
        request.action = "connection";
        request.settings.request_timeout_seconds = Some(300);
        assert!(timeout_for(&request).is_some_and(|duration| duration > Duration::from_secs(900)));
        request.action = "translate";
        assert_eq!(
            timeout_for(&request),
            None,
            "document translation has no whole-job time limit"
        );
        request.action = "preview";
        assert_eq!(
            timeout_for(&request),
            Some(Duration::from_secs(30)),
            "preview retains its independent deadline"
        );
    }
    #[test]
    fn success_requires_a_successful_process_exit() {
        let (send, recv) = mpsc::channel();
        run_script(request(), "import json,sys\njson.loads(sys.stdin.readline())\nprint('{\"type\":\"checked\",\"message\":\"ok\"}', flush=True)\nsys.exit(7)", Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(None)), &send).expect("worker executes");
        assert!(matches!(recv.try_iter().last(), Some(Event::Error { .. })));
    }
    #[test]
    fn cancellation_terminates_a_worker_that_ignores_stdin() {
        let (send, recv) = mpsc::channel();
        run_script(
            request(),
            "import sys,time\nsys.stdin.readline()\ntime.sleep(60)",
            Arc::new(AtomicBool::new(true)),
            Arc::new(Mutex::new(None)),
            &send,
        )
        .expect("worker cancels");
        assert_eq!(recv.try_iter().last(), Some(Event::Cancelled));
    }
    #[test]
    fn credentials_are_redacted_from_errors() {
        let (send, recv) = mpsc::channel();
        run_script(request(), "import json,sys\nr=json.loads(sys.stdin.readline())\nprint(json.dumps({'type':'error','message':r['api_key']+' / '+r['term_api_key']}), flush=True)\nsys.exit(1)", Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(None)), &send).expect("worker executes");
        assert_eq!(
            recv.try_iter().last(),
            Some(Event::Error {
                message: "[redacted] / [redacted]".into()
            })
        );
    }

    #[test]
    fn dropping_the_workspace_stops_its_engine() {
        let (send, events) = mpsc::channel();
        let (done_send, done) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let process_id = Arc::new(Mutex::new(None));
        let running = Running {
            events,
            cancel: cancel.clone(),
            process_id: process_id.clone(),
        };
        let worker = thread::spawn(move || {
            let result = run_script(
                request(),
                "import sys,time\nsys.stdin.readline()\nprint('{\"type\":\"progress\",\"stage\":\"ready\",\"progress\":0}', flush=True)\ntime.sleep(60)",
                cancel,
                process_id,
                &send,
            );
            let _ = done_send.send(result);
        });
        assert!(
            matches!(
                running.events.recv_timeout(Duration::from_secs(5)),
                Ok(Event::Progress { .. })
            ),
            "engine should start before workspace closes"
        );
        drop(running);
        done.recv_timeout(Duration::from_secs(2))
            .expect("closing the workspace stops its engine promptly")
            .expect("worker exits cleanly");
        worker.join().expect("worker thread should not panic");
    }
}
