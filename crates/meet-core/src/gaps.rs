//! "Ficou no ar": onde a reunião foi vaga. Valores e datas ditos de dois jeitos, tarefa sem responsável
//! e as lacunas que a IA apontou, cada uma com o horário da fala para tocar dali.
//! Valores e datas são lidos do texto por regra fixa, sem IA; a lacuna da IA só entra se o horário
//! existir na transcrição e se todo valor ou data que ela citar tiver sido dito de fato.

use crate::db::{Gap, GapKind, Minutes, Segment};

/// Valores em disputa só contam se ditos em até 2 min um do outro; datas, em até 1 min.
const VALUE_WINDOW: f64 = 120.0;
const DATE_WINDOW: f64 = 60.0;
/// Dois valores só são "o mesmo assunto" se o maior for no máximo 1,5× o menor (R$ 450 e R$ 480 sim, R$ 480 e R$ 12.000 não).
const VALUE_RATIO: f64 = 1.5;
const MAX_GAPS: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Mention {
    /// centavos
    Money(i64),
    /// dia do mês e, se dito, o mês
    Day(u32, Option<u32>),
    /// 0 = segunda … 6 = domingo
    Weekday(u8),
}

/// Grafias aceitas → índice em `WEEKDAY_NAMES`.
const WEEKDAYS: [(&str, u8); 9] =
    [("segunda", 0), ("terça", 1), ("terca", 1), ("quarta", 2), ("quinta", 3), ("sexta", 4), ("sábado", 5), ("sabado", 5), ("domingo", 6)];
/// "segunda", "quinta"… também são ordinais ("a segunda van"): sem "-feira", só valem depois de uma destas.
const WEEKDAY_CUES: [&str; 18] =
    ["na", "no", "nesta", "nessa", "neste", "nesse", "desta", "dessa", "próxima", "proxima", "próximo", "proximo", "até", "ate", "de", "ou", "pra", "para"];
const WEEKDAY_NAMES: [&str; 7] = ["segunda", "terça", "quarta", "quinta", "sexta", "sábado", "domingo"];

impl Mention {
    fn same_kind(self, o: Mention) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&o)
    }

    /// "dia 12" e "12/03" são a mesma data; "12/03" e "12/04", não.
    fn same(self, o: Mention) -> bool {
        match (self, o) {
            (Mention::Day(d1, m1), Mention::Day(d2, m2)) => d1 == d2 && (m1.is_none() || m2.is_none() || m1 == m2),
            _ => self == o,
        }
    }

    fn close(self, o: Mention) -> bool {
        match (self, o) {
            (Mention::Money(a), Mention::Money(b)) => {
                let (lo, hi) = (a.min(b) as f64, a.max(b) as f64);
                lo > 0.0 && hi / lo <= VALUE_RATIO
            }
            _ => true,
        }
    }

    fn show(self) -> String {
        match self {
            Mention::Money(c) => brl(c),
            Mention::Day(d, Some(m)) => format!("{d:02}/{m:02}"),
            Mention::Day(d, None) => format!("dia {d}"),
            Mention::Weekday(w) => WEEKDAY_NAMES[w as usize].into(),
        }
    }

    fn kind(self) -> GapKind {
        if matches!(self, Mention::Money(_)) { GapKind::Valor } else { GapKind::Data }
    }

    fn window(self) -> f64 {
        if self.kind() == GapKind::Valor { VALUE_WINDOW } else { DATE_WINDOW }
    }
}

/// `R$ 1.234,50`, sem centavos quando redondo.
fn brl(cents: i64) -> String {
    let int = (cents / 100).to_string();
    let mut grouped = String::new();
    for (i, ch) in int.chars().enumerate() {
        if i > 0 && (int.len() - i).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(ch);
    }
    match cents % 100 {
        0 => format!("R$ {grouped}"),
        c => format!("R$ {grouped},{c:02}"),
    }
}

/// "450", "1.200", "1.200,50", "4,5" → centavos.
fn number_cents(tok: &str) -> Option<i64> {
    if !tok.starts_with(|c: char| c.is_ascii_digit()) || !tok.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') {
        return None;
    }
    let (int, frac) = match tok.rsplit_once(',') {
        Some((i, f)) if f.len() <= 2 && !f.is_empty() && f.chars().all(|c| c.is_ascii_digit()) => (i, f),
        Some(_) => return None,
        None => (tok, ""),
    };
    // ponto só como separador de milhar (grupos de 3)
    let groups: Vec<&str> = int.split('.').collect();
    if groups.len() > 1 && groups[1..].iter().any(|g| g.len() != 3) {
        return None;
    }
    let reais: i64 = groups.concat().parse().ok()?;
    let cents: i64 = if frac.is_empty() { 0 } else { format!("{frac:0<2}").parse().ok()? };
    reais.checked_mul(100)?.checked_add(cents)
}

fn trim_punct(w: &str) -> &str {
    w.trim_matches(|c: char| !c.is_alphanumeric() && c != '$' && c != '/')
}

/// Valores e datas ditos numa fala, na ordem.
fn mentions(text: &str) -> Vec<Mention> {
    let raw: Vec<&str> = text.split_whitespace().collect();
    let words: Vec<String> = raw.iter().map(|w| trim_punct(w).to_lowercase()).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let w = words[i].as_str();
        let next = |k: usize| words.get(i + k).map(String::as_str).unwrap_or("");
        let prev = if i > 0 { words[i - 1].as_str() } else { "" };
        // R$ 450 · R$450 · R$ 2 mil · 450 reais · 2 mil reais; `used` = palavras lidas depois de `w`
        let money = if let Some(rest) = w.strip_prefix("r$") {
            let (num, used) = if rest.is_empty() { (next(1), 1) } else { (rest, 0) };
            number_cents(num).and_then(|c| if next(used + 1) == "mil" { Some((c.checked_mul(1000)?, used + 1)) } else { Some((c, used)) })
        } else if let Some(c) = number_cents(w) {
            match (next(1), next(2)) {
                ("reais" | "real", _) => Some((c, 1)),
                ("mil", "reais") => c.checked_mul(1000).map(|c| (c, 2)),
                _ => None,
            }
        } else {
            None
        };
        if let Some((c, used)) = money {
            out.push(Mention::Money(c));
            i += used + 1;
            continue;
        }
        if let Some(d) = day_month(w) {
            out.push(d);
        } else if w == "dia" && prev != "bom" && raw[i].ends_with(|c: char| c.is_alphanumeric()) && day_month(next(1)).is_none() {
            // "dia 12"; não "bom dia" nem "dia, 3 vans"
            if let Some(d) = next(1).parse::<u32>().ok().filter(|d| (1..=31).contains(d)) {
                out.push(Mention::Day(d, None));
                i += 1;
            }
        } else if let Some(&(_, k)) = WEEKDAYS.iter().find(|(p, _)| {
            w.strip_prefix(p) == Some("-feira") || (w == *p && (next(1) == "feira" || WEEKDAY_CUES.contains(&prev)))
        }) {
            out.push(Mention::Weekday(k));
        }
        i += 1;
    }
    out
}

/// "12/03" ou "12/03/2027".
fn day_month(w: &str) -> Option<Mention> {
    let mut it = w.split('/');
    let (d, m) = (it.next()?.parse::<u32>().ok()?, it.next()?.parse::<u32>().ok()?);
    if let Some(y) = it.next() {
        y.parse::<u32>().ok()?;
    }
    ((1..=31).contains(&d) && (1..=12).contains(&m) && it.next().is_none()).then_some(Mention::Day(d, Some(m)))
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// Valor ou data dito de dois jeitos: por falantes diferentes, ou na mesma fala com "ou".
/// `found` = (índice da fala, menção), na ordem da transcrição.
fn disputes(segs: &[Segment], found: &[(usize, Mention)], settled: &[Mention]) -> Vec<Gap> {
    let mut seen: Vec<(Mention, Mention)> = Vec::new();
    let mut out = Vec::new();
    for (a, &(ia, ma)) in found.iter().enumerate() {
        for &(ib, mb) in &found[a + 1..] {
            let (sa, sb) = (&segs[ia], &segs[ib]);
            if sb.start - sa.start > ma.window() {
                break;
            }
            if !ma.same_kind(mb) || ma.same(mb) || !ma.close(mb) {
                continue;
            }
            let disputed = if ia == ib {
                sa.text.to_lowercase().contains(" ou ")
            } else {
                matches!((sa.cluster, sb.cluster), (Some(x), Some(y)) if x != y)
            };
            if !disputed {
                continue;
            }
            // a ata já fechou um dos dois: não é dúvida
            let resolved = settled.iter().any(|s| s.same(ma)) != settled.iter().any(|s| s.same(mb));
            let repeated = seen.iter().any(|&(x, y)| (x.same(ma) && y.same(mb)) || (x.same(mb) && y.same(ma)));
            if !resolved && !repeated {
                seen.push((ma, mb));
                out.push(Gap { kind: ma.kind(), text: format!("{} ou {}?", capitalize(&ma.show()), mb.show()), at: Some(sa.start) });
            }
        }
    }
    out
}

/// Palavras de 4 letras ou mais, em minúsculas.
fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() >= 4).map(str::to_lowercase).collect()
}

/// A fala que mais se parece com o texto (pelo menos 2 palavras em comum; no empate, a primeira), para o ▶.
fn best_segment(segs: &[Segment], seg_words: &[Vec<String>], text: &str) -> Option<f64> {
    let want = words(text);
    seg_words
        .iter()
        .zip(segs)
        .map(|(ws, s)| (ws.iter().filter(|w| want.contains(w)).count(), s.start))
        .filter(|&(n, _)| n >= 2)
        .rev()
        .max_by_key(|&(n, _)| n)
        .map(|(_, t)| t)
}

/// Início da fala em que `t` cai; `None` se `t` passa do fim da transcrição.
fn snap(segs: &[Segment], t: f64) -> Option<f64> {
    let end = segs.iter().map(|s| s.end).fold(0.0, f64::max);
    if !(0.0..=end + 1.0).contains(&t) {
        return None;
    }
    segs.iter().rev().find(|s| s.start <= t + 0.5).or(segs.first()).map(|s| s.start)
}

/// Uma linha da lacuna: `[mm:ss] Rótulo: texto` (sem horário quando não há fala para tocar).
pub fn line(g: &Gap) -> String {
    let at = g.at.map(|t| format!("[{}] ", crate::minutes::mmss(t))).unwrap_or_default();
    format!("{at}{}: {}", g.kind.label(), g.text)
}

/// Confere as lacunas que a IA trouxe (`GapKind::Vago`), soma as detectadas por regra e ordena pelo horário.
pub fn review(m: &mut Minutes, segs: &[Segment]) {
    let found: Vec<(usize, Mention)> = segs.iter().enumerate().flat_map(|(i, s)| mentions(&s.text).into_iter().map(move |x| (i, x))).collect();
    let settled: Vec<Mention> = m.decisions.iter().chain(m.tasks.iter().map(|t| &t.text)).flat_map(|s| mentions(s)).collect();
    let mut out = disputes(segs, &found, &settled);
    let orphans: Vec<&str> = m.tasks.iter().filter(|t| t.assignee.is_none()).map(|t| t.text.as_str()).collect();
    if !orphans.is_empty() {
        let seg_words: Vec<Vec<String>> = segs.iter().map(|s| words(&s.text)).collect();
        out.extend(orphans.into_iter().map(|t| Gap { kind: GapKind::Responsavel, text: t.into(), at: best_segment(segs, &seg_words, t) }));
    }
    for g in std::mem::take(&mut m.gaps) {
        let Some(at) = g.at.and_then(|t| snap(segs, t)) else { continue };
        let cited = mentions(&g.text);
        let invented = cited.iter().any(|x| !found.iter().any(|(_, s)| s.same(*x)));
        // repetida: mesma fala de uma lacuna da regra, mesmo texto, ou só cita valores/datas de uma disputa já apontada.
        // Duas lacunas da IA na mesma fala ficam: a transcrição só marca o horário quando o falante muda.
        let dup = out.iter().any(|o| {
            (o.kind != GapKind::Vago && o.at == Some(at))
                || o.text.to_lowercase() == g.text.to_lowercase()
                || (o.kind != GapKind::Vago && !cited.is_empty() && cited.iter().all(|x| mentions(&o.text).iter().any(|y| y.same(*x))))
        });
        if !invented && !dup {
            out.push(Gap { at: Some(at), ..g });
        }
    }
    out.sort_by(|a, b| a.at.unwrap_or(f64::MAX).total_cmp(&b.at.unwrap_or(f64::MAX)));
    out.truncate(MAX_GAPS);
    m.gaps = out;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Task;

    fn seg(start: f64, cluster: i64, text: &str) -> Segment {
        Segment { start, end: start + 10.0, text: text.into(), cluster: Some(cluster) }
    }

    fn gap(kind: GapKind, text: &str, at: Option<f64>) -> Gap {
        Gap { kind, text: text.into(), at }
    }

    #[test]
    fn le_valores_e_datas_ditos_de_varios_jeitos() {
        use Mention::*;
        assert_eq!(mentions("O valor é R$ 450, ou R$480,50?"), vec![Money(45_000), Money(48_050)]);
        assert_eq!(mentions("Fica 2 mil reais, ou R$ 1.200 mil, e 300 reais."), vec![Money(200_000), Money(120_000_000), Money(30_000)]);
        assert_eq!(mentions("entrega dia 12, ou 15/03/2027, na sexta-feira ou segunda"), vec![Day(12, None), Day(15, Some(3)), Weekday(4), Weekday(0)]);
        assert!(mentions("Foram 3 vans e 45 minutos; 32/13 não é data.").is_empty());
        // ordinais e cumprimento não são data
        assert!(mentions("Bom dia, 3 vans. A segunda van sai antes; quinta opção descartada. Bom dia 4").is_empty());
        assert_eq!(mentions("Sexta feira ou na quarta, de segunda a sexta"), vec![Weekday(4), Weekday(2), Weekday(0)]);
        assert_eq!(brl(1_234_550), "R$ 12.345,50");
        assert_eq!(brl(45_000), "R$ 450");
    }

    #[test]
    fn valor_em_disputa_entre_falantes_vira_pergunta() {
        let segs = vec![
            seg(25.0, 0, "O valor por van fica em R$ 450 por trecho."),
            seg(38.0, 1, "Eu tinha anotado R$ 480 por trecho."),
            seg(60.0, 2, "O orçamento total é R$ 12.000."),
            seg(70.0, 1, "A entrega é na sexta ou na segunda?"),
            seg(84.0, 0, "Melhor sexta."),
        ];
        let mut m = Minutes::default();
        review(&mut m, &segs);
        assert_eq!(m.gaps, vec![gap(GapKind::Valor, "R$ 450 ou R$ 480?", Some(25.0)), gap(GapKind::Data, "Sexta ou segunda?", Some(70.0))]);
    }

    #[test]
    fn lacunas_da_ia_na_mesma_fala_ficam_e_a_repetida_sai() {
        let segs = vec![seg(25.0, 0, "Fica R$ 450 por trecho."), seg(38.0, 1, "Eu anotei R$ 480 por trecho."), seg(60.0, 0, "Estacionamento e pedágio a gente vê depois.")];
        let mut m = Minutes {
            gaps: vec![
                gap(GapKind::Vago, "R$ 450 ou R$ 480 por trecho ficou sem acordo", Some(38.0)), // mesma disputa da regra
                gap(GapKind::Vago, "Estacionamento ficou para depois", Some(60.0)),
                gap(GapKind::Vago, "Pedágio ficou para depois", Some(60.0)), // mesma fala, outro assunto
            ],
            ..Default::default()
        };
        review(&mut m, &segs);
        let texts: Vec<_> = m.gaps.iter().map(|g| g.text.as_str()).collect();
        assert_eq!(texts, vec!["R$ 450 ou R$ 480?", "Estacionamento ficou para depois", "Pedágio ficou para depois"]);
        assert!(mentions("R$ 92233720368547758 mil").is_empty(), "valor absurdo não estoura");
    }

    #[test]
    fn nao_pergunta_o_que_nao_esta_em_disputa() {
        // mesmo falante se corrigindo, valores distantes, longe no tempo, ou já fechado na decisão
        let segs = vec![
            seg(0.0, 0, "Custa R$ 450, aliás R$ 480."),
            seg(10.0, 1, "O total é R$ 12.000."),
            seg(300.0, 1, "Agora R$ 500."),
            seg(310.0, 0, "Prazo dia 12."),
            seg(320.0, 1, "Sim, 12/03."),
        ];
        let mut m = Minutes::default();
        review(&mut m, &segs);
        assert!(m.gaps.is_empty(), "{:?}", m.gaps);
        let segs = vec![seg(0.0, 0, "R$ 450."), seg(5.0, 1, "R$ 480.")];
        let mut m = Minutes { decisions: vec!["Fechado em R$ 480 por trecho".into()], ..Default::default() };
        review(&mut m, &segs);
        assert!(m.gaps.is_empty());
    }

    #[test]
    fn tarefa_sem_dono_aponta_a_fala_e_lacuna_da_ia_e_conferida() {
        let segs = vec![
            seg(0.0, 0, "Bom dia a todos."),
            seg(100.0, 1, "Alguém precisa mandar o mapa de embarque para o cliente."),
            seg(150.0, 0, "Aquele detalhe do estacionamento a gente vê depois, custa R$ 80."),
        ];
        let mut m = Minutes {
            tasks: vec![
                Task { text: "Mandar o mapa de embarque ao cliente".into(), ..Default::default() },
                Task { text: "Ligar para o hotel".into(), ..Default::default() },
                Task { text: "Reservar o motorista".into(), assignee: Some("Carla".into()), ..Default::default() },
            ],
            gaps: vec![
                gap(GapKind::Vago, "Estacionamento (R$ 80) ficou para depois", Some(155.0)),
                gap(GapKind::Vago, "Valor de R$ 500 por van", Some(2.0)), // valor nunca dito
                gap(GapKind::Vago, "Assunto depois do fim", Some(999.0)),   // horário fora da reunião
                gap(GapKind::Vago, "Sem horário", None),
            ],
            ..Default::default()
        };
        review(&mut m, &segs);
        assert_eq!(
            m.gaps,
            vec![
                gap(GapKind::Responsavel, "Mandar o mapa de embarque ao cliente", Some(100.0)),
                gap(GapKind::Vago, "Estacionamento (R$ 80) ficou para depois", Some(150.0)),
                gap(GapKind::Responsavel, "Ligar para o hotel", None),
            ]
        );
    }
}
