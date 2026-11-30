//! Protótipo da legenda ao vivo (docs/ao-vivo.md). Só a interface: os dados são SIMULADOS, sem áudio,
//! sem rede e sem modelo. Mostra a sobreposição por cima de outras janelas, o seletor de idioma,
//! as cores por falante e como o nome do falante aparece depois de ~2 s de fala.
//!
//! `cargo run -p meet-app --example legenda -- [--idioma pt|en|es] [--sem-original] [--pular SEG] [--opaco]`
//! `--opaco` desliga a transparência (útil sem compositor, como no Xvfb).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{Color, ModelRc, PhysicalPosition, SharedString, Timer, TimerMode, VecModel};

slint::slint! {
    #[edition = "1.19"]
    export struct SpeakerChip { name: string, tint: color, provisional: bool, talking: bool }

    export struct Cap {
        speaker: string,
        tint: color,
        // a voz ainda não foi comparada com as vozes salvas (precisa de ~2 s de fala)
        provisional: bool,
        orig: string,
        en: string,
        es: string,
        // a frase ainda está sendo falada: o texto pode mudar
        partial: bool,
        // a tradução desta frase já chegou (só se traduz frase fechada)
        tr-ready: bool,
    }

    component Pill inherits Rectangle {
        in property <string> label;
        in property <bool> selected;
        callback clicked;
        height: 24px;
        width: t.preferred-width + 20px;
        border-radius: 12px;
        background: selected ? #5b8cff : ta.has-hover ? #ffffff1f : #ffffff10;
        t := Text { width: parent.width; height: parent.height; horizontal-alignment: center; vertical-alignment: center; text: root.label; color: selected ? #ffffff : #c9cfd8; font-size: 12px; font-weight: selected ? 700 : 500; }
        ta := TouchArea { clicked => { root.clicked(); } mouse-cursor: pointer; }
    }

    component Chip inherits Rectangle {
        in property <SpeakerChip> s;
        height: 24px;
        width: row.preferred-width;
        border-radius: 12px;
        background: s.talking ? s.tint.with-alpha(0.22) : transparent;
        border-width: s.provisional ? 1px : 0px;
        border-color: s.tint.with-alpha(0.55);
        row := HorizontalLayout {
            padding-left: 8px;
            padding-right: 10px;
            spacing: 6px;
            VerticalLayout { alignment: center; Rectangle { width: 8px; height: 8px; border-radius: 4px; background: s.tint; } }
            Text {
                text: s.provisional ? s.name + "?" : s.name;
                color: s.talking ? #ffffff : #aab2bf;
                font-size: 12px;
                font-weight: s.talking ? 700 : 500;
                font-italic: s.provisional;
                vertical-alignment: center;
            }
        }
    }

    component CapRow inherits HorizontalLayout {
        in property <Cap> cap;
        in property <int> lang; // 0 original, 1 inglês, 2 espanhol
        in property <bool> show-original;
        in property <length> size;
        property <bool> translating: lang != 0;
        property <string> tr: lang == 1 ? cap.en : cap.es;
        spacing: 12px;
        VerticalLayout {
            width: 96px;
            padding-top: root.size * 0.22;
            Text {
                text: cap.provisional ? cap.speaker + "?" : cap.speaker;
                color: cap.tint;
                font-size: root.size * 0.6;
                font-weight: 800;
                font-italic: cap.provisional;
                horizontal-alignment: right;
                overflow: elide;
            }
            Rectangle { vertical-stretch: 1; }
        }
        VerticalLayout {
            spacing: 2px;
            Text {
                // traduzindo: enquanto a frase não fecha, mostra o original esmaecido
                text: !translating ? cap.orig + (cap.partial ? " ▍" : "")
                    : cap.tr-ready ? root.tr
                    : cap.orig + " …";
                color: translating && !cap.tr-ready ? #ffffffa6 : #ffffff;
                font-italic: translating && !cap.tr-ready;
                font-size: root.size;
                font-weight: 500;
                wrap: word-wrap;
            }
            if root.translating && root.show-original && cap.tr-ready: Text {
                text: cap.orig;
                color: #ffffff80;
                font-size: root.size * 0.6;
                wrap: word-wrap;
            }
        }
    }

    export component Legenda inherits Window {
        title: "RenanMeet · Legenda ao vivo";
        no-frame: true;
        always-on-top: true;
        width: 980px;
        height: 240px;
        in property <bool> opaque;
        in property <[SpeakerChip]> speakers;
        in property <[Cap]> lines;
        in property <string> clock: "00:00";
        in property <string> footer;
        in-out property <int> lang: 0;
        in-out property <bool> show-original: true;
        in-out property <length> size: 22px;
        callback drag(length, length);
        callback close-window();
        background: opaque ? #0b0d12 : transparent;

        panel := Rectangle {
            background: opaque ? #0b0d12 : #0b0d12e0;
            border-radius: opaque ? 0 : 14px;
            border-width: opaque ? 0 : 1px;
            border-color: #ffffff1a;

            // arrastar por qualquer ponto vazio da legenda
            TouchArea {
                mouse-cursor: move;
                moved => { root.drag(self.mouse-x - self.pressed-x, self.mouse-y - self.pressed-y); }
            }

            VerticalLayout {
                padding: 14px;
                padding-bottom: 8px;
                spacing: 10px;

                HorizontalLayout {
                    height: 24px;
                    spacing: 8px;
                    Rectangle {
                        width: live.preferred-width + 18px;
                        border-radius: 12px;
                        background: #ef51592e;
                        live := HorizontalLayout {
                            x: 9px;
                            width: self.preferred-width;
                            height: parent.height;
                            spacing: 6px;
                            VerticalLayout { alignment: center; Rectangle { width: 8px; height: 8px; border-radius: 4px; background: #ef5159; } }
                            Text { text: "AO VIVO " + root.clock; color: #ffb3b7; font-size: 12px; font-weight: 700; vertical-alignment: center; }
                        }
                    }
                    for s in root.speakers: Chip { s: s; }
                    Rectangle { horizontal-stretch: 1; }
                    Text { text: "Legenda em"; color: #8b93a1; font-size: 12px; vertical-alignment: center; }
                    Pill { label: "Original (PT)"; selected: root.lang == 0; clicked => { root.lang = 0; } }
                    Pill { label: "EN"; selected: root.lang == 1; clicked => { root.lang = 1; } }
                    Pill { label: "ES"; selected: root.lang == 2; clicked => { root.lang = 2; } }
                    Rectangle { width: 6px; }
                    Pill {
                        label: root.show-original ? "Com original" : "Sem original";
                        selected: false;
                        opacity: root.lang == 0 ? 0.35 : 1;
                        clicked => { if root.lang != 0 { root.show-original = !root.show-original; } }
                    }
                    Pill { label: "A−"; clicked => { root.size = max(16px, root.size - 2px); } }
                    Pill { label: "A+"; clicked => { root.size = min(34px, root.size + 2px); } }
                    Pill { label: "✕"; clicked => { root.close-window(); } }
                }

                // frases: a mais nova embaixo; as antigas saem por cima
                Rectangle {
                    vertical-stretch: 1;
                    clip: true;
                    stack := VerticalLayout {
                        width: parent.width;
                        height: self.preferred-height;
                        y: parent.height - self.height;
                        spacing: 8px;
                        for c[i] in root.lines: CapRow {
                            cap: c;
                            lang: root.lang;
                            show-original: root.show-original;
                            size: root.size;
                            opacity: i == root.lines.length - 1 ? 1 : 0.62;
                        }
                    }
                }

                Text { text: root.footer; color: #5f6774; font-size: 10px; horizontal-alignment: right; }
            }
        }
    }
}

/// Falantes da simulação. `saved`: a voz está nas vozes salvas (o app troca o rótulo pelo nome).
struct Who {
    saved: Option<&'static str>,
    rgb: (u8, u8, u8),
}

/// Mesmas cores da paleta do app (`main.rs`, `PALETTE`).
const WHO: [Who; 3] = [
    Who { saved: Some("Renan"), rgb: (79, 140, 255) },
    Who { saved: Some("Ana"), rgb: (48, 164, 108) },
    Who { saved: None, rgb: (245, 166, 35) },
];

struct Utt {
    who: usize,
    pt: &'static str,
    en: &'static str,
    es: &'static str,
}

const SCRIPT: [Utt; 7] = [
    Utt { who: 0, pt: "Bom dia, pessoal. Vamos começar pela agenda de hoje.", en: "Good morning, everyone. Let's start with today's agenda.", es: "Buenos días a todos. Empecemos por la agenda de hoy." },
    Utt { who: 1, pt: "Antes disso, o relatório de novembro já foi enviado para o cliente.", en: "Before that, the November report has already been sent to the client.", es: "Antes de eso, el informe de noviembre ya se envió al cliente." },
    Utt { who: 0, pt: "Ótimo. Então o primeiro ponto é o atraso na entrega do aplicativo.", en: "Great. So the first item is the delay in delivering the app.", es: "Genial. Entonces el primer punto es el retraso en la entrega de la aplicación." },
    Utt { who: 2, pt: "O atraso foi no servidor de testes, que caiu na quinta-feira.", en: "The delay was on the test server, which went down on Thursday.", es: "El retraso fue en el servidor de pruebas, que se cayó el jueves." },
    Utt { who: 1, pt: "Consegue me mandar a nova data até amanhã à tarde?", en: "Can you send me the new date by tomorrow afternoon?", es: "¿Puedes enviarme la nueva fecha antes de mañana por la tarde?" },
    Utt { who: 2, pt: "Consigo, sim. Acredito que fica para a próxima segunda.", en: "Yes, I can. I think it will be next Monday.", es: "Sí, puedo. Creo que quedará para el próximo lunes." },
    Utt { who: 0, pt: "Fechado. Eu anoto como tarefa e seguimos para o orçamento.", en: "Done. I'll note it as a task and we'll move on to the budget.", es: "Hecho. Lo anoto como tarea y pasamos al presupuesto." },
];

/// Ritmo simulado: ~2,6 palavras/s; a frase fecha 0,35 s depois da última palavra (fim de fala detectado)
/// e a tradução chega 0,7 s depois de fechar. Valores típicos de um serviço na nuvem (docs/ao-vivo.md).
const WORD: f64 = 0.38;
const ENDPOINT: f64 = 0.35;
const TRANSLATE: f64 = 0.7;
const GAP: f64 = 0.9;
/// Fala acumulada para comparar a voz com as salvas.
const IDENTIFY_AFTER: f64 = 2.0;
const SHOWN: usize = 3;

struct Timing {
    start: f64,
    end: f64,
}

fn timeline() -> Vec<Timing> {
    let mut t = 0.6;
    SCRIPT
        .iter()
        .map(|u| {
            let end = t + u.pt.split_whitespace().count() as f64 * WORD;
            let out = Timing { start: t, end };
            t = end + GAP;
            out
        })
        .collect()
}

fn total(tl: &[Timing]) -> f64 {
    tl.last().map_or(0.0, |l| l.end + ENDPOINT + TRANSLATE + 3.0)
}

/// Rótulo do falante no instante `t`: "Falante N" até juntar fala suficiente; depois o nome salvo (ou fica "Falante N").
fn label(who: usize, t: f64, tl: &[Timing]) -> (String, bool, bool) {
    let spoken: f64 = SCRIPT
        .iter()
        .zip(tl)
        .filter(|(u, _)| u.who == who)
        .map(|(_, w)| (t.min(w.end) - w.start).max(0.0))
        .sum();
    let provisional = spoken < IDENTIFY_AFTER;
    let name = match (provisional, WHO[who].saved) {
        (false, Some(n)) => n.to_string(),
        _ => format!("Falante {}", who + 1),
    };
    (name, provisional, spoken > 0.0)
}

fn tint(who: usize) -> Color {
    let (r, g, b) = WHO[who].rgb;
    Color::from_rgb_u8(r, g, b)
}

/// O que a legenda mostra no instante `t` (segundos desde o início da simulação).
fn frame(t: f64, tl: &[Timing]) -> (Vec<Cap>, Vec<SpeakerChip>) {
    let started: Vec<usize> = (0..SCRIPT.len()).filter(|&i| tl[i].start <= t).collect();
    let caps = started[started.len().saturating_sub(SHOWN)..]
        .iter()
        .map(|&i| {
            let (u, w) = (&SCRIPT[i], &tl[i]);
            let words = (((t - w.start) / WORD).floor() as usize + 1).min(u.pt.split_whitespace().count());
            let (name, provisional, _) = label(u.who, t, tl);
            let fin = w.end + ENDPOINT;
            Cap {
                speaker: name.into(),
                tint: tint(u.who),
                provisional,
                orig: u.pt.split_whitespace().take(words).collect::<Vec<_>>().join(" ").into(),
                en: u.en.into(),
                es: u.es.into(),
                partial: t < fin,
                tr_ready: t >= fin + TRANSLATE,
            }
        })
        .collect();
    let talking = started.last().filter(|&&i| t < tl[i].end + ENDPOINT).map(|&i| SCRIPT[i].who);
    let chips = (0..WHO.len())
        .filter_map(|w| {
            let (name, provisional, heard) = label(w, t, tl);
            heard.then(|| SpeakerChip { name: name.into(), tint: tint(w), provisional, talking: talking == Some(w) })
        })
        .collect();
    (caps, chips)
}

fn arg(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn flag(name: &str) -> bool {
    std::env::args().any(|a| a == name)
}

fn main() -> Result<(), slint::PlatformError> {
    let ui = Legenda::new()?;
    ui.set_opaque(flag("--opaco"));
    ui.set_lang(match arg("--idioma").as_deref() {
        Some("en") => 1,
        Some("es") => 2,
        _ => 0,
    });
    ui.set_show_original(!flag("--sem-original"));
    ui.set_footer(
        format!("DEMONSTRAÇÃO · dados simulados · fala→texto ~0,4 s · tradução +0,7 s · protótipo v{}", env!("CARGO_PKG_VERSION")).into(),
    );

    let tl = timeline();
    let skip = arg("--pular").and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
    let t0 = Rc::new(RefCell::new(Instant::now().checked_sub(Duration::from_secs_f64(skip.max(0.0))).unwrap_or_else(Instant::now)));
    let lines = Rc::new(VecModel::<Cap>::default());
    let chips = Rc::new(VecModel::<SpeakerChip>::default());
    ui.set_lines(ModelRc::from(lines.clone()));
    ui.set_speakers(ModelRc::from(chips.clone()));

    let last = RefCell::new((Vec::<Cap>::new(), Vec::<SpeakerChip>::new(), SharedString::new()));
    let weak = ui.as_weak();
    let tick = move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut t = t0.borrow().elapsed().as_secs_f64();
        if t > total(&tl) {
            *t0.borrow_mut() = Instant::now(); // recomeça a demonstração
            t = 0.0;
        }
        let (caps, sp) = frame(t, &tl);
        let clock: SharedString = format!("{:02}:{:02}", t as u64 / 60, t as u64 % 60).into();
        let mut prev = last.borrow_mut();
        // só mexe nos modelos quando algo mudou: sem redesenho à toa
        if prev.0 != caps {
            lines.set_vec(caps.clone());
            prev.0 = caps;
        }
        if prev.1 != sp {
            chips.set_vec(sp.clone());
            prev.1 = sp;
        }
        if prev.2 != clock {
            ui.set_clock(clock.clone());
            prev.2 = clock;
        }
    };
    tick();
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_millis(80), tick);

    let weak = ui.as_weak();
    ui.on_drag(move |dx, dy| {
        let Some(ui) = weak.upgrade() else { return };
        let w = ui.window();
        let (p, s) = (w.position(), w.scale_factor());
        w.set_position(PhysicalPosition::new(p.x + (dx * s) as i32, p.y + (dy * s) as i32));
    });
    ui.on_close_window(|| {
        let _ = slint::quit_event_loop();
    });
    ui.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nome_so_depois_de_fala_suficiente() {
        let tl = timeline();
        let (caps, _) = frame(tl[0].start + 0.5, &tl);
        assert_eq!((caps[0].speaker.as_str(), caps[0].provisional), ("Falante 1", true));
        let (caps, _) = frame(tl[0].start + IDENTIFY_AFTER + 0.1, &tl);
        assert_eq!((caps[0].speaker.as_str(), caps[0].provisional), ("Renan", false));
    }

    #[test]
    fn voz_desconhecida_fica_como_falante_n() {
        let tl = timeline();
        let (caps, _) = frame(tl[3].end, &tl);
        let last = caps.last().unwrap();
        assert_eq!((last.speaker.as_str(), last.provisional), ("Falante 3", false));
    }

    #[test]
    fn traducao_so_depois_da_frase_fechar() {
        let tl = timeline();
        let (caps, _) = frame(tl[0].end, &tl);
        assert!(caps[0].partial && !caps[0].tr_ready);
        let (caps, _) = frame(tl[0].end + ENDPOINT + TRANSLATE + 0.01, &tl);
        assert!(!caps[0].partial && caps[0].tr_ready);
        assert_eq!(caps[0].orig.as_str(), SCRIPT[0].pt);
    }

    #[test]
    fn mostra_no_maximo_tres_frases() {
        let tl = timeline();
        let (caps, _) = frame(total(&tl), &tl);
        assert_eq!(caps.len(), SHOWN);
    }
}
