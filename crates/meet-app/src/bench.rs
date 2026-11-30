//! Medição da interface sem tela (só com `--features bench`): o mesmo App, o mesmo código de estado (`Ctx`)
//! e o mesmo renderizador por software do app real, desenhando num buffer em memória.
//! Uso: `RENANMEET_DATA_DIR=<pasta do seed_bench> RENANMEET_GROQ_KEY=x renanmeet bench [escala]`

use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::Result;
use slint::platform::software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType};
use slint::platform::{Platform, PlatformError, WindowAdapter, WindowEvent};
use slint::{LogicalPosition, PhysicalSize};

use super::*;

struct Bench(Rc<MinimalSoftwareWindow>);

impl Platform for Bench {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

struct Screen {
    w: Rc<MinimalSoftwareWindow>,
    buf: Vec<PremultipliedRgbaColor>,
    width: usize,
}

impl Screen {
    /// Desenha o que mudou; devolve o tempo em ms.
    fn frame(&mut self) -> f64 {
        let t = Instant::now();
        slint::platform::update_timers_and_animations();
        let width = self.width;
        let buf = &mut self.buf;
        self.w.draw_if_needed(|r| {
            r.render(buf, width);
        });
        ms(t)
    }

    /// Deixa as animações terminarem e conta os quadros redesenhados em 1 s sem mexer em nada (esperado: 0).
    fn idle(&mut self, ctx: &Rc<RefCell<Ctx>>) -> (usize, bool) {
        self.settle();
        let mut drawn = 0;
        let until = Instant::now() + Duration::from_secs(1);
        while Instant::now() < until {
            ctx.borrow_mut().poll();
            slint::platform::update_timers_and_animations();
            let (buf, width) = (&mut self.buf, self.width);
            drawn += usize::from(self.w.draw_if_needed(|r| {
                r.render(buf, width);
            }));
            std::thread::sleep(Duration::from_millis(16));
        }
        (drawn, self.w.window().has_active_animations())
    }

    /// Deixa as animações de entrada terminarem antes de medir.
    fn settle(&mut self) {
        let until = Instant::now() + Duration::from_millis(600);
        while Instant::now() < until {
            self.frame();
            std::thread::sleep(Duration::from_millis(16));
        }
    }

    fn scroll(&mut self, x: f32, y: f32, dy: f32) {
        let position = LogicalPosition::new(x, y);
        self.w.dispatch_event(WindowEvent::PointerMoved { position });
        self.w.dispatch_event(WindowEvent::PointerScrolled { position, delta_x: 0.0, delta_y: dy });
    }
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn rss_mb() -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("VmRSS:")).and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok()))
        .map(|kb| kb / 1024.0)
        .unwrap_or(0.0)
}

fn stats(v: &[f64]) -> String {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let avg = s.iter().sum::<f64>() / s.len() as f64;
    format!("média {avg:.1} ms · p95 {:.1} ms · máx {:.1} ms", s[(s.len() * 95 / 100).min(s.len() - 1)], s[s.len() - 1])
}

pub fn run() -> Result<()> {
    let scale: f32 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let (lw, lh) = (1180.0, 760.0);
    let (pw, ph) = ((lw * scale) as u32, (lh * scale) as u32);
    let t0 = Instant::now();
    let w = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    slint::platform::set_platform(Box::new(Bench(w.clone()))).map_err(|e| anyhow!("{e}"))?;
    w.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: scale });
    w.set_size(PhysicalSize::new(pw, ph));
    let mut sc = Screen { w: w.clone(), buf: vec![PremultipliedRgbaColor::default(); (pw * ph) as usize], width: pw as usize };

    let ui = App::new()?;
    let ctx = build_ctx(&ui, None)?;
    wire(&ui, &ctx);
    ui.show()?;
    sc.frame();
    let startup = ms(t0);
    println!("escala {scale} ({pw}x{ph})");
    println!("abrir até o 1º quadro: {startup:.1} ms · RAM {:.1} MB", rss_mb());

    let t = Instant::now();
    ui.invoke_set_view("config".into());
    let f = sc.frame();
    println!("abrir Ajustes (lê o cofre de senhas): {:.1} ms", ms(t).max(f));
    ui.invoke_set_view("reuniao".into());
    sc.frame();

    let t = Instant::now();
    ui.invoke_select("pesada-1h".into());
    let a = ms(t);
    let f = sc.frame();
    println!("abrir a reunião de 1 h (aba Ata): {:.1} ms (estado {a:.1} + quadro {f:.1})", a + f);

    sc.settle();
    let t = Instant::now();
    ui.set_tab("transcricao".into());
    let f = sc.frame();
    println!("trocar para a aba Transcrição (1.200 falas): {:.1} ms · RAM {:.1} MB", ms(t).max(f), rss_mb());

    sc.settle();
    let mut v = vec![];
    for i in 0..40 {
        sc.scroll(760.0, 420.0, if i < 20 { -160.0 } else { 160.0 });
        v.push(sc.frame());
    }
    println!("rolar a transcrição (40 passos): {}", stats(&v));

    let mut v = vec![];
    for i in 0..40 {
        sc.scroll(160.0, 420.0, if i < 20 { -160.0 } else { 160.0 });
        v.push(sc.frame());
    }
    println!("rolar a lista de reuniões (151 itens): {}", stats(&v));

    let mut v = vec![];
    for _ in 0..20 {
        let t = Instant::now();
        ctx.borrow_mut().refresh_list();
        sc.frame();
        v.push(ms(t));
    }
    println!("atualizar a lista (a cada 1 s durante o processamento): {}", stats(&v));

    let mut v = vec![];
    for _ in 0..10 {
        let t = Instant::now();
        ui.invoke_toggle_task(0);
        sc.frame();
        v.push(ms(t));
    }
    println!("marcar tarefa (na aba Transcrição aberta): {}", stats(&v));

    let mut v = vec![];
    for k in 0..10 {
        let t = Instant::now();
        ui.set_query(if k % 2 == 0 { "cronograma" } else { "" }.into());
        ui.invoke_search(ui.get_query());
        sc.frame();
        v.push(ms(t));
    }
    println!("buscar (FTS + lista): {}", stats(&v));

    for (view, tab) in [("reuniao", "ata"), ("reuniao", "transcricao"), ("reuniao", "falantes"), ("vozes", "ata"), ("config", "ata")] {
        ui.invoke_set_view(view.into());
        ui.set_tab(tab.into());
        let (drawn, animating) = sc.idle(&ctx);
        println!("parado em {view}/{tab}: {drawn} quadros em 1 s · animação ativa: {animating}");
    }
    ui.invoke_set_view("reuniao".into());
    sc.frame();

    // play: o tempo que a interface fica parada até devolver o controle (o app real não desenha nesse meio)
    let t = Instant::now();
    ui.invoke_toggle_play();
    let blocked = ms(t);
    // espera (no máx. 60 s) a condição, rodando o mesmo `poll` do app
    let wait = |sc: &mut Screen, t: Instant, cond: &dyn Fn(&Ctx) -> bool| {
        while t.elapsed() < Duration::from_secs(60) {
            ctx.borrow_mut().poll();
            sc.frame();
            if cond(&ctx.borrow()) {
                return ms(t);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        f64::NAN
    };
    let ready = wait(&mut sc, t, &|c| c.player.duration() > 0.0);
    let sound = wait(&mut sc, t, &|c| c.player.playing() && !c.player.waiting());
    println!("dar play na reunião de 1 h: interface parada {blocked:.1} ms · áudio pronto em {ready:.1} ms · paplay iniciado em {sound:.1} ms");
    // arrastar para perto do fim, ainda não convertido
    let t2 = Instant::now();
    ui.invoke_seek(3000.0);
    let far = wait(&mut sc, t2, &|c| c.player.playing() && !c.player.waiting());
    println!("arrastar para 50:00 durante a conversão: tocando em {far:.1} ms (posição {:.0} s)", ctx.borrow().player.position());
    ctx.borrow_mut().drop_audio();
    // cancelar: trocar de reunião no meio de uma conversão não deixa arquivo nem thread
    ui.invoke_toggle_play();
    wait(&mut sc, Instant::now(), &|c| c.player.duration() > 0.0);
    ui.invoke_select("leve-000".into());
    std::thread::sleep(Duration::from_millis(500));
    let left = std::fs::read_dir(data_dir().join("tmp")).map(|d| d.count()).unwrap_or(0);
    let threads = std::fs::read_dir("/proc/self/task").map(|d| d.count()).unwrap_or(0);
    println!("trocar de reunião no meio da conversão: {left} arquivo(s) em tmp, {threads} thread(s)");
    let mut c = ctx.borrow_mut();
    c.drop_audio();
    println!("RAM final: {:.1} MB", rss_mb());
    Ok(())
}
