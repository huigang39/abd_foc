use crate::{Config, Engine, Frame, recording::Recorder};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender, SyncSender},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub enum Command {
    Reset {
        id: u64,
        config: Box<Config>,
        run: bool,
        speed: f64,
    },
    Run(f64),
    Pause,
    Step,
    Shutdown,
}
pub enum Event {
    Started {
        id: u64,
        path: PathBuf,
    },
    Samples {
        id: u64,
        frames: Vec<Frame>,
    },
    State {
        id: u64,
        running: bool,
        finished: bool,
    },
    Error {
        id: u64,
        message: String,
    },
}
pub struct Worker {
    commands: Sender<Command>,
    events: Option<Receiver<Event>>,
    thread: Option<JoinHandle<()>>,
}
impl Worker {
    pub fn spawn(directory: PathBuf) -> Result<Self, String> {
        let (tx, rx) = mpsc::channel();
        let (out, events) = mpsc::sync_channel(4);
        let thread = thread::Builder::new()
            .name("foc-simulation".into())
            .spawn(move || {
                Runner {
                    directory,
                    out,
                    engine: None,
                    recorder: None,
                    id: 0,
                    running: false,
                    speed: 1.0,
                    epoch: Instant::now(),
                    origin: 0.0,
                    last_flush: Instant::now(),
                }
                .run(rx)
            })
            .map_err(|e| format!("无法启动仿真线程：{e}"))?;
        Ok(Self {
            commands: tx,
            events: Some(events),
            thread: Some(thread),
        })
    }
    pub fn send(&self, command: Command) -> Result<(), String> {
        self.commands
            .send(command)
            .map_err(|_| "仿真线程已退出。".into())
    }
    pub fn poll(&self) -> Vec<Event> {
        self.events
            .as_ref()
            .map(|rx| rx.try_iter().collect())
            .unwrap_or_default()
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Shutdown);
        // Release bounded-channel backpressure before joining, including when a window closes mid-run.
        self.events.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
struct Runner {
    directory: PathBuf,
    out: SyncSender<Event>,
    engine: Option<Engine>,
    recorder: Option<Recorder>,
    id: u64,
    running: bool,
    speed: f64,
    epoch: Instant,
    origin: f64,
    last_flush: Instant,
}
impl Runner {
    fn run(mut self, rx: Receiver<Command>) {
        loop {
            if !self.running {
                let Ok(command) = rx.recv() else {
                    break;
                };
                if !self.command(command) {
                    break;
                }
                continue;
            }
            let mut stop = false;
            for command in rx.try_iter() {
                if !self.command(command) {
                    stop = true;
                    break;
                }
            }
            if stop {
                break;
            }
            if !self.running {
                continue;
            }
            let desired = self.origin + self.epoch.elapsed().as_secs_f64() * self.speed;
            if self.engine.as_ref().is_some_and(|e| e.time() >= desired) {
                if let Ok(command) = rx.recv_timeout(Duration::from_millis(2))
                    && !self.command(command)
                {
                    break;
                }
                continue;
            }
            if let Err(message) = self.advance(desired, 512)
                && !self.error(message)
            {
                break;
            }
        }
        if let Some(r) = &mut self.recorder {
            let _ = r.flush();
        }
    }
    fn emit(&self, event: Event) -> bool {
        self.out.send(event).is_ok()
    }
    fn state(&self) -> bool {
        self.emit(Event::State {
            id: self.id,
            running: self.running,
            finished: self.engine.as_ref().is_some_and(Engine::finished),
        })
    }
    fn error(&mut self, message: String) -> bool {
        self.running = false;
        let flush_error = self.recorder.as_mut().and_then(|r| r.flush().err());
        self.emit(Event::Error {
            id: self.id,
            message: flush_error.map_or(message.clone(), |e| format!("{message}\n{e}")),
        })
    }
    fn rebase(&mut self, speed: f64) {
        self.speed = if speed.is_finite() {
            speed.clamp(0.01, 10.0)
        } else {
            1.0
        };
        self.epoch = Instant::now();
        self.origin = self.engine.as_ref().map_or(0.0, Engine::time);
    }
    fn command(&mut self, command: Command) -> bool {
        let result = (|| -> Result<bool, String> {
            match command {
                Command::Shutdown => return Ok(false),
                Command::Reset {
                    id,
                    config,
                    run,
                    speed,
                } => {
                    self.running = false;
                    // Flush the old run before changing generation; report a failure to the new request.
                    self.id = id;
                    if let Some(r) = &mut self.recorder {
                        r.flush()?;
                    }
                    self.engine = None;
                    self.recorder = None;
                    let engine = Engine::new(*config)?;
                    let mut recorder = Recorder::create(&self.directory, &engine.config)?;
                    let frame = engine.frame();
                    recorder.append(std::slice::from_ref(&frame))?;
                    recorder.flush()?;
                    let path = recorder.path.clone();
                    self.engine = Some(engine);
                    self.recorder = Some(recorder);
                    self.rebase(speed);
                    self.running = run;
                    if !self.emit(Event::Started { id, path })
                        || !self.emit(Event::Samples {
                            id,
                            frames: vec![frame],
                        })
                    {
                        return Ok(false);
                    }
                }
                Command::Run(speed) => {
                    self.rebase(speed);
                    self.running = self.engine.as_ref().is_some_and(|e| !e.finished());
                }
                Command::Pause => {
                    self.running = false;
                    if let Some(r) = &mut self.recorder {
                        r.flush()?;
                    }
                }
                Command::Step => {
                    self.running = false;
                    if self.engine.is_some() {
                        self.advance(f64::INFINITY, 1)?;
                    }
                    if let Some(r) = &mut self.recorder {
                        r.flush()?;
                    }
                }
            }
            Ok(self.state())
        })();
        match result {
            Ok(keep) => keep,
            Err(message) => self.error(message),
        }
    }
    fn advance(&mut self, desired: f64, limit: usize) -> Result<(), String> {
        let Some(engine) = &mut self.engine else {
            return Ok(());
        };
        let mut frames = Vec::with_capacity(limit);
        for _ in 0..limit {
            if engine.finished() || engine.time() >= desired {
                break;
            }
            frames.push(engine.advance()?);
        }
        let finished = engine.finished();
        if let Some(r) = &mut self.recorder {
            r.append(&frames)?;
            if finished || self.last_flush.elapsed() > Duration::from_millis(100) {
                r.flush()?;
                self.last_flush = Instant::now();
            }
        }
        if !frames.is_empty()
            && !self.emit(Event::Samples {
                id: self.id,
                frames,
            })
        {
            return Err("仿真窗口已关闭。".into());
        }
        if finished {
            self.running = false;
            self.state();
        }
        Ok(())
    }
}
