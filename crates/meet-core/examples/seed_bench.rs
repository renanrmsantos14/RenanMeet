//! Dados pesados para medir a interface: 150 reuniões curtas e uma de 1 h com 1.200 falas, 5 falantes,
//! ata completa e áudio Opus de 1 h (tom sintético). Nada real.
//! Uso: RENANMEET_DATA_DIR=<pasta> cargo run --release -p meet-core --example seed_bench

use meet_core::audio::decode::write_opus_mono_16k;
use meet_core::db::{Db, Gap, GapKind, Meeting, Minutes, Segment, Speaker, Stage, Task};
use meet_core::paths::{data_dir, db_path, meeting_dir};

const FRASES: [&str; 6] = [
    "Precisamos fechar o cronograma da operação antes da próxima segunda, senão o cliente fica sem confirmação.",
    "Concordo, mas o motorista reserva tem que estar avisado com pelo menos um dia de antecedência.",
    "Vou levantar os valores do último trimestre e mando no grupo até amanhã cedo.",
    "O ponto principal é a pontualidade: no aeroporto, cada minuto de atraso pesa na avaliação.",
    "Fica decidido então que a escala nova começa no dia primeiro, com revisão em quinze dias.",
    "Alguém tem alguma objeção sobre o contrato ou podemos seguir para o próximo assunto da pauta?",
];

fn meeting(id: String, title: String, secs: f64, audio: Option<String>) -> Meeting {
    let started_at = if id.starts_with("pesada") { "2026-11-21T09:00:00-03:00" } else { "2026-11-20T10:00:00-03:00" }.into();
    Meeting { id, title, started_at, duration_secs: secs, audio_path: audio, mode: "online".into(), num_speakers: None, stage: Stage::Done, error: None }
}

fn main() -> anyhow::Result<()> {
    // dados sintéticos nunca no banco real: sem a variável, data_dir() cairia na pasta do usuário
    anyhow::ensure!(std::env::var_os("RENANMEET_DATA_DIR").is_some(), "defina RENANMEET_DATA_DIR com uma pasta de teste");
    std::fs::create_dir_all(data_dir())?;
    let mut db = Db::open(&db_path())?;
    for i in 0..150 {
        let id = format!("leve-{i:03}");
        db.create_meeting(&meeting(id.clone(), format!("Reunião de acompanhamento nº {i}"), 1800.0, None))?;
        let segs: Vec<Segment> = (0..10).map(|k| Segment { start: k as f64 * 10.0, end: k as f64 * 10.0 + 9.0, text: FRASES[k % 6].into(), cluster: Some((k % 2) as i64) }).collect();
        db.replace_transcript(&id, &segs, &[])?;
    }
    let id = "pesada-1h".to_string();
    let dir = meeting_dir(&id);
    std::fs::create_dir_all(&dir)?;
    let audio = dir.join("audio.opus");
    let pcm: Vec<f32> = (0..16_000 * 3600).map(|n| ((n as f32) * 0.0345).sin() * 0.2 * (((n / 8000) % 3) as f32 / 2.0)).collect();
    write_opus_mono_16k(&audio, &pcm, 24_000)?;
    db.create_meeting(&meeting(id.clone(), "Planejamento anual da operação (1 h)".into(), 3600.0, Some(audio.to_string_lossy().into_owned())))?;
    let segs: Vec<Segment> = (0..1200).map(|k| Segment { start: k as f64 * 3.0, end: k as f64 * 3.0 + 2.8, text: FRASES[k % 6].into(), cluster: Some((k % 5) as i64) }).collect();
    let spk: Vec<Speaker> = (0..5).map(|c| Speaker { cluster: c, name: None, voice_id: None, seconds: 720.0, embedding: vec![0.0; 4] }).collect();
    db.replace_transcript(&id, &segs, &spk)?;
    db.save_minutes(&id, &Minutes {
        summary: FRASES.join(" "),
        decisions: FRASES.iter().map(|s| s.to_string()).collect(),
        open_points: FRASES[..3].iter().map(|s| s.to_string()).collect(),
        tasks: (0..10).map(|k| Task { text: format!("Tarefa {k}: {}", FRASES[k % 6]), assignee: Some("Ana".into()), due: Some("05/12".into()), done: k % 3 == 0 }).collect(),
        gaps: (0..12).map(|k| Gap { kind: GapKind::Vago, text: FRASES[k % 6].into(), at: Some(k as f64 * 300.0) }).collect(),
    })?;
    println!("dados em {}", data_dir().display());
    Ok(())
}
