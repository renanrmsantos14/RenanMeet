//! Transcrição em blocos pela Groq e junção com a separação de vozes.

use anyhow::Result;

use crate::audio::decode::{write_opus_mono_16k, PROC_RATE};
use crate::db::Segment;
use crate::groq::{Groq, SttSegment, SttWord};
use crate::voice::diarize::Span;

/// Um bloco de ≤10 min em Opus mono 32 kb/s fica em ~2,4 MB, bem abaixo do limite de 25 MB da Groq.
pub const CHUNK_SECS: f64 = 600.0;
/// O corte procura o trecho mais silencioso nos últimos segundos do bloco, para não partir uma palavra.
const CUT_SEARCH_SECS: f64 = 30.0;
pub const OPUS_BITRATE: i32 = 32_000;
/// Pausa entre palavras que abre nova frase (medição de 01/12/2026).
const PAUSE_SECS: f64 = 0.8;
/// Palavra mais longa que isso é esticada pelo Whisper sobre o silêncio; o início é puxado (medição de 01/12/2026).
const MAX_WORD_SECS: f64 = 1.0;
/// `no_speech` a partir daqui, sem voz por perto, é alucinação (medição de 01/12/2026).
const NO_SPEECH_DROP: f64 = 0.5;

/// Intervalos `[ini, fim)` em amostras. Cada bloco termina no ponto mais quieto da janela final.
pub fn chunk_ranges(pcm: &[f32], chunk_secs: f64, search_secs: f64) -> Vec<(usize, usize)> {
    let rate = PROC_RATE as f64;
    let max = (chunk_secs * rate) as usize;
    let search = (search_secs * rate) as usize;
    let mut out = Vec::new();
    let mut start = 0;
    while start < pcm.len() {
        if pcm.len() - start <= max {
            out.push((start, pcm.len()));
            break;
        }
        let end = quietest(pcm, start + max - search.min(max / 2), start + max);
        out.push((start, end));
        start = end;
    }
    out
}

/// Posição (em amostras) do menor RMS em janelas de 100 ms dentro de `[from, to)`.
fn quietest(pcm: &[f32], from: usize, to: usize) -> usize {
    let win = (PROC_RATE / 10) as usize;
    let mut best = (f32::MAX, to);
    let mut i = from;
    while i + win <= to {
        let e: f32 = pcm[i..i + win].iter().map(|v| v * v).sum();
        if e < best.0 {
            best = (e, i + win / 2);
        }
        i += win;
    }
    best.1
}

fn encode_opus(pcm: &[f32]) -> Result<Vec<u8>> {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = std::env::temp_dir().join(format!("chunk-{}-{n}.opus", std::process::id()));
    let done = write_opus_mono_16k(&tmp, pcm, OPUS_BITRATE);
    let bytes = done.and_then(|()| Ok(std::fs::read(&tmp)?));
    let _ = std::fs::remove_file(&tmp);
    bytes
}

/// Transcreve a gravação inteira (PCM mono 16 kHz) em blocos, com tempos relativos ao início.
/// `on_progress(feito, total)` conta blocos.
pub fn transcribe(groq: &Groq, pcm: &[f32], language: &str, mut on_progress: impl FnMut(usize, usize)) -> Result<Vec<SttSegment>> {
    let ranges = chunk_ranges(pcm, CHUNK_SECS, CUT_SEARCH_SECS);
    let mut all = Vec::new();
    for (i, &(a, b)) in ranges.iter().enumerate() {
        on_progress(i, ranges.len());
        let offset = a as f64 / PROC_RATE as f64;
        let audio = encode_opus(&pcm[a..b])?;
        for mut s in groq.transcribe(&audio, "bloco.opus", language, None)? {
            shift(&mut s, offset);
            all.push(s);
        }
    }
    on_progress(ranges.len(), ranges.len());
    Ok(dedupe_hallucinations(all))
}

/// Soma o início do bloco ao trecho e às palavras dele.
fn shift(s: &mut SttSegment, offset: f64) {
    s.start += offset;
    s.end += offset;
    for w in &mut s.words {
        w.start += offset;
        w.end += offset;
    }
}

/// O Whisper repete a mesma frase quando o áudio é silêncio ou ruído: descarta repetições seguidas (≥3).
fn dedupe_hallucinations(segs: Vec<SttSegment>) -> Vec<SttSegment> {
    let mut out: Vec<SttSegment> = Vec::with_capacity(segs.len());
    let mut run = 0;
    for s in segs {
        if out.last().is_some_and(|p| p.text.eq_ignore_ascii_case(&s.text)) {
            run += 1;
            if run >= 2 {
                continue;
            }
        } else {
            run = 0;
        }
        out.push(s);
    }
    out
}

/// Frase: unidade que recebe um falante só. `parts` são os tempos das palavras (ou o do trecho
/// inteiro, quando a resposta não trouxe palavras).
struct Phrase {
    start: f64,
    end: f64,
    text: String,
    parts: Vec<(f64, f64)>,
}

/// Tempo da palavra para a votação: o Whisper estica palavras sobre o silêncio; conta só o fim dela.
fn word_span(w: &SttWord) -> (f64, f64) {
    (w.start.max(w.end - MAX_WORD_SECS), w.end)
}

/// Texto termina com `.?!…`; aspas ou parêntese fechando depois do ponto (`certo."`) também.
fn ends_sentence(t: &str) -> bool {
    t.trim_end_matches(['"', '\'', '”', '’', '»', ')', ']']).ends_with(['.', '?', '!', '…'])
}

/// Quebra o trecho em frases: depois de palavra com `.?!…` no fim ou de pausa ≥ `PAUSE_SECS`.
fn phrases(s: &SttSegment) -> Vec<Phrase> {
    if s.words.is_empty() {
        return vec![Phrase { start: s.start, end: s.end, text: s.text.clone(), parts: vec![(s.start, s.end)] }];
    }
    let mut out = Vec::new();
    let mut cur: Option<Phrase> = None;
    for (i, w) in s.words.iter().enumerate() {
        let (start, end) = word_span(w);
        let p = cur.get_or_insert_with(|| Phrase { start, end, text: String::new(), parts: Vec::new() });
        if !p.text.is_empty() {
            p.text.push(' ');
        }
        p.text.push_str(&w.text);
        p.end = end;
        p.parts.push((start, end));
        let pause = s.words.get(i + 1).is_some_and(|n| word_span(n).0 - end >= PAUSE_SECS);
        if pause || ends_sentence(&w.text) {
            out.extend(cur.take());
        }
    }
    out.extend(cur);
    out
}

/// Falante da frase: o cluster com a maior soma de sobreposição das palavras com os trechos de voz;
/// sem sobreposição, o trecho de voz mais próximo (até `NEAR_SECS`).
fn speaker(p: &Phrase, voice: &[Span]) -> Option<i64> {
    const NEAR_SECS: f64 = 1.5;
    let mut sums: Vec<(i64, f64)> = Vec::new();
    for &(ws, we) in &p.parts {
        for v in voice {
            let ov = we.min(v.end) - ws.max(v.start);
            if ov > 0.0 {
                match sums.iter_mut().find(|(c, _)| *c == v.cluster) {
                    Some(e) => e.1 += ov,
                    None => sums.push((v.cluster, ov)),
                }
            }
        }
    }
    sums.iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|&(c, _)| c).or_else(|| {
        voice
            .iter()
            .map(|v| ((v.start - p.end).max(p.start - v.end).max(0.0), v.cluster))
            .filter(|(d, _)| *d <= NEAR_SECS)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, c)| c)
    })
}

/// Cola o falante em cada frase. Dentro de um trecho do Whisper, frases seguidas da mesma pessoa
/// viram uma linha (abreviação como "Dr." ou pausa de quem pensa). Frase sem voz só se cola no
/// vizinho quando a anterior ficou sem ponto final (palavra esticada sobre o silêncio), e o lado sem
/// voz não conta no tempo; frase completa sem voz fica numa linha sem falante. Linha sem falante e
/// com `no_speech` ≥ `NO_SPEECH_DROP` é alucinação do Whisper e é descartada.
pub fn attribute(segs: &[SttSegment], voice: &[Span]) -> Vec<Segment> {
    let mut out = Vec::new();
    for s in segs {
        let mut lines: Vec<Segment> = Vec::new();
        for p in phrases(s) {
            let cluster = speaker(&p, voice);
            match lines.last_mut() {
                Some(prev) if prev.cluster == cluster || ((prev.cluster.is_none() || cluster.is_none()) && !ends_sentence(&prev.text)) => {
                    if prev.cluster.is_none() && cluster.is_some() {
                        prev.start = p.start;
                    }
                    if cluster.is_some() || prev.cluster.is_none() {
                        prev.end = p.end;
                    }
                    prev.text.push(' ');
                    prev.text.push_str(&p.text);
                    prev.cluster = prev.cluster.or(cluster);
                }
                _ => lines.push(Segment { start: p.start, end: p.end, text: p.text, cluster }),
            }
        }
        out.extend(lines.into_iter().filter(|l| l.cluster.is_some() || s.no_speech < NO_SPEECH_DROP));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::groq::SttWord;

    fn stt(start: f64, end: f64, text: &str) -> SttSegment {
        SttSegment { start, end, text: text.into(), no_speech: 0.0, words: vec![] }
    }

    fn com_palavras(mut s: SttSegment, no_speech: f64, w: &[(&str, f64, f64)]) -> SttSegment {
        s.no_speech = no_speech;
        s.words = w.iter().map(|&(t, a, b)| SttWord { start: a, end: b, text: t.into() }).collect();
        s
    }

    fn sp(start: f64, end: f64, cluster: i64) -> Span {
        Span { start, end, cluster }
    }

    fn textos(r: &[Segment]) -> Vec<(&str, Option<i64>)> {
        r.iter().map(|s| (s.text.as_str(), s.cluster)).collect()
    }

    #[test]
    fn frases_curtas_de_duas_pessoas_no_mesmo_trecho() {
        let s = com_palavras(stt(10.0, 15.0, "Tudo certo. Fechado então."), 0.0, &[("Tudo", 10.0, 10.5), ("certo.", 10.5, 11.0), ("Fechado", 12.0, 12.6), ("então.", 12.6, 13.2)]);
        let r = attribute(&[s], &[sp(10.0, 11.2, 0), sp(11.8, 13.5, 1)]);
        assert_eq!(textos(&r), vec![("Tudo certo.", Some(0)), ("Fechado então.", Some(1))]);
    }

    #[test]
    fn silencio_com_no_speech_alto_some() {
        let s = com_palavras(stt(0.0, 1.0, "Obrigado."), 0.86, &[("Obrigado.", 0.0, 1.0)]);
        assert!(attribute(&[s], &[sp(46.0, 50.0, 0)]).is_empty());
    }

    #[test]
    fn inicio_esticado_sobre_o_silencio_e_puxado() {
        let s = com_palavras(stt(30.0, 47.18, "Boa tarde."), 0.1, &[("Boa", 36.4, 46.8), ("tarde.", 46.8, 47.3)]);
        let r = attribute(&[s], &[sp(46.27, 47.89, 0)]);
        assert_eq!(r.len(), 1);
        assert!(r[0].start >= 45.7, "início {}", r[0].start);
        assert_eq!((r[0].text.as_str(), r[0].cluster), ("Boa tarde.", Some(0)));
    }

    #[test]
    fn frase_longe_de_voz_com_no_speech_baixo_fica_sem_falante() {
        let s = com_palavras(stt(30.0, 31.0, "Oi."), 0.1, &[("Oi.", 30.0, 31.0)]);
        assert_eq!(textos(&attribute(&[s], &[sp(0.0, 5.0, 0)])), vec![("Oi.", None)]);
    }

    #[test]
    fn frase_inteira_vai_para_o_falante_da_maioria() {
        let w: Vec<(String, f64, f64)> = (0..11).map(|i| (format!("p{i}"), i as f64 * 0.4, i as f64 * 0.4 + 0.4)).collect();
        let w: Vec<(&str, f64, f64)> = w.iter().map(|(t, a, b)| (t.as_str(), *a, *b)).collect();
        let s = com_palavras(stt(0.0, 4.4, "..."), 0.0, &w);
        // palavras 9 e 10 (3,6–4,4 s) caem no outro falante
        let r = attribute(&[s], &[sp(0.0, 3.6, 0), sp(3.6, 4.4, 1)]);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].cluster, Some(0));
        assert_eq!(r[0].text.split(' ').count(), 11);
    }

    #[test]
    fn pausa_sem_pontuacao_so_separa_falantes_diferentes() {
        let w = [("um", 0.0, 0.4), ("dois", 0.4, 0.8), ("tres", 1.7, 2.0), ("quatro", 2.0, 2.4)];
        let s = com_palavras(stt(0.0, 5.0, "um dois tres quatro"), 0.0, &w);
        assert_eq!(textos(&attribute(&[s.clone()], &[sp(0.0, 1.0, 0), sp(1.5, 3.0, 1)])), vec![("um dois", Some(0)), ("tres quatro", Some(1))]);
        // mesma pessoa dos dois lados da pausa: continua uma linha só
        assert_eq!(textos(&attribute(&[s], &[sp(0.0, 3.0, 0)])), vec![("um dois tres quatro", Some(0))]);
    }

    #[test]
    fn abreviacao_com_ponto_nao_vira_linha_solta() {
        let w = [("O", 0.0, 0.2), ("Dr.", 0.2, 0.5), ("Paulo", 0.5, 0.9), ("chegou.", 0.9, 1.4), ("Ótimo.", 1.6, 2.0)];
        let s = com_palavras(stt(0.0, 2.0, "O Dr. Paulo chegou. Ótimo."), 0.0, &w);
        assert_eq!(textos(&attribute(&[s], &[sp(0.0, 1.5, 0), sp(1.5, 2.2, 1)])), vec![("O Dr. Paulo chegou.", Some(0)), ("Ótimo.", Some(1))]);
    }

    #[test]
    fn ponto_antes_de_aspas_fecha_a_frase() {
        let w = [("Ele", 0.0, 0.3), ("disse", 0.3, 0.6), ("\"sim.\"", 0.6, 1.0), ("Certo.", 1.2, 1.6)];
        let s = com_palavras(stt(0.0, 2.0, "Ele disse \"sim.\" Certo."), 0.0, &w);
        assert_eq!(textos(&attribute(&[s], &[sp(0.0, 1.1, 0), sp(1.1, 2.0, 1)])), vec![("Ele disse \"sim.\"", Some(0)), ("Certo.", Some(1))]);
    }

    #[test]
    fn palavra_solta_no_silencio_volta_para_a_frase() {
        // o Whisper pôs a 1ª palavra segundos antes da fala: a linha começa onde há voz
        let s = com_palavras(stt(30.0, 47.18, "Boa tarde."), 0.3, &[("Boa", 36.4, 42.5), ("tarde.", 46.3, 47.3)]);
        let r = attribute(&[s], &[sp(46.27, 47.35, 0)]);
        assert_eq!(textos(&r), vec![("Boa tarde.", Some(0))]);
        assert_eq!((r[0].start, r[0].end), (46.3, 47.3));
    }

    #[test]
    fn frase_completa_sem_voz_fica_na_propria_linha() {
        let w = [("Certo.", 0.0, 0.5), ("Vamos", 5.0, 5.4), ("começar.", 5.4, 6.0)];
        let s = com_palavras(stt(0.0, 6.0, "Certo. Vamos começar."), 0.1, &w);
        assert_eq!(textos(&attribute(&[s], &[sp(0.0, 0.6, 0)])), vec![("Certo.", Some(0)), ("Vamos começar.", None)]);
        // na ordem inversa também
        let w = [("Vamos", 0.0, 0.4), ("começar.", 0.4, 1.0), ("Certo.", 5.0, 5.5)];
        let s = com_palavras(stt(0.0, 6.0, "Vamos começar. Certo."), 0.1, &w);
        assert_eq!(textos(&attribute(&[s], &[sp(4.9, 5.6, 0)])), vec![("Vamos começar.", None), ("Certo.", Some(0))]);
    }

    #[test]
    fn palavra_curta_dentro_de_um_span_recebe_o_falante() {
        let s = com_palavras(stt(5.0, 5.1, "Sim."), 0.0, &[("Sim.", 5.0, 5.1)]);
        assert_eq!(textos(&attribute(&[s], &[sp(4.0, 6.0, 2)])), vec![("Sim.", Some(2))]);
    }

    #[test]
    fn deslocamento_do_bloco_vale_para_as_palavras() {
        let mut s = com_palavras(stt(1.0, 3.0, "Oi."), 0.0, &[("Oi.", 1.0, 2.0)]);
        shift(&mut s, 600.0);
        assert_eq!((s.start, s.end, s.words[0].start, s.words[0].end), (601.0, 603.0, 601.0, 602.0));
    }

    #[test]
    fn corta_no_silencio_perto_do_fim_do_bloco() {
        let r = PROC_RATE as usize;
        // 50 s de "fala" com um buraco silencioso em 18–19 s; blocos de 20 s, busca nos últimos 5 s
        let mut pcm: Vec<f32> = (0..50 * r).map(|i| ((i as f32) * 0.05).sin() * 0.5).collect();
        pcm[18 * r..19 * r].iter_mut().for_each(|v| *v = 0.0);
        let rg = chunk_ranges(&pcm, 20.0, 5.0);
        assert_eq!(rg.len(), 3);
        assert!(rg[0].1 > 18 * r && rg[0].1 < 19 * r, "cortou em {}", rg[0].1 as f64 / r as f64);
        assert_eq!(rg[0].1, rg[1].0);
        assert_eq!(rg.last().unwrap().1, pcm.len());
        assert!(rg.iter().all(|(a, b)| b - a <= 20 * r));
    }

    #[test]
    fn gravacao_curta_vira_um_bloco() {
        assert_eq!(chunk_ranges(&vec![0.1; 16000 * 60], 600.0, 30.0), vec![(0, 16000 * 60)]);
        assert!(chunk_ranges(&[], 600.0, 30.0).is_empty());
    }

    #[test]
    fn bloco_codifica_em_opus_pequeno_e_com_a_duracao_certa() {
        let pcm: Vec<f32> = (0..16000 * 5).map(|i| ((i as f32) * 0.1).sin() * 0.3).collect();
        let bytes = encode_opus(&pcm).unwrap();
        assert!(bytes.starts_with(b"OggS") && bytes.len() < 40_000);
        // volta pelo decodificador: 5 s de áudio têm que continuar com 5 s (não 1,7 s por taxa errada)
        let f = std::env::temp_dir().join(format!("rm-chunk-{}.opus", std::process::id()));
        std::fs::write(&f, &bytes).unwrap();
        let volta = crate::audio::decode::load_opus_16k(&f, crate::audio::decode::Channel::Mix).unwrap();
        let _ = std::fs::remove_file(&f);
        assert!((volta.len() as f64 / 16000.0 - 5.0).abs() < 0.1, "duração {}", volta.len() as f64 / 16000.0);
    }

    #[test]
    fn atribui_por_sobreposicao_e_herda_do_vizinho() {
        let voice = vec![Span { start: 0.0, end: 5.0, cluster: 0 }, Span { start: 5.0, end: 10.0, cluster: 1 }];
        let segs = [stt(0.5, 4.0, "a"), stt(5.2, 9.0, "b"), stt(10.5, 11.0, "c"), stt(30.0, 31.0, "d")];
        let r = attribute(&segs, &voice);
        assert_eq!(r.iter().map(|s| s.cluster).collect::<Vec<_>>(), vec![Some(0), Some(1), Some(1), None]);
    }

    #[test]
    fn corta_repeticao_de_alucinacao() {
        let segs: Vec<_> = (0..6).map(|i| stt(i as f64, i as f64 + 1.0, "Obrigado.")).chain([stt(7.0, 8.0, "Fim.")]).collect();
        let r = dedupe_hallucinations(segs);
        assert_eq!(r.len(), 3);
        assert_eq!(r.last().unwrap().text, "Fim.");
    }
}
