//! Shows what's playing and takes commands, one per line (a file can be piped in).
//!   cargo run -p som --example ouvir
use base::*;
use std::{io::BufRead, sync::mpsc::{Sender, channel}, time::{Duration, Instant}};

const HELP: &str = "play | next | previous | seek SECONDS | volume 0-100 | shuffle on/off | repeat off/all/one | address spotify:… | front | apps | choose ID/auto | state | cover FILE | wait SECONDS | quit";
enum In { News, Line(String) }

fn main() {
    let (tx, rx) = channel(); let (news, start) = (tx.clone(), Instant::now());
    let players = sound::Players::start(std::sync::Arc::new(move || { let _ = news.send(In::News); }));
    println!("{HELP}");
    std::thread::spawn(move || read(tx));
    let show = |p: &sound::Players| {
        let n = p.now(); let pos = n.position();
        let t = n.track.as_ref().map_or("nothing".into(), |t| format!("{} | {} | {} | {}/{} s | cover {} | {:?}", t.title, t.artist, t.album, pos as f32 / 1000.0, t.duration_ms as f32 / 1000.0,
            match &t.art { Art::None => "none".into(), Art::Url(u) => u.clone(), Art::File(f) => f.display().to_string(), Art::Bytes(b) => format!("{} KB", b.len() / 1024) }, t.key));
        println!("{:7.2} [{}{}] {} {t} | vol {:?} | shuffle {:?} | repeat {:?} | seek {}", start.elapsed().as_secs_f32(), n.app, if p.closed() { ", closed" } else { "" },
            if n.playing { "PLAYING" } else { "stopped" }, n.volume, n.shuffle, n.repeat, n.can_seek);
    };
    show(&players);
    for i in rx {
        let In::Line(l) = i else { show(&players); continue };
        let (c, a) = l.trim().split_once(' ').unwrap_or((l.trim(), "")); let a = a.trim();
        println!("{:7.2} > {l}", start.elapsed().as_secs_f32());
        let send = |c| { players.send(c); show(&players); };
        match c {
            "play" => send(Command::PlayPause), "next" => send(Command::Next), "previous" => send(Command::Previous), "front" => send(Command::Open),
            "seek" => send(Command::Seek((a.parse::<f32>().unwrap_or(0.0) * 1000.0) as u64)),
            // "volume 10 90": drags from one to the other
            "volume" => { let v: Vec<u8> = a.split(' ').filter_map(|x| x.parse().ok()).collect(); match v[..] { [a, b] => { for n in a..b { players.send(Command::Volume(n)); } send(Command::Volume(b)) } [a] => send(Command::Volume(a)), _ => {} } }
            "shuffle" => send(Command::Shuffle(a == "on")),
            "repeat" => send(Command::Repeat(match a { "all" => Repeat::All, "one" => Repeat::One, _ => Repeat::Off })),
            "address" => send(Command::Play(a.into())),
            "apps" => for s in players.sources() { println!("        {} = {}", s.id, s.name); },
            "choose" => { players.choose((a != "auto").then(|| a.into())); show(&players); }
            "state" => show(&players),
            "cover" => if let Some(Track { art: Art::Bytes(b), .. }) = players.now().track { println!("        {:?}", std::fs::write(a, &b)); },
            "quit" => break,
            "" => {}
            _ => println!("{HELP}"),
        }
    }
}

fn read(tx: Sender<In>) {
    for l in std::io::stdin().lock().lines().map_while(Result::ok) {
        if let Some(s) = l.trim().strip_prefix("wait ") { std::thread::sleep(Duration::from_secs_f32(s.parse().unwrap_or(1.0))); continue; }
        if tx.send(In::Line(l)).is_err() { return; }
    }
}
