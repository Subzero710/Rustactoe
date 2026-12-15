//! TP5 : simulations reproductibles et Minimax parallele.
use super::*;
use rayon::prelude::*;
use std::{
    cmp::Reverse,
    hint::black_box,
    ops::Range,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

type Position = (usize, usize);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Statistics {
    wins_x: usize,
    wins_o: usize,
    draws: usize,
}

impl Statistics {
    fn record(&mut self, state: GameState) {
        match state {
            GameState::Won(Player::X) => self.wins_x += 1,
            GameState::Won(Player::O) => self.wins_o += 1,
            GameState::Draw => self.draws += 1,
            GameState::InProgress => panic!("Une partie doit etre terminee"),
        }
    }

    fn merge(mut self, other: Self) -> Self {
        self.wins_x += other.wins_x;
        self.wins_o += other.wins_o;
        self.draws += other.draws;
        self
    }

    fn total(&self) -> usize {
        self.wins_x + self.wins_o + self.draws
    }
}

// Exercice 1.1 : une partie sans affichage, avec deux strategies du TP4.
fn simulate_game(seed: u64) -> GameState {
    let mut game = TicTacToe::new(
        Box::new(RandomStrategy::with_seed(seed)),
        Box::new(RandomStrategy::with_seed(seed ^ 0x9E3779B97F4A7C15)),
    );

    while game.state() == GameState::InProgress {
        let (row, col) = game
            .request_move()
            .expect("IA sans E/S")
            .expect("Coup disponible");

        game.board
            .play(row, col, game.current_player)
            .expect("Coup legal");

        game.current_player = game.current_player.other();
        game.turn += 1;
    }

    game.state()
}

// Exercice 1.2 : une graine par numero de partie, independante du thread.
fn simulate_sequential(games: usize) -> Statistics {
    let mut stats = Statistics::default();

    for i in 0..games {
        stats.record(simulate_game(i as u64));
    }

    stats
}

// Fourni : partage exact, y compris si games % workers != 0.
// Aucun thread inutile pour un intervalle vide. workers doit etre > 0.
fn split_work(games: usize, workers: usize) -> Vec<Range<usize>> {
    assert!(workers > 0);
    let workers = workers.min(games);
    if workers == 0 {
        return Vec::new();
    }
    let (q, r) = (games / workers, games % workers);
    (0..workers)
        .map(|w| {
            let start = w * q + w.min(r);
            let len = q + if w < r { 1 } else { 0 };
            start..start + len
        })
        .collect()
}

// Exercice 2 : chaque thread possede ses statistiques, fusion apres join.
fn simulate_threads(games: usize, workers: usize) -> Statistics {
        let mut handles = Vec::new();

        for range in split_work(games, workers) {
            handles.push(thread::spawn(move || {
                let mut local = Statistics::default();
                for i in range {
                    local.record(simulate_game(i as u64));
                }
                local
            }));
        }

        let mut stats = Statistics::default();
        for handle in handles {
            stats = stats.merge(handle.join().expect("thread en erreur"));
        }

        stats
}

// Exercice 3 : architecture volontairement plus synchronisee (un verrou par partie).
fn simulate_mutex(games: usize, workers: usize) -> Statistics {
        let shared = Arc::new(Mutex::new(Statistics::default()));
        let mut handles = Vec::new();

        for range in split_work(games, workers) {
            let shared = Arc::clone(&shared);

            handles.push(thread::spawn(move || {
                for i in range {
                    let state = simulate_game(i as u64);
                    shared.lock()
                        .expect("mutex empoisonne")
                        .record(state);
                }
            }));
        }

        for handle in handles {
            handle.join().expect("thread en erreur");
        }

        let stats = *shared.lock().expect("mutex empoisonne");
        stats
}

// Exercice 4 : Rayon utilise le pool configure par le programme appelant.
fn simulate_rayon(games: usize) -> Statistics {
    todo!("Exercice 4 : map, fold et reduce")
}

// Minimax FOURNI. depth compte les coups individuels restants.
// Un gain rapide est prefere a un gain tardif ; une defaite tardive
// est preferee a une defaite rapide. A l'horizon : evaluation neutre.
fn minimax(board: &Board, current: Player, root: Player, depth: usize) -> i32 {
    if let Some(winner) = board.winner() {
        let value = 10 + depth as i32;
        return if winner == root { value } else { -value };
    }
    if depth == 0 || board.is_full() {
        return 0;
    }
    let scores = board.available_moves().into_iter().map(|(row, col)| {
        let mut next = board.clone();
        next.play(row, col, current).expect("coup legal");
        minimax(&next, current.other(), root, depth - 1)
    });
    if current == root {
        scores.max().expect("coup disponible")
    } else {
        scores.min().expect("coup disponible")
    }
}

fn score_move(board: &Board, player: Player, pos: Position, depth: usize) -> i32 {
    let mut next = board.clone();
    next.play(pos.0, pos.1, player).expect("coup legal");
    minimax(&next, player.other(), player, depth - 1)
}

// Fourni : departage stable, plus petit couple (ligne, colonne) a score egal.
fn best_move(scores: Vec<(Position, i32)>) -> Option<Position> {
    scores
        .into_iter()
        .max_by_key(|&(pos, score)| (score, Reverse(pos)))
        .map(|(pos, _)| pos)
}

pub(super) struct MinimaxStrategy {
    pub(super) depth: usize,
}

impl Strategy for MinimaxStrategy {
    fn choose_move(&mut self, board: &Board, player: Player) -> io::Result<Option<Position>> {
        if board.winner().is_some() || board.is_full() {
            return Ok(None);
        }
        let depth = self.depth.clamp(1, 9);
        let scores = board
            .available_moves()
            .iter()
            .map(|&pos| (pos, score_move(board, player, pos, depth)))
            .collect();
        Ok(best_move(scores))
    }
    fn name(&self) -> &'static str {
        "Minimax sequentiel"
    }
}

pub(super) struct ParallelMinimaxStrategy {
    pub(super) depth: usize,
}

impl Strategy for ParallelMinimaxStrategy {
    fn choose_move(&mut self, board: &Board, player: Player) -> io::Result<Option<Position>> {
        if board.winner().is_some() || board.is_full() {
            return Ok(None);
        }
        let depth = self.depth.clamp(1, 9);
        // Exercice 5 : seules les branches a la racine sont paralleles.
        todo!("Exercice 5 : evaluer les coups a la racine en parallele")
    }
    fn name(&self) -> &'static str {
        "Minimax parallele"
    }
}

// Infrastructure de mesure FOURNIE (EX6).
fn timed<T>(f: impl FnOnce() -> T) -> (T, Duration) {
    let start = Instant::now();
    let result = black_box(f());
    (result, start.elapsed())
}

fn median(mut times: [Duration; 3]) -> Duration {
    times.sort_unstable();
    times[1]
}

fn measure<T: PartialEq + std::fmt::Debug>(mut f: impl FnMut() -> T) -> (T, Duration) {
    let (first, t1) = timed(&mut f);
    let (second, t2) = timed(&mut f);
    let (third, t3) = timed(&mut f);
    assert_eq!(first, second, "resultat non reproductible");
    assert_eq!(first, third, "resultat non reproductible");
    (first, median([t1, t2, t3]))
}

fn report(name: &str, time: Duration, baseline: Option<Duration>, workers: usize) {
    print!("{name:12} {:10.3} ms", time.as_secs_f64() * 1000.0);
    if let Some(base) = baseline {
        if !time.is_zero() {
            let speedup = base.as_secs_f64() / time.as_secs_f64();
            print!(
                "  S={speedup:.3}  E={:.1}%",
                speedup / workers as f64 * 100.0
            );
        }
    }
    println!();
}

fn input_error(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn positive(arg: Option<&String>, default: usize) -> io::Result<usize> {
    match arg {
        None => Ok(default),
        Some(s) => s
            .parse::<usize>()
            .ok()
            .filter(|&n| n > 0)
            .ok_or_else(|| input_error("Entier strictement positif attendu")),
    }
}

pub(super) fn run_cli(args: &[String]) -> io::Result<()> {
    let command = args[0].as_str();
    if command == "--help" || command == "-h" {
        println!("tournoi [parties=100000] [threads] [seq|threads|mutex|rayon|all]\nminimax [repetitions=12] [threads] [profondeur=9] [seq|parallel|all]\nSans argument : morpion interactif.");
        return Ok(());
    }
    if !matches!(command, "tournoi" | "minimax") {
        return Err(input_error("Commande inconnue. Utilisez --help."));
    }
    let default_workers = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let count = positive(args.get(1), if command == "tournoi" { 100_000 } else { 12 })?;
    let workers = positive(args.get(2), default_workers)?;
    // Pool initialise hors mesure ; meme nombre de threads que les versions natives.
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .map_err(io::Error::other)?;
    println!(
        "{} threads demandes ; parallelisme disponible : {}",
        workers, default_workers
    );
    println!("Medianes de 3 executions ; utilisez --release.");
    if command == "tournoi" {
        let mode = args.get(3).map(String::as_str).unwrap_or("all");
        if !matches!(mode, "seq" | "threads" | "mutex" | "rayon" | "all") || args.len() > 4 {
            return Err(input_error("Mode tournoi invalide"));
        }
        let mut baseline = None;
        let mut expected = None;
        for name in ["seq", "threads", "mutex", "rayon"] {
            if mode != "all" && mode != name {
                continue;
            }
            let (stats, duration) = measure(|| match name {
                "seq" => simulate_sequential(count),
                "threads" => simulate_threads(count, workers),
                "mutex" => simulate_mutex(count, workers),
                "rayon" => pool.install(|| simulate_rayon(count)),
                _ => unreachable!(),
            });
            assert_eq!(stats.total(), count);
            if let Some(expected) = expected {
                assert_eq!(stats, expected);
            } else {
                expected = Some(stats);
            }
            report(name, duration, baseline, workers);
            println!(
                "  X={} O={} nuls={} total={}",
                stats.wins_x,
                stats.wins_o,
                stats.draws,
                stats.total()
            );
            if name == "seq" {
                baseline = Some(duration);
            }
        }
    } else {
        let depth = positive(args.get(3), 9)?;
        let mode = args.get(4).map(String::as_str).unwrap_or("all");
        if depth > 9 || !matches!(mode, "seq" | "parallel" | "all") || args.len() > 5 {
            return Err(input_error("Profondeur 1..9 ; mode seq|parallel|all"));
        }
        let board = Board::new();
        let mut expected = None;
        let mut baseline = None;
        for name in ["seq", "parallel"] {
            if mode != "all" && mode != name {
                continue;
            }
            let workload = || {
                let mut strategy: Box<dyn Strategy> = if name == "seq" {
                    Box::new(MinimaxStrategy { depth })
                } else {
                    Box::new(ParallelMinimaxStrategy { depth })
                };
                (0..count)
                    .map(|_| {
                        strategy
                            .choose_move(black_box(&board), Player::X)
                            .expect("IA sans E/S")
                    })
                    .collect::<Vec<_>>()
            };
            let (moves, duration) = measure(|| {
                if name == "seq" {
                    workload()
                } else {
                    pool.install(workload)
                }
            });
            if let Some(ref previous) = expected {
                assert_eq!(&moves, previous);
            } else {
                expected = Some(moves.clone());
            }
            report(name, duration, baseline, workers);
            println!(
                "  profondeur={depth}, recherches={count}, premier coup={:?}",
                moves[0]
            );
            if name == "seq" {
                baseline = Some(duration);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_covers_all_games() {
        assert_eq!(split_work(10, 3), vec![0..4, 4..7, 7..10]);
        assert_eq!(split_work(2, 8), vec![0..1, 1..2]);
        assert!(split_work(0, 4).is_empty());
    }
    #[test]
    fn simulation_is_terminal_and_reproducible() {
        for seed in 0..30 {
            let a = simulate_game(seed);
            assert_ne!(a, GameState::InProgress);
            assert_eq!(a, simulate_game(seed));
        }
    }
    #[test]
    fn sequential_counts_all_games() {
        assert_eq!(simulate_sequential(0), Statistics::default());
        assert_eq!(simulate_sequential(103).total(), 103);
    }
    #[test]
    fn threads_match_sequential() {
        for (n, p) in [(0, 4), (3, 8), (103, 1), (103, 4)] {
            assert_eq!(simulate_threads(n, p), simulate_sequential(n));
        }
    }
    #[test]
    fn mutex_matches_sequential() {
        for (n, p) in [(0, 4), (3, 8), (103, 1), (103, 4)] {
            assert_eq!(simulate_mutex(n, p), simulate_sequential(n));
        }
    }
    #[test]
    fn rayon_matches_sequential() {
        for n in [0, 1, 103] {
            assert_eq!(simulate_rayon(n), simulate_sequential(n));
        }
    }
    #[test]
    fn minimax_wins_and_blocks() {
        let mut b = Board::new();
        b.play(0, 0, Player::X).unwrap();
        b.play(0, 1, Player::X).unwrap();
        b.play(1, 1, Player::O).unwrap();
        let mut ai = MinimaxStrategy { depth: 9 };
        assert_eq!(ai.choose_move(&b, Player::X).unwrap(), Some((0, 2)));
        assert_eq!(ai.choose_move(&b, Player::O).unwrap(), Some((0, 2)));
    }
    #[test]
    fn parallel_minimax_matches_and_preserves_board() {
        let mut board = Board::new();
        board.play(1, 1, Player::X).unwrap();
        board.play(0, 0, Player::O).unwrap();
        let before = board.grid;
        for depth in [1, 2, 5, 9] {
            let mut seq = MinimaxStrategy { depth };
            let mut par = ParallelMinimaxStrategy { depth };
            let a = seq.choose_move(&board, Player::X).unwrap();
            assert_eq!(a, par.choose_move(&board, Player::X).unwrap());
            assert!(board.available_moves().contains(&a.unwrap()));
            assert_eq!(board.grid, before);
        }
    }
    #[test]
    fn terminal_minimax_has_no_move() {
        let mut board = Board::new();
        for col in 0..3 {
            board.play(0, col, Player::X).unwrap();
        }
        assert_eq!(
            MinimaxStrategy { depth: 9 }
                .choose_move(&board, Player::O)
                .unwrap(),
            None
        );
        assert_eq!(
            ParallelMinimaxStrategy { depth: 9 }
                .choose_move(&board, Player::O)
                .unwrap(),
            None
        );
    }
}
