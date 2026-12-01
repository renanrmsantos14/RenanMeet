//! Reunião FICTÍCIA para ver a seção "Ficou no ar": falas inventadas com dois valores em disputa,
//! duas datas, uma tarefa sem dono e um assunto adiado, mais 3 min de áudio sintético (tom).
//! A ata sai depois pela Groq falsa: `meetcli minutes demo-lacunas` (ver `.claude/skills/verificar-app`).
//! Uso: RENANMEET_DATA_DIR=<pasta> cargo run --release -p meet-core --example seed_lacunas

use meet_core::audio::decode::write_opus_mono_16k;
use meet_core::db::{Db, Meeting, Segment, Speaker, Stage};
use meet_core::paths::{data_dir, db_path, meeting_dir};

const FALAS: [(f64, i64, &str); 12] = [
    (0.0, 0, "Bom dia, vamos fechar a proposta do traslado do congresso fictício."),
    (12.0, 1, "O cliente pediu três vans saindo do aeroporto."),
    (25.0, 0, "O valor por van fica em R$ 450 por trecho."),
    (38.0, 1, "Eu tinha anotado R$ 480 por trecho, já com o pedágio."),
    (52.0, 0, "Então a gente confirma com o financeiro depois."),
    (70.0, 1, "A entrega da proposta é na sexta ou na segunda?"),
    (84.0, 0, "Melhor sexta, mas vejo com a diretoria."),
    (100.0, 1, "Alguém precisa mandar o mapa de embarque para o cliente."),
    (115.0, 0, "Sim, e eu reservo o motorista bilíngue."),
    (130.0, 2, "O orçamento total do evento é R$ 12.000 e já está aprovado."),
    (150.0, 0, "Aquele detalhe do estacionamento a gente vê depois."),
    (170.0, 1, "Combinado, encerramos por aqui."),
];

fn main() -> anyhow::Result<()> {
    // dados sintéticos nunca no banco real: sem a variável, data_dir() cairia na pasta do usuário
    anyhow::ensure!(std::env::var_os("RENANMEET_DATA_DIR").is_some(), "defina RENANMEET_DATA_DIR com uma pasta de teste");
    std::fs::create_dir_all(data_dir())?;
    let mut db = Db::open(&db_path())?;
    let id = "demo-lacunas".to_string();
    let dir = meeting_dir(&id);
    std::fs::create_dir_all(&dir)?;
    let audio = dir.join("audio.opus");
    let pcm: Vec<f32> = (0..16_000 * 180).map(|n| ((n as f32) * 0.03).sin() * 0.15).collect();
    write_opus_mono_16k(&audio, &pcm, 24_000)?;
    db.create_meeting(&Meeting {
        id: id.clone(),
        title: "Proposta do traslado (fictícia)".into(),
        started_at: "2026-11-28T14:00:00-03:00".into(),
        duration_secs: 180.0,
        audio_path: Some(audio.to_string_lossy().into_owned()),
        mode: "online".into(),
        num_speakers: Some(3),
        stage: Stage::Done,
        error: None,
    })?;
    let segs: Vec<Segment> = FALAS.iter().map(|&(start, c, text)| Segment { start, end: start + 10.0, text: text.into(), cluster: Some(c) }).collect();
    let nomes = [Some("Carla"), Some("Bruno"), None];
    let spk: Vec<Speaker> = (0..3).map(|c| Speaker { cluster: c, name: nomes[c as usize].map(Into::into), voice_id: None, seconds: 60.0, embedding: vec![0.0; 4] }).collect();
    db.replace_transcript(&id, &segs, &spk)?;
    println!("reunião fictícia {id} em {}", data_dir().display());
    Ok(())
}
