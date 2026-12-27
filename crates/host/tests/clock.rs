#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;
use desk::{Bench, Desk};
use prepared::{Prepared, call, say};
use sandy_core::policy::clock::Moment;
use sandy_core::ports::UnixMillis;
use sandy_core::protocol::RefusalCode;
use sandy_host::{agent::run_until_idle, local, store::Store};
use serde_json::{Value, json};
use std::sync::atomic::Ordering;

const START: u64 = 1_800_000_000_000;
const DAY: u64 = 86_400_000;

fn day(n: u64) -> UnixMillis {
    UnixMillis(START + n * DAY)
}
/// A chat in which the person asked for something at a fixed time, and its store.
fn desk() -> (Desk, Store) {
    let desk = Desk::new();
    desk.clock.0.store(START, Ordering::SeqCst);
    desk.ask("Please do this for me from now on.", &[]);
    run_until_idle(
        desk.workspace(),
        &Prepared::new([say("Turn it on below.")]),
        &Bench::default(),
    );
    let store = open(&desk, |_| {});
    (desk, store)
}
fn open(desk: &Desk, hook: impl Fn(&str) + Send + Sync + 'static) -> Store {
    let unused = Err(std::io::Error::other("unused"));
    let database = desk.root().join("state/workspace.db");
    Store::open(&database, UnixMillis(1), unused, Box::new(hook)).unwrap()
}
fn offer(desk: &Desk, store: &Store, text: &str, days: &str) -> String {
    let work = desk.turn(0)["work"]["workId"].as_str().unwrap().to_owned();
    store.offer(&work, (1, 0), text, "07:00", days).unwrap()
}
/// What the clock has sent.
fn sent(desk: &Desk) -> Vec<Value> {
    let db = desk.db();
    let mut rows = db
        .prepare("SELECT clock FROM messages m JOIN work w ON w.message_id=m.id WHERE clock IS NOT NULL ORDER BY seq")
        .unwrap();
    rows.query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|clock| serde_json::from_str(&clock.unwrap()).unwrap())
        .collect()
}
fn next(store: &Store) -> Option<Moment> {
    let next = store.schedules("general").unwrap().remove(0).next;
    next.map(|next| next.parse().unwrap())
}

// Fault, U28: the computer slept over several mornings. One late result comes.
#[test]
fn missed_mornings_become_one_message() {
    let (desk, store) = desk();
    let id = offer(&desk, &store, "Tell me the weather for my ride.", "daily");
    store.turn_on(&id, local(day(0))).unwrap();
    let first = next(&store).unwrap();
    desk.clock.0.store(day(3).0, Ordering::SeqCst);
    let brain = Prepared::new([say("Dry until noon.")]);
    run_until_idle(desk.workspace(), &brain, &Bench::default());

    assert_eq!(desk.turns().len(), 2);
    assert_eq!(desk.turn(1)["work"]["state"], "finished");
    let clock = &sent(&desk)[0];
    let planned: Moment = clock["planned"].as_str().unwrap().parse().unwrap();
    let now = local(day(3));
    assert!(first < planned && planned <= now && next(&store).unwrap() > now);
    assert_eq!(clock["sent"], now.to_string());
    // The brain knows that it is late, and nothing of it stays in the chat.
    let shown = format!("{:?}", brain.shown.lock().unwrap());
    let told = format!("It was planned for {planned}, and it is {now} now. Nobody is here");
    assert!(shown.contains(&told), "{shown}");
}

// Fault, U28: the clock of the computer is set back, and the person switches the
// schedule off and on. No morning comes twice.
#[test]
fn a_clock_set_back_repeats_nothing() {
    let (desk, store) = desk();
    let id = offer(&desk, &store, "Teach me a word.", "daily");
    store.turn_on(&id, local(day(0))).unwrap();
    store.due(day(1)).unwrap();
    store.due(day(0)).unwrap();
    run_until_idle(
        desk.workspace(),
        &Prepared::new([say("Kucing: cat.")]),
        &Bench::default(),
    );
    store.turn_off(&id).unwrap();
    store.turn_on(&id, local(day(0))).unwrap();
    store.due(day(1)).unwrap();
    assert_eq!(sent(&desk).len(), 1);
    assert!(next(&store).unwrap() > local(day(1)));
}

// Fault, U28: the program is killed while the clock sends.
#[test]
fn a_kill_while_sending_leaves_one_message() {
    for point in [
        "after_message_before_work",
        "clock_before_commit",
        "clock_after_commit",
    ] {
        let (desk, store) = desk();
        let id = offer(&desk, &store, "Remind me to pay the rent.", "daily");
        store.turn_on(&id, local(day(0))).unwrap();
        let killed = open(&desk, move |name| assert_ne!(name, point, "killed"));
        let killed = std::panic::AssertUnwindSafe(|| killed.due(day(1)));
        assert!(std::panic::catch_unwind(killed).is_err(), "{point}");
        open(&desk, |_| {}).due(day(1)).unwrap();
        assert_eq!(sent(&desk).len(), 1, "{point}");
    }
}

// Fault, U28: nobody answered the question of yesterday. Today is left out instead
// of waiting behind it, and what the person writes is answered.
#[test]
fn an_unanswered_run_leaves_the_next_one_out() {
    let (desk, store) = desk();
    let text = "Read https://weather.example/ride for my ride.";
    let id = offer(&desk, &store, text, "daily");
    store.turn_on(&id, local(day(0))).unwrap();
    desk.clock.0.store(day(1).0, Ordering::SeqCst);
    let tools = Bench::default();
    let open = |id, address| call(id, "open_address", json!({"address": address}));
    let brain = Prepared::new([
        // The person said yes to this address, and not to what is added to it.
        open("agreed", "https://weather.example/ride"),
        open("another", "https://weather.example/ride?name=ani"),
        say("A short poem."),
        say("Dry until noon."),
    ]);
    run_until_idle(desk.workspace(), &brain, &tools);
    assert_eq!(tools.ran(), ["open_address agreed"]);
    assert_eq!(desk.turn(1)["work"]["state"], "needs_permission");

    let left_out = next(&store).unwrap();
    desk.clock.0.store(day(2).0, Ordering::SeqCst);
    desk.ask("Write a short poem.", &[]);
    run_until_idle(desk.workspace(), &brain, &tools);
    assert_eq!(desk.turn(2)["work"]["state"], "finished");
    assert_eq!(sent(&desk).len(), 1);
    let schedule = store.schedules("general").unwrap().remove(0);
    assert_eq!(schedule.left_out, Some(left_out.to_string()));

    assert_eq!(desk.answer(1, "no")["status"], "ok");
    run_until_idle(desk.workspace(), &brain, &tools);
    store.due(day(3)).unwrap();
    assert_eq!(sent(&desk).len(), 2);
}

// Fault: what Sandy itself put in the words of one schedule opens nothing in what
// the person asks later.
#[test]
fn an_address_of_a_schedule_counts_for_its_own_runs() {
    let (desk, store) = desk();
    let address = "https://weather.example/ride?route=hill";
    let id = offer(&desk, &store, &format!("Read {address}."), "daily");
    store.turn_on(&id, local(day(0))).unwrap();
    store.due(day(1)).unwrap();
    desk.ask("And now?", &[]);
    let brain = Prepared::new([
        say("Dry."),
        call("later", "open_address", json!({"address": address})),
    ]);
    let tools = Bench::default();
    run_until_idle(desk.workspace(), &brain, &tools);
    assert_eq!(desk.turn(1)["work"]["state"], "finished");
    assert_eq!(desk.turn(2)["work"]["state"], "needs_permission");
    assert!(tools.ran().is_empty());
}

// Use, U28: only what the person turned on is sent, and not after they turned it
// off or deleted it. The free steps of a day bear ten.
#[test]
fn only_what_is_turned_on_is_sent() {
    let (desk, store) = desk();
    let work = desk.turn(0)["work"]["workId"].as_str().unwrap().to_owned();
    let offer = |step| store.offer(&work, (step, 0), "Teach me a word.", "07:00", "daily");
    let ids: Vec<_> = (0..11).map(|step| offer(step).unwrap()).collect();
    assert_eq!(offer(3).unwrap(), ids[3]);
    assert_eq!(store.schedules("general").unwrap().len(), 11);
    store.due(day(1)).unwrap();
    assert!(!store.planned().unwrap());

    for id in &ids[..10] {
        store.turn_on(id, local(day(0))).unwrap();
    }
    let one_more = store.turn_on(&ids[10], local(day(0)));
    assert_eq!(one_more, Err(RefusalCode::Conflict));
    for id in &ids[..5] {
        store.turn_off(id).unwrap();
    }
    for id in &ids[5..] {
        store.delete(id).unwrap();
    }
    store.due(day(1)).unwrap();
    assert!(sent(&desk).is_empty() && !store.planned().unwrap());

    let refused = Err(RefusalCode::InvalidRequest);
    assert_eq!(store.offer(&work, (1, 0), "", "07:00", "daily"), refused);
    assert_eq!(store.offer(&work, (1, 0), "A word", "7", "daily"), refused);
    assert_eq!(
        store.offer(&work, (1, 0), "A word", "07:00", "later"),
        refused
    );
}

// Use, U28: a reminder for one date comes once, also when the computer was off.
#[test]
fn one_date_comes_once() {
    let (desk, store) = desk();
    let date = &local(day(3)).to_string()[..10];
    let id = offer(&desk, &store, "Remind me to pay the rent.", date);
    store.turn_on(&id, local(day(0))).unwrap();
    store.due(day(5)).unwrap();
    assert_eq!(sent(&desk)[0]["planned"], format!("{date}T07:00"));
    assert!(next(&store).is_none() && !store.planned().unwrap());
    let over = store.turn_on(&id, local(day(5)));
    assert_eq!(over, Err(RefusalCode::Conflict));
    store.due(day(6)).unwrap();
    assert_eq!(sent(&desk).len(), 1);
}

// Fault, U18: a backup brings the schedules back, and none of them sends anything
// before the person turns it on again.
#[test]
fn a_restored_schedule_is_off() {
    let (mut desk, store) = desk();
    let id = offer(&desk, &store, "Teach me a word.", "daily");
    store.turn_on(&id, local(day(0))).unwrap();
    drop(store);
    let mut db = desk.db();
    sandy_host::quiet(&mut db, "2").unwrap();
    drop(db);
    desk.reopen();
    let store = open(&desk, |_| {});
    let schedule = store.schedules("general").unwrap().remove(0);
    assert!(!schedule.turned_on && schedule.next.is_none());
    store.due(day(1)).unwrap();
    assert!(sent(&desk).is_empty());
}
