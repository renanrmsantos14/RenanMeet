#![cfg_attr(windows, windows_subsystem = "windows")]
//! RenanMeet (desktop): grava, mostra a reunião e chama o processamento em outro processo,
//! para que a RAM da análise seja devolvida ao sistema assim que ela termina.

#[cfg(feature = "bench")]
mod bench;
mod player;
mod splash;
mod sys;
mod trace;
mod tray;

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::process::{Child, Command};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use meet_core::audio::decode::{load_16k, Channel};
use meet_core::audio::recorder::{Mode, Recorder, RecorderConfig};
use meet_core::clock::br_datetime;
use meet_core::db::{Db, Meeting, Minutes, Segment, Speaker, Stage};
use meet_core::export::{self, Full};
use meet_core::paths::{data_dir, db_path, meeting_dir, models_dir};
use meet_core::pipeline::{self, ProcessConfig, Step};
use meet_core::voice::analyze::enroll_embedding;
use meet_core::voice::sherpa::SherpaPaths;
use meet_core::voice::store::VoiceStore;
use meet_core::update::{self, Updater};
use meet_core::{models, secrets};
use slint::{Color, ComponentHandle, Model, ModelRc, SharedString, VecModel, Weak};

slint::include_modules!();

const VERSION: &str = env!("CARGO_PKG_VERSION");
const STAMP: &str = env!("RM_STAMP");
const ENROLL_SECS: u64 = 20;
const LGPD: &str = "Esta reunião está sendo gravada e transcrita para gerar a ata. O áudio e o texto ficam guardados no computador de quem está gravando. Se alguém não concordar, é só avisar: a gravação é interrompida.";
const PALETTE: [(u8, u8, u8); 6] = [(79, 140, 255), (48, 164, 108), (245, 166, 35), (229, 72, 77), (155, 114, 255), (0, 184, 212)];

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("process") {
        return process_headless(args.get(2).ok_or_else(|| anyhow!("uso: renanmeet process <id>"))?);
    }
    if args.get(1).map(String::as_str) == Some(splash::ARG) {
        return splash::run(&args);
    }
    #[cfg(feature = "bench")]
    if args.get(1).map(String::as_str) == Some("bench") {
        return bench::run();
    }
    run_ui()
}

// ---------- processamento (outro processo) ----------

fn progress_key(id: &str) -> String {
    format!("progress:{id}")
}

fn process_headless(id: &str) -> Result<()> {
    let mut db = Db::open(&db_path())?;
    let res = (|| -> Result<()> {
        let key = secrets::groq_key()?.ok_or_else(|| anyhow!("falta a chave da Groq (Ajustes)"))?;
        let note = |t: &str| {
            let _ = Db::open(&db_path()).and_then(|d| d.set_setting(&progress_key(id), t));
        };
        let mut last = 0;
        models::ensure(&models_dir(), |name, done, total| {
            let pct = if total > 0 { done * 100 / total } else { 0 };
            if pct != last {
                last = pct;
                note(&format!("baixando {name} {pct}%"));
            }
        })?;
        let mut cfg = ProcessConfig::new(key);
        if let Some(t) = db.setting("voice_threshold")?.and_then(|s| s.parse::<f32>().ok()) {
            cfg.analyze.voice_threshold = t;
        }
        let voices = VoiceStore::open(&db_path())?;
        pipeline::process(&mut db, id, &cfg, &voices, &SherpaPaths::locate()?, |s| {
            note(&match s {
                Step::Loading => "carregando áudio".into(),
                Step::Transcribing(d, t) => format!("transcrevendo {d}/{t}"),
                Step::Minutes(d, t) => format!("escrevendo a ata {d}/{t}"),
                Step::Saving => "salvando".into(),
            })
        })
    })();
    let _ = db.set_setting(&progress_key(id), "");
    if let Err(e) = res {
        let _ = db.set_stage(id, Stage::Failed, Some(&format!("{e:#}")));
        return Err(e);
    }
    Ok(())
}

// ---------- estado da interface ----------

struct Current {
    meeting: Meeting,
    segments: Vec<Segment>,
    speakers: Vec<Speaker>,
    minutes: Option<Minutes>,
}

enum Msg {
    /// arquivos escolhidos no seletor (vazio = cancelou)
    Picked(Vec<PathBuf>),
    Importing(usize),
    Imported(Result<Meeting, String>),
    Enrolled(Result<(), String>),
    UpdateChecked { manual: bool, res: Result<Option<update::Release>, String> },
    UpdateReady(Result<std::path::PathBuf, String>),
    /// primeiros segundos do áudio convertidos para o player (fora da thread da interface), ou falha antes disso
    AudioReady { conv: Arc<player::Conversion>, res: Result<(), String> },
    /// a conversão falhou depois de já liberar o play
    AudioFailed { conv: Arc<player::Conversion>, error: String },
    /// "abrir com o sistema" lido fora da thread da interface (no Windows é um `reg query`)
    Autostart(bool),
}

struct Active {
    rec: Recorder,
    id: String,
}

struct Enroll {
    rec: Recorder,
    path: std::path::PathBuf,
    started: Instant,
}

struct Ctx {
    ui: Weak<App>,
    db: Db,
    voices: VoiceStore,
    rec: Option<Active>,
    enroll: Option<Enroll>,
    player: player::Player,
    player_id: Option<String>,
    /// reunião cujo áudio está sendo preparado e o que fazer quando ficar pronto: (posição, tocar?)
    audio_loading: Option<(String, Arc<player::Conversion>)>,
    audio_pending: Option<(f64, bool)>,
    children: HashMap<String, Child>,
    /// importadas esperando a vez de processar (uma por vez: cada processo usa centenas de MB)
    process_queue: VecDeque<String>,
    /// áudios soltos ou escolhidos, esperando o diálogo de importação
    import_files: Vec<PathBuf>,
    cur: Option<Current>,
    lines: Rc<VecModel<Line>>,
    meetings: Rc<VecModel<MeetingRow>>,
    active_line: Option<usize>,
    toast_until: Option<Instant>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    tick: u32,
    tray: Option<tray::Tray>,
    quitting: bool,
    update: Option<update::Release>,
    next_update_check: Instant,
    restart_exe: Option<std::path::PathBuf>,
    checking: bool,
}

use meet_core::export::duration_text;
use meet_core::minutes::mmss as fmt_time;

fn file_names(paths: &[PathBuf]) -> String {
    paths.iter().map(|p| p.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()).collect::<Vec<_>>().join(", ")
}

fn color(i: i64) -> Color {
    let (r, g, b) = PALETTE[(i.max(0) as usize) % PALETTE.len()];
    Color::from_rgb_u8(r, g, b)
}

impl Ctx {
    fn ui(&self) -> App {
        self.ui.upgrade().expect("a janela existe enquanto o app roda")
    }

    fn toast(&mut self, text: &str) {
        self.ui().set_toast(text.into());
        self.toast_until = Some(Instant::now() + Duration::from_secs(4));
    }

    fn progress(&self, id: &str) -> String {
        self.db.setting(&progress_key(id)).ok().flatten().unwrap_or_default()
    }

    fn row(&self, m: &Meeting, snippet: Option<&str>) -> MeetingRow {
        let (status, busy, failed) = match m.stage {
            Stage::Recording => ("gravando".to_string(), true, false),
            Stage::Recorded => ("na fila".to_string(), false, false),
            Stage::Processing => {
                let p = self.progress(&m.id);
                (if p.is_empty() { "processando".into() } else { p }, true, false)
            }
            Stage::Done => (String::new(), false, false),
            Stage::Failed => ("falhou".to_string(), false, true),
        };
        let meta = match snippet {
            Some(s) => s.to_string(),
            None => format!("{} · {}", br_datetime(&m.started_at), duration_text(m.duration_secs)),
        };
        MeetingRow { id: (&m.id).into(), title: (&m.title).into(), meta: meta.into(), status: status.into(), busy, failed }
    }

    fn refresh_list(&mut self) {
        let q = self.ui().get_query().to_string();
        let rows: Result<Vec<MeetingRow>> = if q.trim().is_empty() {
            self.db.meetings().map(|ms| ms.iter().map(|m| self.row(m, None)).collect())
        } else {
            self.db.search(q.trim(), 50).map(|hits| {
                hits.into_iter()
                    .filter_map(|h| self.db.meeting(&h.meeting_id).ok().map(|m| self.row(&m, Some(&h.snippet.replace('\n', " ")))))
                    .collect()
            })
        };
        let rows = match rows {
            Ok(r) => {
                self.ui().set_list_error("".into());
                r
            }
            Err(e) => {
                self.ui().set_list_error(format!("Não consegui ler as reuniões: {e:#}").into());
                Vec::new()
            }
        };
        // atualiza no lugar: durante o processamento isto roda a cada segundo e só o status muda
        let model = &self.meetings;
        if model.row_count() == rows.len() {
            for (i, r) in rows.into_iter().enumerate() {
                if model.row_data(i).as_ref() != Some(&r) {
                    model.set_row_data(i, r);
                }
            }
        } else {
            model.set_vec(rows);
        }
    }

    fn select(&mut self, id: &str) {
        self.ui().set_view("reuniao".into());
        self.ui().set_selected_id(id.into());
        self.ui().set_rename_cluster(-1);
        self.load_current(id);
    }

    fn load_current(&mut self, id: &str) {
        let ui = self.ui();
        let Ok(m) = self.db.meeting(id) else {
            self.cur = None;
            ui.set_selected_id("".into());
            return;
        };
        let segments = self.db.segments(id).unwrap_or_default();
        let speakers = self.db.speakers(id).unwrap_or_default();
        let minutes = self.db.minutes(id).ok().flatten();
        if self.player_id.as_deref() != Some(id) {
            self.player.unload();
            self.player_id = None;
        }
        if !self.loading(id) {
            self.cancel_loading();
        }
        ui.set_d_title((&m.title).into());
        ui.set_d_meta(format!("{} · {}{}", br_datetime(&m.started_at), duration_text(m.duration_secs), if m.mode == "presencial" { " · presencial" } else { "" }).into());
        let (status, busy, failed) = match m.stage {
            Stage::Done => (m.error.clone().map(|e| format!("Pronta, mas a ata falhou: {e}")).unwrap_or_default(), false, m.error.is_some()),
            Stage::Failed => (format!("Falhou: {}", m.error.clone().unwrap_or_default()), false, true),
            Stage::Processing => (format!("Processando… {}", self.progress(id)), true, false),
            Stage::Recording => ("Gravando…".into(), true, false),
            Stage::Recorded => ("Gravada, ainda não processada.".into(), false, false),
        };
        ui.set_d_status(status.into());
        ui.set_d_busy(busy);
        ui.set_d_failed(failed);
        let has_audio = m.audio_path.as_deref().map(|p| std::path::Path::new(p).exists()).unwrap_or(false) && !busy;
        ui.set_has_audio(has_audio);
        if !has_audio {
            // o player some da tela (reprocessando): não deixa o áudio tocando sem controles
            self.drop_audio();
        }
        ui.set_audio_loading(self.loading(id));
        ui.set_dur(m.duration_secs as f32);
        ui.set_dur_text(fmt_time(m.duration_secs).into());
        ui.set_pos(0.0);
        ui.set_pos_text("00:00".into());
        ui.set_playing(false);

        let name = |c: Option<i64>| {
            c.and_then(|c| speakers.iter().find(|s| s.cluster == c)).map(Speaker::label).unwrap_or_else(|| "—".into())
        };
        self.lines.set_vec(
            segments
                .iter()
                .map(|s| Line {
                    start: s.start as f32,
                    time: fmt_time(s.start).into(),
                    speaker: name(s.cluster).into(),
                    text: (&s.text).into(),
                    color: color(s.cluster.unwrap_or(0)),
                    active: false,
                })
                .collect::<Vec<_>>(),
        );
        self.active_line = None;
        ui.set_active_line(-1);
        ui.set_lines(ModelRc::from(self.lines.clone()));
        ui.set_speakers(ModelRc::new(VecModel::from(
            speakers
                .iter()
                .map(|s| SpeakerRow {
                    cluster: s.cluster as i32,
                    name: s.label().into(),
                    detail: format!("{} de fala{}", fmt_time(s.seconds), if s.voice_id.is_some() { " · voz salva" } else { "" }).into(),
                    color: color(s.cluster),
                })
                .collect::<Vec<_>>(),
        )));
        self.show_minutes(minutes.as_ref());
        self.cur = Some(Current { meeting: m, segments, speakers, minutes });
    }

    fn show_minutes(&self, minutes: Option<&Minutes>) {
        let ui = self.ui();
        match minutes {
            Some(mi) => {
                ui.set_d_summary((&mi.summary).into());
                ui.set_d_decisions(strings(&mi.decisions));
                ui.set_d_open(strings(&mi.open_points));
                ui.set_d_gaps(ModelRc::new(VecModel::from(
                    mi.gaps
                        .iter()
                        .map(|g| GapRow {
                            kind: g.kind.label().into(),
                            text: (&g.text).into(),
                            time: g.at.map(fmt_time).unwrap_or_default().into(),
                            at: g.at.map_or(-1.0, |t| t as f32),
                        })
                        .collect::<Vec<_>>(),
                )));
                ui.set_d_tasks(ModelRc::new(VecModel::from(
                    mi.tasks
                        .iter()
                        .map(|t| TaskRow {
                            text: (&t.text).into(),
                            who: [t.assignee.clone(), t.due.as_ref().map(|d| format!("até {d}"))].into_iter().flatten().collect::<Vec<_>>().join(" · ").into(),
                            done: t.done,
                        })
                        .collect::<Vec<_>>(),
                )));
            }
            None => {
                ui.set_d_summary("".into());
                ui.set_d_decisions(strings(&[]));
                ui.set_d_open(strings(&[]));
                ui.set_d_gaps(ModelRc::new(VecModel::from(Vec::<GapRow>::new())));
                ui.set_d_tasks(ModelRc::new(VecModel::from(Vec::<TaskRow>::new())));
            }
        }
    }

    fn start_process(&mut self, id: &str) {
        if secrets::groq_key().ok().flatten().is_none() {
            self.toast("Falta a chave da Groq: coloque em Ajustes.");
            return;
        }
        if self.children.contains_key(id) {
            return;
        }
        let spawned = std::env::current_exe().map_err(anyhow::Error::from).and_then(|exe| Command::new(exe).args(["process", id]).spawn().map_err(Into::into));
        match spawned {
            Ok(child) => {
                let _ = self.db.set_stage(id, Stage::Processing, None);
                self.children.insert(id.into(), child);
            }
            Err(e) => self.toast(&format!("Não consegui processar: {e}")),
        }
        self.refresh_list();
        if self.cur.as_ref().map(|c| c.meeting.id.as_str()) == Some(id) {
            self.load_current(id);
        }
    }

    /// Junta áudios (do seletor ou soltos na janela) e abre o diálogo que pergunta o modo.
    fn add_import(&mut self, paths: Vec<PathBuf>) {
        let (ok, skipped): (Vec<_>, Vec<_>) = paths.into_iter().partition(|p| sys::is_audio(p));
        if !skipped.is_empty() {
            self.toast(&format!("Ignorado (não é áudio): {}", file_names(&skipped)));
        }
        for p in ok {
            if !self.import_files.contains(&p) {
                self.import_files.push(p);
            }
        }
        if self.import_files.is_empty() {
            return;
        }
        let ui = self.ui();
        let n = self.import_files.len();
        ui.set_imp_title(if n == 1 { "Importar áudio".to_string() } else { format!("Importar {n} áudios") }.into());
        ui.set_imp_files(file_names(&self.import_files).into());
        if !ui.get_imp_dialog() {
            ui.set_imp_people("".into());
            ui.set_imp_dialog(true);
        }
    }

    fn confirm_import(&mut self) {
        let ui = self.ui();
        ui.set_imp_dialog(false);
        let files = std::mem::take(&mut self.import_files);
        let mode = if ui.get_imp_online() { "online" } else { "presencial" };
        let people = ui.get_imp_people().trim().parse::<u32>().ok().filter(|n| *n >= 1);
        let tx = self.tx.clone();
        let _ = tx.send(Msg::Importing(files.len()));
        // em fila, fora da thread da interface: converter 1 h de áudio leva segundos
        std::thread::spawn(move || {
            for path in files {
                let r = Db::open(&db_path()).and_then(|db| pipeline::import(&db, &path, mode, None, people));
                let _ = tx.send(Msg::Imported(r.map_err(|e| format!("{e:#}"))));
            }
        });
    }

    /// Processa já, ou entra na fila se outra reunião estiver processando.
    fn queue_process(&mut self, id: &str) {
        if self.children.is_empty() {
            self.start_process(id);
        } else {
            self.process_queue.push_back(id.into());
        }
    }

    fn tray_recording(&self, on: bool) {
        if let Some(t) = &self.tray {
            t.set_recording(on);
        }
    }

    fn open_record(&mut self) {
        let ui = self.ui();
        ui.set_rec_error("".into());
        ui.set_rec_dialog(true);
    }

    fn start_record(&mut self) {
        let ui = self.ui();
        let online = ui.get_rec_online();
        let people = ui.get_rec_people().trim().parse::<u32>().ok().filter(|n| *n >= 1);
        let m = match pipeline::new_meeting(&self.db, if online { "online" } else { "presencial" }, None, people) {
            Ok(m) => m,
            Err(e) => return ui.set_rec_error(format!("{e:#}").into()),
        };
        let out = std::path::PathBuf::from(m.audio_path.clone().unwrap_or_default());
        match Recorder::start(RecorderConfig { mode: if online { Mode::Online } else { Mode::InPerson }, out, mic_device: None, system_device: None }) {
            Ok(rec) => {
                self.rec = Some(Active { rec, id: m.id.clone() });
                ui.set_rec_dialog(false);
                ui.set_recording(true);
                self.tray_recording(true);
                ui.set_rec_online(online);
                self.refresh_list();
            }
            Err(e) => {
                let _ = self.db.delete_meeting(&m.id);
                let _ = std::fs::remove_dir_all(meeting_dir(&m.id));
                ui.set_rec_error(format!("{e:#}").into());
            }
        }
    }

    fn stop_record(&mut self) {
        let Some(a) = self.rec.take() else { return };
        self.ui().set_recording(false);
        self.tray_recording(false);
        match a.rec.stop() {
            Ok(st) => {
                let path = meeting_dir(&a.id).join("audio.opus");
                let _ = self.db.finish_recording(&a.id, st.seconds, &path.to_string_lossy());
                self.toast(&format!("Gravação salva ({}).", duration_text(st.seconds)));
                if !self.quitting {
                    self.start_process(&a.id);
                }
                self.select(&a.id);
            }
            Err(e) => {
                let _ = self.db.set_stage(&a.id, Stage::Failed, Some(&format!("{e:#}")));
                self.toast(&format!("A gravação falhou: {e:#}"));
            }
        }
        self.refresh_list();
    }

    fn audio_ready(&self) -> bool {
        self.player_id.is_some() && self.player_id.as_ref() == self.cur.as_ref().map(|c| &c.meeting.id)
    }

    fn loading(&self, id: &str) -> bool {
        self.audio_loading.as_ref().is_some_and(|(l, _)| l == id)
    }

    fn cancel_loading(&mut self) {
        if let Some((_, conv)) = self.audio_loading.take() {
            conv.cancel();
        }
        self.audio_pending = None;
        self.ui().set_audio_loading(false);
    }

    /// Solta o player e interrompe qualquer conversão em andamento.
    fn drop_audio(&mut self) {
        self.cancel_loading();
        self.player.unload();
        self.player_id = None;
    }

    /// Converte o áudio em outra thread, em blocos: o play libera nos primeiros segundos; `then` diz onde parar ou tocar.
    fn prepare_audio(&mut self, then: (f64, bool)) {
        let Some(cur) = &self.cur else { return };
        let Some(audio) = cur.meeting.audio_path.clone() else { return };
        // sem player na tela (reprocessando, áudio ausente): não converte um áudio que seria descartado
        if !self.ui().get_has_audio() {
            return;
        }
        let id = cur.meeting.id.clone();
        if self.loading(&id) {
            self.audio_pending = Some(then);
            return;
        }
        self.drop_audio();
        self.audio_pending = Some(then);
        let tmp = data_dir().join("tmp");
        // um arquivo por preparo: um preparo antigo da mesma reunião não sobrescreve nem apaga o novo
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let conv = player::Conversion::new(tmp.join(format!("play-{}-{seq}.raw", std::process::id())));
        self.audio_loading = Some((id, conv.clone()));
        self.ui().set_audio_loading(true);
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = std::fs::create_dir_all(tmp);
            let mut told = false;
            let res = conv.run(std::path::Path::new(&audio), || {
                told = true;
                let _ = tx.send(Msg::AudioReady { conv: conv.clone(), res: Ok(()) });
            });
            if let Err(e) = res {
                let error = format!("{e:#}");
                let msg = if told { Msg::AudioFailed { conv, error } } else { Msg::AudioReady { conv, res: Err(error) } };
                let _ = tx.send(msg);
            }
        });
    }

    fn audio_prepared(&mut self, conv: Arc<player::Conversion>, res: Result<(), String>) {
        // preparo já descartado (trocou de reunião, apagou, reprocessou)
        let id = match self.audio_loading.take() {
            Some((id, c)) if Arc::ptr_eq(&c, &conv) => id,
            other => {
                self.audio_loading = other;
                return;
            }
        };
        self.ui().set_audio_loading(false);
        let pending = self.audio_pending.take();
        let Some(saved) = self.cur.as_ref().filter(|c| c.meeting.id == id && self.ui().get_has_audio()).map(|c| c.meeting.duration_secs) else {
            conv.cancel();
            return;
        };
        if let Err(e) = res {
            conv.cancel();
            return self.toast(&format!("Não consegui abrir o áudio: {e}"));
        }
        self.player.attach(conv, saved);
        self.player_id = Some(id);
        let r = match pending {
            Some((pos, true)) => self.player.play_from(pos),
            Some((pos, false)) => self.player.seek(pos),
            None => Ok(()),
        };
        if let Err(e) = r {
            self.toast(&format!("{e:#}"));
        }
    }

    fn toggle_play(&mut self) {
        if !self.audio_ready() {
            let pos = self.ui().get_pos() as f64;
            return self.prepare_audio((pos, true));
        }
        if self.player.playing() {
            self.player.pause();
        } else {
            let from = self.player.position();
            if let Err(e) = self.player.play_from(from) {
                self.toast(&format!("{e:#}"));
            }
        }
    }

    fn seek(&mut self, secs: f64) {
        if !self.audio_ready() {
            let play = self.audio_pending.map(|(_, p)| p).unwrap_or(false);
            return self.prepare_audio((secs, play));
        }
        if let Err(e) = self.player.seek(secs) {
            self.toast(&format!("{e:#}"));
        }
    }

    fn seek_line(&mut self, secs: f64) {
        if !self.audio_ready() {
            return self.prepare_audio((secs, true));
        }
        self.seek(secs);
        if !self.player.playing() {
            self.toggle_play();
        }
    }

    fn voices_view(&mut self) {
        let rows: Vec<VoiceRow> = self
            .voices
            .list()
            .unwrap_or_default()
            .into_iter()
            .map(|v| VoiceRow { id: v.id as i32, name: (&v.name).into(), detail: format!("{} de fala{}", fmt_time(v.seconds as f64), if v.is_owner { " · você" } else { "" }).into() })
            .collect();
        let ui = self.ui();
        ui.set_voices(ModelRc::new(VecModel::from(rows)));
        ui.set_voice_edit_id(-1);
        ui.set_voice_merge_from(-1);
    }

    fn settings_view(&mut self) {
        let ui = self.ui();
        let t = Instant::now();
        let key = secrets::groq_key();
        trace::step("leu a chave no cofre", t);
        ui.set_has_key(matches!(key, Ok(Some(_))));
        ui.set_key_state(match key {
            Ok(Some(k)) => format!("Chave salva: {}.", secrets::mask(&k)),
            Ok(None) => "Nenhuma chave salva ainda.".into(),
            Err(e) => format!("Cofre indisponível: {e}"),
        }.into());
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let t = Instant::now();
            let on = sys::autostart_enabled();
            trace::step("leu abrir com o sistema (fora da interface)", t);
            let _ = tx.send(Msg::Autostart(on));
        });
        ui.set_cfg_hotkey(match &self.tray {
            Some(t) if t.hotkey_ok => format!("Atalho global: {} (começa ou para a gravação). Fechar a janela mantém o app na bandeja.", tray::HOTKEY_TEXT),
            Some(_) => "Atalho global indisponível neste sistema. Fechar a janela mantém o app na bandeja.".into(),
            None => "Sem bandeja neste sistema: fechar a janela encerra o app.".into(),
        }.into());
        ui.set_cfg_dark(self.db.setting("dark").ok().flatten().as_deref() != Some("0"));
        ui.set_cfg_threshold(self.db.setting("voice_threshold").ok().flatten().unwrap_or_else(|| "0.50".into()).into());
    }

    fn start_enroll(&mut self) {
        if self.enroll.is_some() || self.rec.is_some() {
            return;
        }
        let path = data_dir().join("tmp").join(format!("cadastro-{}.opus", std::process::id()));
        let _ = std::fs::create_dir_all(path.parent().unwrap());
        match Recorder::start(RecorderConfig { mode: Mode::InPerson, out: path.clone(), mic_device: None, system_device: None }) {
            Ok(rec) => self.enroll = Some(Enroll { rec, path, started: Instant::now() }),
            Err(e) => self.ui().set_enroll_state(format!("{e:#}").into()),
        }
    }

    fn finish_enroll(&mut self) {
        let Some(e) = self.enroll.take() else { return };
        self.ui().set_enroll_state("Analisando a sua voz…".into());
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let r = (|| -> Result<()> {
                e.rec.stop()?;
                models::ensure(&models_dir(), |_, _, _| {})?;
                let pcm = load_16k(&e.path, Channel::Mix)?;
                let _ = std::fs::remove_file(&e.path);
                let (emb, secs) = enroll_embedding(&SherpaPaths::locate()?, &pcm)?;
                if secs < 8.0 {
                    return Err(anyhow!("só deu para ouvir {secs:.0} s de fala: tente de novo, falando mais perto do microfone"));
                }
                VoiceStore::open(&db_path())?.add("Minha voz", &emb, secs, true)?;
                Ok(())
            })();
            let _ = tx.send(Msg::Enrolled(r.map_err(|e| format!("{e:#}"))));
        });
    }

    fn update_blocked(&self) -> bool {
        self.rec.is_some() || self.enroll.is_some() || !self.children.is_empty()
    }

    fn check_update(&mut self, manual: bool) {
        if self.checking {
            return;
        }
        self.checking = true;
        self.next_update_check = Instant::now() + Duration::from_secs(6 * 3600);
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let res = Updater::new().latest(VERSION).map_err(|e| format!("{e:#}"));
            let _ = tx.send(Msg::UpdateChecked { manual, res });
        });
    }

    fn apply_update(&mut self) {
        let Some(rel) = self.update.clone() else { return };
        if self.update_blocked() {
            return self.toast("Termine a gravação e o processamento antes de atualizar.");
        }
        self.ui().set_update_busy(true);
        // popup animado no lugar da janela até a versão nova abrir (sem ele, a janela fica e mostra "atualizando")
        let v = rel.version.clone();
        splash::set_state(&format!("Baixando a v{v} · 0%"), Some(0.0));
        if splash::launch().is_some() {
            let _ = self.ui().hide();
        } else {
            splash::clear();
        }
        let (tx, dir) = (self.tx.clone(), data_dir().join("tmp"));
        std::thread::spawn(move || {
            let mut last = 0;
            let r = Updater::new()
                .download_with(&rel, &dir, |done, total| {
                    let pct = (done * 100).checked_div(total).unwrap_or(0).min(100);
                    if pct != last {
                        last = pct;
                        splash::set_state(&format!("Baixando a v{v} · {pct}%"), Some(pct as f32 / 100.0));
                    }
                })
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(Msg::UpdateReady(r));
        });
    }

    fn poll(&mut self) {
        self.tick += 1;
        let ui = self.ui();
        if self.toast_until.map(|t| Instant::now() > t).unwrap_or(false) {
            ui.set_toast("".into());
            self.toast_until = None;
        }
        if std::fs::remove_file(show_request_path()).is_ok() {
            bring_to_front(&ui);
        }
        for cmd in self.tray.as_ref().map(|t| t.poll()).unwrap_or_default() {
            match cmd {
                tray::Cmd::Show => bring_to_front(&ui),
                tray::Cmd::ToggleRecord if self.rec.is_some() => self.stop_record(),
                tray::Cmd::ToggleRecord => {
                    bring_to_front(&ui);
                    self.open_record();
                }
                tray::Cmd::Quit => {
                    let _ = slint::quit_event_loop();
                }
            }
        }
        if let Some(a) = &self.rec {
            ui.set_rec_time(fmt_time(a.rec.elapsed().as_secs_f64()).into());
            let l = a.rec.levels();
            ui.set_rec_level_mic((l.mic.load(std::sync::atomic::Ordering::Relaxed) as f32 / 1000.0).min(1.0));
            ui.set_rec_level_sys((l.system.load(std::sync::atomic::Ordering::Relaxed) as f32 / 1000.0).min(1.0));
        }
        if let Some(e) = &self.enroll {
            let left = ENROLL_SECS.saturating_sub(e.started.elapsed().as_secs());
            ui.set_enroll_state(format!("Gravando… fale normalmente por mais {left} s").into());
            if left == 0 {
                self.finish_enroll();
            }
        }
        if self.update.is_none() && Instant::now() >= self.next_update_check {
            self.check_update(false);
        }
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Picked(paths) => self.add_import(paths),
                Msg::Importing(n) => self.toast(&if n == 1 { "Importando… (pode levar um pouco)".to_string() } else { format!("Importando {n} áudios… (um por vez)") }),
                Msg::Imported(Ok(m)) => {
                    self.refresh_list();
                    self.queue_process(&m.id);
                    self.select(&m.id);
                }
                Msg::Imported(Err(e)) => self.toast(&format!("Importação falhou: {e}")),
                Msg::UpdateChecked { manual, res } => {
                    self.checking = false;
                    match res {
                    Ok(Some(rel)) => {
                        ui.set_update_text(format!("Versão {} disponível (você tem {VERSION}).\n{}", rel.version, rel.notes).into());
                        ui.set_update_available(true);
                        self.toast(&format!("Nova versão {} disponível: veja em Ajustes.", rel.version));
                        self.update = Some(rel);
                    }
                    Ok(None) => {
                        self.update = None;
                        ui.set_update_available(false);
                        ui.set_update_text(format!("Versão instalada: {VERSION}.").into());
                        if manual {
                            self.toast("Você já está na versão mais recente.");
                        }
                    }
                    Err(e) if manual => self.toast(&format!("Não consegui verificar: {e}")),
                    Err(_) => {}
                    }
                }
                Msg::UpdateReady(r) => {
                    ui.set_update_busy(false);
                    // gravação ou processamento podem ter começado durante o download
                    if self.update_blocked() {
                        if let Ok(p) = &r {
                            let _ = std::fs::remove_file(p);
                        }
                        splash::clear();
                        bring_to_front(&ui);
                        self.toast("Termine a gravação e o processamento antes de atualizar.");
                        continue;
                    }
                    let v = self.update.as_ref().map(|u| u.version.clone()).unwrap_or_default();
                    splash::set_state(&format!("Instalando a v{v}…"), None);
                    match r.map_err(|e| anyhow!(e)).and_then(|p| update::apply(&p)) {
                        Ok(exe) => {
                            splash::set_state(&format!("Abrindo a v{v}…"), None);
                            self.restart_exe = Some(exe);
                            let _ = slint::quit_event_loop();
                        }
                        Err(e) => {
                            splash::clear();
                            bring_to_front(&ui);
                            self.toast(&format!("Atualização falhou: {e:#}"));
                        }
                    }
                }
                Msg::AudioReady { conv, res } => self.audio_prepared(conv, res),
                Msg::AudioFailed { conv, error } => {
                    if !conv.cancelled() {
                        self.toast(&format!("O áudio foi convertido só em parte: {error}"));
                    }
                }
                Msg::Autostart(on) => ui.set_cfg_autostart(on),
                Msg::Enrolled(r) => {
                    ui.set_enroll_state(match r {
                        Ok(()) => "Voz salva como “Minha voz”. Renomeie abaixo.".into(),
                        Err(e) => e,
                    }.into());
                    self.voices_view();
                }
            }
        }
        // processamento em outro processo terminou?
        let done: Vec<String> = self.children.iter_mut().filter_map(|(id, c)| matches!(c.try_wait(), Ok(Some(_)) | Err(_)).then(|| id.clone())).collect();
        for id in &done {
            self.children.remove(id);
        }
        if self.children.is_empty() {
            // apagada ou já processada à mão enquanto esperava: pula
            while let Some(next) = self.process_queue.pop_front() {
                if self.db.meeting(&next).is_ok_and(|m| m.stage == Stage::Recorded) {
                    self.start_process(&next);
                    break;
                }
            }
        }
        // o processo saiu sem fechar a reunião (morto, sem memória, queda): não deixa presa em "processando"
        for id in &done {
            if let Ok(m) = self.db.meeting(id) {
                if m.stage == Stage::Processing {
                    let _ = self.db.set_stage(id, Stage::Failed, Some("o processamento foi interrompido; reprocesse"));
                    let _ = self.db.set_setting(&progress_key(id), "");
                }
            }
        }
        let selected = self.cur.as_ref().map(|c| c.meeting.id.clone());
        if !done.is_empty() || (self.tick % 4 == 0 && !self.children.is_empty()) {
            self.refresh_list();
            if let Some(id) = selected {
                if done.contains(&id) {
                    self.load_current(&id);
                } else if self.children.contains_key(&id) {
                    self.ui().set_d_status(format!("Processando… {}", self.progress(&id)).into());
                }
            }
            for id in &done {
                if let Ok(m) = self.db.meeting(id) {
                    match (m.stage, m.error) {
                        (Stage::Done, None) => self.toast(&format!("Pronta: {}", m.title)),
                        (_, Some(e)) => self.toast(&format!("Problema em “{}”: {e}", m.title)),
                        _ => {}
                    }
                }
            }
        }
        // player
        if self.audio_ready() {
            if let Err(e) = self.player.pump() {
                self.toast(&format!("{e:#}"));
            }
            // esperando a conversão chegar ao ponto pedido: o botão mostra o mesmo estado do preparo
            ui.set_audio_loading(self.player.waiting());
            let playing = self.player.playing();
            let pos = self.player.position();
            ui.set_playing(playing);
            ui.set_pos(pos as f32);
            ui.set_pos_text(fmt_time(pos).into());
            ui.set_dur(self.player.duration() as f32);
            let idx = self.cur.as_ref().and_then(|c| c.segments.iter().rposition(|s| s.start <= pos + 0.05));
            let idx = if playing || pos > 0.0 { idx } else { None };
            if idx != self.active_line {
                for (i, on) in [(self.active_line, false), (idx, true)] {
                    if let Some(i) = i {
                        if let Some(mut l) = self.lines.row_data(i) {
                            l.active = on;
                            self.lines.set_row_data(i, l);
                        }
                    }
                }
                self.active_line = idx;
                ui.set_active_line(idx.map_or(-1, |i| i as i32));
            }
        }
    }

    fn export_md(&mut self) {
        let Some(c) = &self.cur else { return };
        let md = export::markdown(&Full { meeting: &c.meeting, speakers: &c.speakers, segments: &c.segments, minutes: c.minutes.as_ref() });
        let path = meeting_dir(&c.meeting.id).join("reuniao.md");
        let r = std::fs::write(&path, md).map_err(anyhow::Error::from).and_then(|_| sys::copy_text(&path.to_string_lossy()));
        match r {
            Ok(()) => self.toast(&format!("Markdown salvo; o caminho está na área de transferência ({}).", path.display())),
            Err(e) => self.toast(&format!("Não consegui exportar: {e:#}")),
        }
    }

    fn send_wiki(&mut self) {
        let Some(c) = &self.cur else { return };
        let f = Full { meeting: &c.meeting, speakers: &c.speakers, segments: &c.segments, minutes: c.minutes.as_ref() };
        let msg = match export::send_to_wiki(&f, &export::wiki_dir()) {
            Ok((p, None)) => format!("Enviado à wiki: {}", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
            Ok((_, Some(w))) => w,
            Err(e) => format!("Wiki: {e:#}"),
        };
        self.toast(&msg);
    }
}

fn set_dark(ui: &App, dark: bool) {
    ui.global::<Theme>().set_dark(dark);
    ui.global::<Palette>().set_color_scheme(if dark { slint::language::ColorScheme::Dark } else { slint::language::ColorScheme::Light });
}

fn strings(v: &[String]) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(v.iter().map(|s| SharedString::from(s.as_str())).collect::<Vec<_>>()))
}

fn build_ctx(ui: &App, tray: Option<tray::Tray>) -> Result<Rc<RefCell<Ctx>>> {
    let (tx, rx) = channel();
    let t = Instant::now();
    let (db, voices) = (Db::open(&db_path())?, VoiceStore::open(&db_path())?);
    trace::step("abriu o banco", t);
    let ctx = Rc::new(RefCell::new(Ctx {
        ui: ui.as_weak(),
        db,
        voices,
        rec: None,
        enroll: None,
        player: player::Player::new(),
        player_id: None,
        audio_loading: None,
        audio_pending: None,
        children: HashMap::new(),
        process_queue: VecDeque::new(),
        import_files: Vec::new(),
        cur: None,
        lines: Rc::new(VecModel::default()),
        meetings: Rc::new(VecModel::default()),
        active_line: None,
        toast_until: None,
        tx,
        rx,
        tick: 0,
        tray,
        quitting: false,
        update: None,
        next_update_check: Instant::now() + Duration::from_secs(60),
        restart_exe: None,
        checking: false,
    }));

    ui.set_update_text(format!("Versão instalada: {VERSION}.").into());
    ui.set_version(if STAMP.is_empty() { format!("v{VERSION}") } else { format!("v{VERSION} · {STAMP}") }.into());
    ui.set_lgpd_text(LGPD.into());
    ui.set_meetings(ModelRc::from(ctx.borrow().meetings.clone()));
    {
        let mut c = ctx.borrow_mut();
        // reunião que ficou "gravando"/"processando" por queda do app: volta para a fila
        for m in c.db.meetings()? {
            match m.stage {
                Stage::Processing => c.db.set_stage(&m.id, Stage::Recorded, None)?,
                Stage::Recording => {
                    let ok = m.audio_path.as_deref().map(|p| std::path::Path::new(p).metadata().map(|f| f.len() > 0).unwrap_or(false)).unwrap_or(false);
                    c.db.set_stage(&m.id, if ok { Stage::Recorded } else { Stage::Failed }, if ok { None } else { Some("a gravação foi interrompida") })?;
                }
                _ => {}
            }
        }
        let dark = c.db.setting("dark")?.as_deref() != Some("0");
        set_dark(ui, dark);
        let t = Instant::now();
        c.refresh_list();
        trace::step("carregou a lista de reuniões", t);
        c.settings_view();
    }
    Ok(ctx)
}

fn wire(ui: &App, ctx: &Rc<RefCell<Ctx>>) {
    macro_rules! on {
        ($setter:ident, |$c:ident $(, $a:ident)*| $body:expr) => {{
            let ctx = ctx.clone();
            ui.$setter(move |$($a),*| {
                if trace::on() {
                    trace::mark(concat!("ação da interface: ", stringify!($setter)));
                }
                #[allow(unused_mut)]
                let mut $c = ctx.borrow_mut();
                $body
            });
        }};
    }
    on!(on_select, |c, id| c.select(&id));
    on!(on_search, |c, _q| c.refresh_list());
    on!(on_open_record, |c| c.open_record());
    on!(on_cancel_record, |c| c.ui().set_rec_dialog(false));
    on!(on_start_record, |c| c.start_record());
    on!(on_stop_record, |c| c.stop_record());
    on!(on_set_view, |c, v| {
        c.ui().set_view(v.clone());
        match v.as_str() {
            "vozes" => c.voices_view(),
            "config" => c.settings_view(),
            _ => {}
        }
    });
    on!(on_toggle_play, |c| c.toggle_play());
    on!(on_seek, |c, v| c.seek(v as f64));
    on!(on_seek_line, |c, v| c.seek_line(v as f64));
    on!(on_begin_rename, |c, cl, name| {
        let ui = c.ui();
        ui.set_rename_text(if name.starts_with("Falante ") { "".into() } else { name });
        ui.set_rename_cluster(cl);
    });
    on!(on_cancel_rename, |c| c.ui().set_rename_cluster(-1));
    on!(on_commit_rename, |c, cl, name, remember| {
        let (name, id) = (name.trim().to_string(), c.cur.as_ref().map(|x| x.meeting.id.clone()));
        if let (false, Some(id)) = (name.is_empty(), id) {
            match pipeline::name_speaker(&c.db, &c.voices, &id, cl as i64, &name, remember) {
                Ok(()) => {
                    c.ui().set_rename_cluster(-1);
                    c.load_current(&id);
                }
                Err(e) => c.toast(&format!("{e:#}")),
            }
        }
    });
    on!(on_export_md, |c| c.export_md());
    on!(on_send_wiki, |c| c.send_wiki());
    on!(on_reprocess, |c| {
        if let Some(id) = c.cur.as_ref().map(|x| x.meeting.id.clone()) {
            c.start_process(&id);
        }
    });
    on!(on_toggle_task, |c, i| {
        let Some(id) = c.cur.as_ref().map(|x| x.meeting.id.clone()) else { return };
        if let Some(mi) = c.cur.as_mut().and_then(|x| x.minutes.as_mut()) {
            if let Some(t) = mi.tasks.get_mut(i as usize) {
                t.done = !t.done;
            }
            let m = mi.clone();
            if let Err(e) = c.db.save_minutes(&id, &m) {
                // não salvou: desfaz a marcação na memória para não divergir do banco
                if let Some(t) = c.cur.as_mut().and_then(|x| x.minutes.as_mut()).and_then(|mi| mi.tasks.get_mut(i as usize)) {
                    t.done = !t.done;
                }
                return c.toast(&format!("{e:#}"));
            }
            // só a ata muda: não recarrega transcrição, falantes nem player
            c.show_minutes(Some(&m));
        }
    });
    on!(on_ask_delete, |c| c.ui().set_confirm_delete(true));
    on!(on_delete_meeting, |c, yes| {
        c.ui().set_confirm_delete(false);
        if let (true, Some(id)) = (yes, c.cur.as_ref().map(|x| x.meeting.id.clone())) {
            if c.rec.as_ref().map(|a| a.id == id).unwrap_or(false) {
                return c.toast("Pare a gravação antes de apagar esta reunião.");
            }
            c.drop_audio();
            if let Some(mut ch) = c.children.remove(&id) {
                let _ = ch.kill();
                let _ = ch.wait();
            }
            let _ = c.db.delete_meeting(&id);
            let _ = std::fs::remove_dir_all(meeting_dir(&id));
            c.cur = None;
            c.ui().set_selected_id("".into());
            c.refresh_list();
        }
    });
    on!(on_copy_lgpd, |c| match sys::copy_text(LGPD) {
        Ok(()) => c.toast("Aviso copiado."),
        Err(e) => c.toast(&format!("{e:#}")),
    });
    on!(on_save_key, |c| {
        let k = c.ui().get_key_input().trim().to_string();
        match secrets::set_groq_key(&k) {
            Ok(()) => {
                c.ui().set_key_input("".into());
                c.settings_view();
                c.toast("Chave salva no cofre do sistema.");
            }
            Err(e) => c.toast(&format!("{e:#}")),
        }
    });
    on!(on_clear_key, |c| {
        let _ = secrets::clear_groq_key();
        c.settings_view();
    });
    on!(on_set_dark, |c, d| {
        let _ = c.db.set_setting("dark", if d { "1" } else { "0" });
        set_dark(&c.ui(), d);
    });
    on!(on_set_autostart, |c, on| {
        if let Err(e) = sys::set_autostart(on) {
            c.toast(&format!("{e:#}"));
        }
        c.settings_view();
    });
    on!(on_set_threshold, |c, t| match t.trim().replace(',', ".").parse::<f32>() {
        Ok(v) if (0.3..=0.8).contains(&v) => {
            let _ = c.db.set_setting("voice_threshold", &format!("{v:.2}"));
            c.toast("Limiar salvo.");
        }
        _ => c.toast("Use um valor entre 0,30 e 0,80."),
    });
    on!(on_voice_begin, |c, id, name| {
        let ui = c.ui();
        ui.set_voice_edit(name);
        ui.set_voice_edit_id(id);
    });
    on!(on_voice_commit, |c, id, name| {
        if !name.trim().is_empty() {
            let _ = c.voices.rename(id as i64, name.trim());
        }
        c.voices_view();
    });
    on!(on_voice_delete, |c, id| {
        let _ = c.voices.delete(id as i64);
        c.voices_view();
    });
    on!(on_voice_merge, |c, from, to| match (from, to) {
        (-1, -1) => c.ui().set_voice_merge_from(-1),
        (f, -2) => c.ui().set_voice_merge_from(f),
        (f, t) => {
            match c.voices.merge(t as i64, f as i64) {
                Ok(()) => c.toast("Vozes juntadas."),
                Err(e) => c.toast(&format!("{e:#}")),
            }
            c.voices_view();
        }
    });
    on!(on_enroll_owner, |c| c.start_enroll());
    on!(on_check_update, |c| c.check_update(true));
    on!(on_apply_update, |c| c.apply_update());
    on!(on_import_file, |c| {
        // o seletor de arquivo bloqueia: roda fora da thread da interface
        let tx = c.tx.clone();
        std::thread::spawn(move || {
            let msg = match sys::pick_audio() {
                Ok(paths) => Msg::Picked(paths),
                Err(e) => Msg::Imported(Err(format!("{e:#}"))),
            };
            let _ = tx.send(msg);
        });
    });
    on!(on_confirm_import, |c| c.confirm_import());
    on!(on_cancel_import, |c| {
        c.import_files.clear();
        c.ui().set_imp_dialog(false);
    });
}

/// Áudio arrastado do gerenciador de arquivos para a janela vira importação (Windows e X11;
/// o winit 0.30 ainda não entrega arquivos soltos no Wayland puro).
fn accept_dropped_files(ui: &App, ctx: &Rc<RefCell<Ctx>>) {
    use slint::winit_030::{winit::event::WindowEvent, EventResult, WinitWindowAccessor};
    let tx = ctx.borrow().tx.clone();
    let weak = ui.as_weak();
    ui.window().on_winit_window_event(move |_, ev| {
        let Some(ui) = weak.upgrade() else { return EventResult::Propagate };
        match ev {
            WindowEvent::HoveredFile(_) => ui.set_drop_hover(true),
            WindowEvent::HoveredFileCancelled => ui.set_drop_hover(false),
            // um evento por arquivo; o diálogo vai juntando os que chegam
            WindowEvent::DroppedFile(p) => {
                ui.set_drop_hover(false);
                let _ = tx.send(Msg::Picked(vec![p.clone()]));
            }
            _ => {}
        }
        EventResult::Propagate
    });
}

/// Arquivo que uma segunda instância cria para pedir à aberta que mostre a janela.
fn show_request_path() -> PathBuf {
    data_dir().join("mostrar.req")
}

/// Mostra a janela, tira do minimizado e pede foco (escondida na bandeja ou atrás de outras).
fn bring_to_front(ui: &App) {
    use slint::winit_030::WinitWindowAccessor;
    let _ = ui.show();
    ui.window().set_minimized(false);
    ui.window().with_winit_window(|w| w.focus_window());
}

fn run_ui() -> Result<()> {
    std::fs::create_dir_all(data_dir())?;
    trace::start();
    // instância única: um segundo app resetaria as reuniões em processamento do primeiro
    let lock = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(data_dir().join("app.lock"))?;
    if lock.try_lock().is_err() {
        // clicou no ícone com o app já aberto (talvez escondido na bandeja): pede à instância aberta que mostre a janela
        let _ = std::fs::write(show_request_path(), b"");
        eprintln!("O RenanMeet já está aberto; trazendo a janela para a frente.");
        return Ok(());
    }
    let _ = std::fs::remove_file(show_request_path());
    update::cleanup_old();
    // áudio cru do player que sobrou de uma sessão anterior (o app fechou com ele preparado)
    if let Ok(rd) = std::fs::read_dir(data_dir().join("tmp")) {
        for f in rd.flatten().filter(|f| f.file_name().to_string_lossy().starts_with("play-")) {
            let _ = std::fs::remove_file(f.path());
        }
    }
    trace::mark("trava de instância e limpeza ok");
    let t = Instant::now();
    let ui = App::new()?;
    trace::step("criou a interface", t);
    let t = Instant::now();
    let tray = tray::Tray::new();
    trace::step("criou bandeja e atalho global", t);
    let ctx = build_ctx(&ui, tray)?;

    wire(&ui, &ctx);
    accept_dropped_files(&ui, &ctx);

    let timer = slint::Timer::default();
    {
        let ctx = ctx.clone();
        let mut last: Option<Instant> = None;
        timer.start(slint::TimerMode::Repeated, Duration::from_millis(250), move || {
            let t = Instant::now();
            if trace::on() {
                match last {
                    None => trace::mark("laço de eventos rodando (1ª volta do timer)"),
                    // a volta devia vir a cada 250 ms: atraso grande = a thread da interface ficou ocupada
                    Some(l) if l.elapsed() > Duration::from_millis(400) => trace::mark(format_args!("timer atrasado: {:.0} ms desde a volta anterior", l.elapsed().as_secs_f64() * 1000.0)),
                    _ => {}
                }
            }
            last = Some(t);
            ctx.borrow_mut().poll();
            if trace::on() && t.elapsed() > Duration::from_millis(50) {
                trace::step("volta lenta do timer", t);
            }
        });
    }
    // com bandeja, fechar a janela só a esconde (a gravação continua); sem bandeja, encerra
    let has_tray = ctx.borrow().tray.is_some();
    ui.window().on_close_requested(move || {
        if !has_tray {
            let _ = slint::quit_event_loop();
        }
        slint::CloseRequestResponse::HideWindow
    });
    if !(has_tray && std::env::args().any(|a| a == "--minimizado")) {
        let t = Instant::now();
        ui.show()?;
        trace::step("mostrou a janela", t);
    }
    // veio de uma atualização: a janela nova está aí, o popup pode sair
    splash::clear();
    if has_tray && !ctx.borrow().tray.as_ref().map(|t| t.hotkey_ok).unwrap_or(false) {
        ctx.borrow_mut().toast("Atalho global indisponível neste sistema; use a bandeja.");
    }
    slint::run_event_loop_until_quit()?;
    // fechou durante a gravação: salva o que já foi gravado
    let mut c = ctx.borrow_mut();
    c.quitting = true;
    c.stop_record();
    for (_, mut ch) in c.children.drain() {
        let _ = ch.kill();
    }
    // atualizado: reabre já na versão nova (só depois de soltar a trava de instância única)
    if let Some(exe) = c.restart_exe.take() {
        drop(lock);
        c.tray = None; // solta a bandeja e o atalho global para o processo novo assumi-los
        Command::new(exe).spawn()?;
    }
    Ok(())
}
