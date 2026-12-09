use abd_core::sound::{Playback, Song};
use std::{io::Read, path::Path, sync::mpsc};

type LoadResult = Result<Option<(String, Song)>, String>;

pub(crate) struct PianoView {
    pub start_s: f64,
    pub span_s: f64,
    pub follow: bool,
    pub dragging: bool,
    pub visible: bool,
}

impl Default for PianoView {
    fn default() -> Self {
        Self { start_s: 0.0, span_s: 16.0, follow: true, dragging: false, visible: false }
    }
}

pub(crate) struct Editor {
    pub injection: abd_core::sound::Injection,
    pub synthesis: abd_core::sound::Synthesis,
    pub roll: PianoView,
    pub name: String,
    pub song: Option<Song>,
    pub track: usize,
    pub amplitude_a: f64,
    pub transpose: f32,
    pub rate: f32,
    pub volume: f32,
    pub position_us: u64,
    pub error: Option<String>,
    was_playing: bool,
    stopping: bool,
    pending: Option<mpsc::Receiver<LoadResult>>,
}

impl Default for Editor {
    fn default() -> Self {
        let mut editor = Self { name: String::new(), song: None, track: 0, amplitude_a: 0.25,
            synthesis: Default::default(), injection: Default::default(), roll: Default::default(),
            transpose: 0.0, rate: 1.0, volume: 1.0, position_us: 0, error: None,
            was_playing: false, stopping: false, pending: None };
        editor.select_demo();
        editor
    }
}

impl Editor {
    pub fn select_demo(&mut self) {
        if self.loading() { return; }
        match Song::parse(include_bytes!("../../assets/midi/nokia.mid")) {
            Ok(song) => self.set_song("Nokia 经典铃声".into(), song),
            Err(error) => self.error = Some(error),
        }
    }

    fn set_song(&mut self, name: String, song: Song) {
        self.name = name;
        self.reset_position();
        self.track = song.tracks.iter().position(|track| !track.segments.is_empty()).unwrap_or(0);
        self.song = Some(song);
        self.error = None;
    }

    pub fn loading(&self) -> bool { self.pending.is_some() }

    pub fn stopping(&self) -> bool { self.stopping }

    pub fn sync_playback(&mut self, status: Option<&abd_core::sound::Status>) {
        match status {
            Some(status) if !self.stopping => self.position_us = status.elapsed_us,
            None => {
                if self.was_playing || self.stopping { self.position_us = 0; }
                self.stopping = false;
            }
            _ => {}
        }
        self.was_playing = status.is_some();
    }

    pub fn reset_position(&mut self) {
        self.position_us = 0;
        self.roll.start_s = 0.0;
        self.stopping = self.was_playing;
    }

    pub fn select_file(&mut self) {
        if self.loading() { return; }
        let (tx, rx) = mpsc::sync_channel(1);
        self.error = None;
        match std::thread::Builder::new().name("midi-file".into()).spawn(move || {
            let result = rfd::FileDialog::new()
                .set_title("选择 MIDI 文件")
                .add_filter("MIDI", &["mid", "midi"])
                .pick_file()
                .map(|path| read_song(&path))
                .transpose();
            let _ = tx.send(result);
        }) {
            Ok(_) => self.pending = Some(rx),
            Err(error) => self.error = Some(format!("无法打开 MIDI 文件选择框：{error}")),
        }
    }

    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.pending else { return false; };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => Err("MIDI 文件读取已中断。".into()),
        };
        self.pending = None;
        match result {
            Ok(Some((name, song))) => {
                self.set_song(name, song);
                true
            }
            Ok(None) => false,
            Err(error) => {
                self.error = Some(error);
                false
            }
        }
    }

    pub fn playback(&self) -> Result<Playback, String> {
        let track = self.song.as_ref().and_then(|song| song.tracks.get(self.track)).ok_or("请选择 MIDI 文件和轨道。")?.clone();
        let playback = Playback { synthesis: self.synthesis, injection: self.injection, name: self.name.clone(), track, amplitude_a: self.amplitude_a as f32,
            transpose: self.transpose.round() as i8, rate: self.rate as f64, volume: self.volume };
        playback.validate()?;
        Ok(playback)
    }
}

fn read_song(path: &Path) -> Result<(String, Song), String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path).map_err(|error| error.to_string())?
        .take(16 * 1024 * 1024 + 1).read_to_end(&mut bytes).map_err(|error| error.to_string())?;
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    Ok((name, Song::parse(&bytes)?))
}
