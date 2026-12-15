# TP5 — Morpion et parallélisme

Prérequis : Rust stable récent et Cargo, dépendances rand 0.10 et Rayon 1.12. Le sujet est dans `TP5_Morpion_Parallelisme.pdf` 

- `src/main.rs` : moteur et stratégies du TP4, menu et routage des commandes, fournis.
- `src/tp5.rs` : six `todo!()` à compléter (Exercice 1 à 5). Minimax séquentiel, types, infrastructure de mesure et tests fournis.

```sh
cargo check
cargo run --release -- --help
cargo test -- --list
cargo run --release
```

Les tests associés aux TODO échouent volontairement. Validez dans l'ordre des exercices :

```sh
cargo test simulation_is_terminal_and_reproducible
cargo test sequential_counts_all_games
cargo test threads_match_sequential
cargo test mutex_matches_sequential
cargo test rayon_matches_sequential
cargo test minimax
cargo test
```

Mesures (après avoir terminé les exercices correspondants) :

```sh
cargo run --release -- tournoi 100000 4 seq
cargo run --release -- tournoi 100000 4 threads
cargo run --release -- tournoi 100000 4 mutex
cargo run --release -- tournoi 100000 4 rayon
cargo run --release -- tournoi 100000 4 all
cargo run --release -- minimax 12 4 9 all
```

Sans argument, le jeu interactif reprend les modes TP4, plus Minimax séquentiel (4) et parallèle (5). Le mode 5 nécessite la réalisation de l'exercice 5.

Aucun résultat de vitesse minimum exigé. `cargo fmt` puis `cargo fmt --check`.
