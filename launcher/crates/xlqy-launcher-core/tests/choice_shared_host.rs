//! A host whose line all players share, beside a slower one where everybody
//! has the same speed: the shared one looks good until others come.

mod common;

use std::fs;
use std::sync::Barrier;
use std::time::{Duration, Instant};

use common::hosts::{Mirror, Run};
use common::slow_http::Behaviour;
use xlqy_launcher_core::choice::ChoicePolicy;
use xlqy_launcher_core::ops;
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::transport::DefaultTransport;

const PLAYERS: usize = 10;
const SHARED: u64 = 2_500_000;
const OWN: u64 = 400_000;
const FILES: u64 = 30;

#[test]
fn ten_players_share_a_host_without_jumping_together() {
    // Arrange: every player has its own way to the source.
    let line = |total| Behaviour { total, honor_range: true, ..Behaviour::default() };
    let shared = Mirror::new(line(SHARED));
    let sources: Vec<Mirror> = (0..PLAYERS).map(|_| Mirror::new(line(OWN))).collect();
    let mut mirrors: Vec<&Mirror> = sources.iter().collect();
    mirrors.push(&shared);
    let run = Run::new(&sources[0].server.base, &mirrors, &[&shared.server.base], FILES);
    let bytes: u64 = run.manifest.blobs.iter().map(|blob| blob.stored_length).sum();
    let all_shared = (bytes * PLAYERS as u64) as f64 / SHARED as f64;
    let mut alone = run.cfg.clone();
    alone.download.concurrency = 6;
    alone.download.choose = None;
    alone.root = run.dir.path().join("alone");
    let started = Instant::now();
    ops::update(&alone, &DefaultTransport::new(), &Progress::default()).unwrap();
    let own = started.elapsed().as_secs_f64();
    let start = Barrier::new(PLAYERS);

    // Act
    let played: Vec<(Duration, Vec<String>)> = std::thread::scope(|scope| {
        let players = sources.iter().enumerate().map(|(i, source)| {
            let mut cfg = run.cfg.clone();
            cfg.root = run.dir.path().join(format!("player{i}"));
            cfg.base_urls = vec![source.server.base.clone()];
            cfg.download.concurrency = 6;
            cfg.download.choose = Some(ChoicePolicy { piece: 64 * 1024, look_after: Duration::from_secs(1), ..ChoicePolicy::default() });
            let start = &start;
            scope.spawn(move || {
                start.wait();
                let started = Instant::now();
                ops::update(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();
                let took = started.elapsed();
                let log = fs::read_to_string(cfg.layout().log_file()).unwrap();
                (took, log.lines().filter(|line| line.contains("download source: ")).map(str::to_owned).collect())
            })
        });
        let players: Vec<_> = players.collect();
        players.into_iter().map(|player| player.join().unwrap()).collect()
    });

    // Assert
    let took: Vec<f64> = played.iter().map(|(took, _)| took.as_secs_f64()).collect();
    let better = own.min(all_shared);
    let lines: Vec<&String> = played.iter().flat_map(|(_, lines)| lines).collect();
    println!("own way alone {own:.1} s, shared alone {all_shared:.1} s; took {took:.1?}\n{lines:#?}");
    assert!(took.iter().sum::<f64>() / PLAYERS as f64 <= better, "{took:.1?}");
    assert!(took.iter().all(|&took| took <= better * 1.1 + 1.0), "{took:.1?}");
    assert!(played.iter().all(|(_, lines)| lines.len() <= 5), "{lines:#?}");
    let mut seconds = std::collections::HashMap::new();
    for line in lines.iter().filter(|line| line.contains("instead of")) {
        *seconds.entry(line.split(' ').next().unwrap()).or_insert(0) += 1;
    }
    assert!(seconds.values().all(|&n| n <= PLAYERS / 2), "{seconds:?}");
}
