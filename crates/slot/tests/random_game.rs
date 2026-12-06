use slot::random_game::RandomGame;

#[test]
fn the_same_seed_picks_the_same_games() {
    let (mut a, mut b) = (RandomGame::new(7), RandomGame::new(7));
    for _ in 0..20 {
        assert_eq!(a.pick(10, None), b.pick(10, None));
    }
}

#[test]
fn nothing_to_pick_from_picks_nothing() {
    assert_eq!(RandomGame::new(1).pick(0, None), None);
}

#[test]
fn it_never_picks_the_one_to_avoid_unless_it_is_the_only_one() {
    let mut r = RandomGame::new(42);
    for avoid in 0..4 {
        for _ in 0..200 {
            let i = r.pick(4, Some(avoid)).unwrap();
            assert!(i < 4 && i != avoid);
        }
    }
    assert_eq!(r.pick(1, Some(0)), Some(0));
}

#[test]
fn every_game_gets_picked_in_time() {
    let mut r = RandomGame::new(3);
    let mut seen = [false; 5];
    for _ in 0..200 {
        seen[r.pick(5, None).unwrap()] = true;
    }
    assert!(seen.iter().all(|s| *s), "{seen:?}");
}
