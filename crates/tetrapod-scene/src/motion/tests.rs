//! The times and the stops of sections 4.1 and 4.2 of the research note, with
//! invented clocks.

use super::*;

fn at(seconds: f32) -> Duration {
    Duration::from_secs_f32(seconds)
}

fn told(told: Told) -> Story {
    Story::of(told)
}

fn with_prints(told: Told, prints: u8) -> Story {
    Story {
        prints,
        ..Story::of(told)
    }
}

fn flying(done: f32, speed: f32) -> Story {
    Story {
        done,
        speed,
        prints: 3,
        ..Story::of(Told::Flight)
    }
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

/// A scene that rests in `from`, told `to` at 10 s.
fn changed(from: Story, to: Story) -> Play {
    let mut play = Play::new(at(0.0), from);
    play.tell(at(10.0), to);
    play
}

/// The last moment in `(from, to)` seconds where `next` is not `None`.
fn stops_by(play: &Play, from: f32, to: f32) -> f32 {
    let mut last = from;
    let mut t = from;
    while t < to {
        if play.frame(at(t)).next.is_some() {
            last = t;
        }
        t += 0.05;
    }
    last
}

#[test]
fn the_ground_goes_by_at_the_speed_of_the_bytes() {
    assert!((ground_speed(12.0) - 129.1).abs() < 0.5);
    assert!((ground_speed(100.0) - 200.3).abs() < 0.5);
    assert_eq!(ground_speed(0.0), 40.0);
    assert_eq!(ground_speed(1e9), 240.0);
    assert_eq!(speed_share(40.0), 0.0);
    assert_eq!(speed_share(240.0), 1.0);
}

// Section 4.1, one test per row.

#[test]
fn home_rests_until_touched_then_stops_12_seconds_later() {
    let mut play = Play::new(at(0.0), told(Told::Home));
    let rest = play.frame(at(1.0));
    assert_eq!(rest.next, None);
    assert!(rest.is_still());
    play.touch(at(20.0));
    let awake = play.frame(at(25.0));
    assert!(awake.next.is_some() && awake.steam > 0.99);
    assert!(!awake.is_still(), "the vapour is drawn from the layers");
    // It slows down between 10 and 12 s, then nothing is drawn.
    let slowing = play.frame(at(31.0)).steam;
    assert!(slowing > 0.05 && slowing < 0.95, "{slowing}");
    assert!(stops_by(&play, 20.0, 40.0) < 32.5);
    assert_eq!(play.frame(at(33.0)).next, None);
    assert!(play.frame(at(33.0)).is_still());
}

#[test]
fn the_ramp_rests_like_home() {
    let mut play = changed(told(Told::Home), with_prints(Told::Ramp, 3));
    assert!(play.frame(at(10.2)).next.is_some());
    assert!(stops_by(&play, 10.0, 40.0) < 23.0);
    play.touch(at(30.0));
    assert!(play.frame(at(35.0)).next.is_some());
    assert_eq!(play.frame(at(43.0)).next, None);
}

#[test]
fn asking_keeps_the_ramp_closed_and_rests_like_home() {
    let play = changed(with_prints(Told::Ramp, 3), with_prints(Told::Asking, 3));
    let closed = play.frame(at(10.6));
    assert!(near(closed.ramp, 1.0));
    assert!(closed.prints.iter().all(|(_, up)| near(*up, 1.0)));
    assert!(stops_by(&play, 10.0, 40.0) < 23.0);
    let rest = play.frame(at(24.0));
    assert_eq!(rest.next, None);
    // The closed ramp has no still picture: it stays drawn from its layers.
    assert!(near(rest.shown[0].live, 1.0));
}

#[test]
fn a_flight_moves_as_long_as_bytes_do() {
    let mut play = Play::new(at(0.0), flying(0.3, 12.0));
    for t in [1.0, 60.0, 600.0] {
        let frame = play.frame(at(t));
        assert_eq!(frame.next, Some(MOVING), "{t}");
        assert!(near(frame.speed, ground_speed(12.0)));
    }
    // Nothing for 5 s: the ground stops in 1.2 s, the beads too, then rest.
    play.tell(
        at(700.0),
        Story {
            silent: true,
            ..flying(0.3, 12.0)
        },
    );
    let stopped = play.frame(at(701.3));
    assert!(stopped.speed < 0.5 && stopped.beads < 0.01, "{stopped:?}");
    assert!(near(stopped.jets, 0.55));
    assert_eq!(stopped.next, None);
    assert!(stopped.is_still(), "at rest the flight is its still");
}

#[test]
fn an_arrival_lives_3_seconds_then_is_a_still() {
    let play = changed(flying(0.99, 12.0), told(Told::Arrival));
    assert!(play.frame(at(12.0)).next.is_some());
    assert!(!play.frame(at(12.0)).is_still());
    assert!(stops_by(&play, 10.0, 30.0) < 14.6);
    let rest = play.frame(at(15.0));
    assert_eq!(rest.next, None);
    assert!(rest.is_still());
}

#[test]
fn a_visitor_hovers_10_seconds_then_is_a_still() {
    let play = changed(told(Told::Home), told(Told::Landing));
    assert!(play.frame(at(15.0)).next.is_some());
    assert!(stops_by(&play, 10.0, 40.0) < 22.0);
    let rest = play.frame(at(23.0));
    assert_eq!(rest.next, None);
    assert!(rest.is_still());
}

#[test]
fn a_visitor_found_waiting_keeps_its_engines_on_when_touched() {
    // The window opens on a request that came while it was closed.
    let mut play = Play::new(at(0.0), told(Told::Landing));
    play.touch(at(5.0));
    let frame = play.frame(at(6.0));
    let landing = frame
        .shown
        .iter()
        .find(|shown| shown.scene == Scene::Landing);
    assert!(landing.is_some_and(|shown| shown.live > 0.99), "{frame:?}");
    assert!(near(frame.visitor_jets, 1.0), "{frame:?}");
    assert!(near(frame.visitor, 0.0), "{frame:?}");
}

#[test]
fn a_visitor_comes_down_with_the_bytes_and_stops_at_the_end() {
    let mut play = changed(told(Told::Landing), told(Told::Settling));
    for (t, done) in [(11.0, 0.2), (12.0, 0.6), (13.0, 0.9)] {
        play.tell(
            at(t),
            Story {
                done,
                ..told(Told::Settling)
            },
        );
        assert!(play.frame(at(t + 0.1)).next.is_some());
        assert!(near(play.frame(at(t + 0.7)).visitor, 0.10 * done));
    }
    play.tell(
        at(14.0),
        Story {
            done: 1.0,
            ..told(Told::Settling)
        },
    );
    let down = play.frame(at(15.5));
    assert!(near(down.visitor, 0.10) && down.visitor_jets < 0.01);
    assert_eq!(play.frame(at(16.0)).next, None);
}

// Section 4.2, one test per row.

#[test]
fn home_to_ramp_dissolves_in_350_ms_and_each_photo_follows_90_ms_later() {
    let play = changed(told(Told::Home), with_prints(Told::Ramp, 5));
    let middle = play.frame(at(10.175));
    let part = middle.weight(Scene::Ramp);
    assert!(part > 0.3 && part < 0.7, "{part}");
    assert!(middle.grow > 0.95, "both places grow in the middle");
    let done = play.frame(at(10.36));
    assert!(near(done.weight(Scene::Ramp), 1.0) && near(done.grow, 0.0));
    for i in 0..5 {
        let start = 10.0 + 0.09 * i as f32;
        assert!(near(play.frame(at(start)).prints[i].0, 0.0), "{i}");
        assert!(near(play.frame(at(start + 0.42)).prints[i].0, 1.0), "{i}");
    }
}

#[test]
fn ramp_to_asking_sends_the_photos_up_then_closes_in_500_ms() {
    let play = changed(with_prints(Told::Ramp, 5), with_prints(Told::Asking, 5));
    assert!(near(play.frame(at(10.29)).ramp, 0.0));
    let first = play.frame(at(10.25)).prints[0].1;
    let last = play.frame(at(10.25)).prints[4].1;
    assert!(
        first > 0.99 && last < 0.5,
        "one after another: {first} {last}"
    );
    let done = play.frame(at(10.5));
    assert!(near(done.ramp, 1.0));
    assert!(done.prints.iter().all(|(_, up)| near(*up, 1.0)));
}

#[test]
fn asking_to_flight_takes_1900_ms_through_the_dust() {
    use takeoff::*;
    let play = changed(with_prints(Told::Asking, 3), flying(0.0, 12.0));
    let frame = |dt: f32| play.frame(at(10.0 + dt));
    assert!(near(END, 1.9));
    assert!(near(frame(ENGINES).fire, 1.0));
    assert!(near(frame(ENGINES).lift, 0.0));
    assert!(near(frame(ENGINES + LIFT).lift, 1.0));
    assert!(near(frame(DUST_FROM).dust, 0.0));
    // The dust closes during the last 200 ms of the lift.
    assert!(frame(ENGINES + LIFT - 0.01).dust > 0.2);
    assert!(near(frame(CLOSED).dust, 1.0) && near(frame(OPENS).dust, 1.0));
    assert!(near(frame(SWITCH - 0.01).weight(Scene::Ramp), 1.0));
    assert!(near(frame(SWITCH + 0.001).weight(Scene::Flight), 1.0));
    assert!(near(frame(END).dust, 0.0) && near(frame(END).climb, 0.0));
    // The ship comes from below as the dust opens.
    assert!(frame(OPENS + 0.2).climb > 0.1);
    assert!(frame(END + 1.0).speed > 100.0);
}

#[test]
fn flight_to_arrival_brings_the_terrace_in_900_ms() {
    let play = changed(flying(0.99, 12.0), told(Told::Arrival));
    let middle = play.frame(at(10.45));
    assert!(middle.terrace > 0.2 && middle.terrace < 0.8);
    let done = play.frame(at(10.9));
    assert!(near(done.weight(Scene::Arrival), 1.0));
    assert!(near(done.terrace, 1.0) && near(done.lamp, 1.0) && near(done.jets, 0.5));
    assert!(play.frame(at(10.5)).beads < 0.01);
}

#[test]
fn arrival_to_home_dissolves_in_400_ms() {
    let play = changed(told(Told::Arrival), told(Told::Home));
    assert!(play.frame(at(10.2)).weight(Scene::Home) > 0.3);
    assert!(near(play.frame(at(10.4)).weight(Scene::Home), 1.0));
}

#[test]
fn a_cut_flight_lands_again_in_1200_ms() {
    let play = changed(flying(0.5, 12.0), with_prints(Told::Ramp, 2));
    assert!(near(play.frame(at(10.5)).dust, 1.0));
    assert!(near(play.frame(at(10.49)).weight(Scene::Flight), 1.0));
    let under = play.frame(at(10.51));
    assert!(near(under.weight(Scene::Ramp), 1.0) && near(under.ramp, 0.0));
    let done = play.frame(at(11.2));
    assert!(near(done.dust, 0.0) && near(done.fire, 0.0));
    assert!(near(done.prints[0].0, 1.0) && near(done.prints[2].0, 0.0));
}

#[test]
fn a_cancelled_flight_goes_home_in_900_ms() {
    let play = changed(flying(0.5, 12.0), told(Told::Home));
    assert!(near(play.frame(at(10.4)).dust, 1.0));
    assert!(near(play.frame(at(10.41)).weight(Scene::Home), 1.0));
    assert!(near(play.frame(at(10.9)).dust, 0.0));
}

#[test]
fn a_visitor_dissolves_in_then_comes_down_in_900_ms() {
    let play = changed(told(Told::Home), told(Told::Landing));
    assert!(near(play.frame(at(10.0)).visitor, -0.45));
    assert!(near(play.frame(at(10.35)).weight(Scene::Landing), 1.0));
    assert!(play.frame(at(10.8)).visitor < -0.05);
    assert!(near(play.frame(at(11.25)).visitor, 0.0));
}

#[test]
fn a_visitor_that_landed_leaves_for_home_in_500_ms() {
    let play = changed(
        Story {
            done: 1.0,
            ..told(Told::Settling)
        },
        told(Told::Home),
    );
    assert!(near(play.frame(at(10.2)).visitor_jets, 0.0));
    assert!(play.frame(at(10.15)).puff > 0.9);
    assert!(near(play.frame(at(10.5)).weight(Scene::Home), 1.0));
}

#[test]
fn a_refused_visitor_rises_out_in_900_ms() {
    let play = changed(told(Told::Landing), told(Told::Home));
    assert!(near(play.frame(at(10.9)).visitor, -0.6));
    assert!(play.frame(at(10.45)).weight(Scene::Landing) > 0.99);
    assert!(near(play.frame(at(10.9)).weight(Scene::Home), 1.0));
}

// The rules under the table.

/// What the picture shows of `frame`: the weight of each scene, and the values
/// of the scenes that show.
fn seen(frame: &Frame) -> Vec<(String, f32)> {
    let mut out = Vec::new();
    for scene in Scene::ALL {
        out.push((format!("{scene:?}"), frame.weight(scene)));
    }
    out.push(("dust".into(), frame.dust));
    out.push(("grow".into(), frame.grow));
    for shown in frame.shown.iter().filter(|shown| shown.weight > 0.01) {
        out.push((format!("{:?} live", shown.scene), shown.live));
        let values: Vec<(&str, f32)> = match shown.scene {
            Scene::Ramp => vec![
                ("ramp", frame.ramp),
                ("fire", frame.fire),
                ("lift", frame.lift),
                ("puff", frame.puff),
            ],
            Scene::Flight => vec![
                ("climb", frame.climb),
                ("jets", frame.jets),
                ("speed", frame.speed / 100.0),
                ("light", frame.light.0 / 100.0),
                ("beads", frame.beads),
            ],
            Scene::Arrival => vec![
                ("jets", frame.jets),
                ("terrace", frame.terrace),
                ("lamp", frame.lamp),
            ],
            Scene::Landing => vec![
                ("visitor", frame.visitor),
                ("visitor jets", frame.visitor_jets),
            ],
            Scene::Home | Scene::Waiting => Vec::new(),
        };
        out.extend(values.into_iter().map(|(name, v)| (name.to_string(), v)));
        if shown.scene == Scene::Ramp {
            for (i, (arrive, up)) in frame.prints.iter().enumerate() {
                out.push((format!("print {i}"), *arrive));
                out.push((format!("print {i} up"), *up));
            }
        }
    }
    out
}

/// Each change of the table, and a new event in its middle: nothing jumps.
#[test]
fn an_event_in_the_middle_of_a_change_goes_on_from_where_it_is() {
    let ramp = with_prints(Told::Ramp, 3);
    let asking = with_prints(Told::Asking, 3);
    let settled = Story {
        done: 1.0,
        ..told(Told::Settling)
    };
    let changes: [(Story, Story, f32); 11] = [
        (told(Told::Home), ramp, 0.35),
        (ramp, asking, 0.5),
        (asking, flying(0.0, 12.0), 1.9),
        (flying(0.99, 12.0), told(Told::Arrival), 0.9),
        (told(Told::Arrival), told(Told::Home), 0.4),
        (flying(0.5, 12.0), ramp, 1.2),
        (flying(0.5, 12.0), told(Told::Home), 0.9),
        (told(Told::Home), told(Told::Landing), 1.25),
        (settled, told(Told::Home), 0.5),
        (told(Told::Landing), told(Told::Home), 0.9),
        (told(Told::Landing), told(Told::Settling), 0.6),
    ];
    let events = [
        told(Told::Home),
        ramp,
        asking,
        flying(0.2, 30.0),
        told(Told::Arrival),
        told(Told::Landing),
        told(Told::Waiting),
    ];
    for (from, to, length) in changes {
        for event in events {
            if event == to {
                continue;
            }
            for part in [0.25, 0.5, 0.8] {
                let mut play = changed(from, to);
                let t = 10.0 + length * part;
                let before = seen(&play.frame(at(t)));
                play.tell(at(t), event);
                let after = seen(&play.frame(at(t)));
                for ((name, a), (_, b)) in before.iter().zip(&after) {
                    assert!(
                        (a - b).abs() < 0.02,
                        "{:?} to {:?}, then {:?} at {part}: {name} jumps from {a} to {b}",
                        from.told,
                        to.told,
                        event.told
                    );
                }
                // And it never stays between two pictures.
                let rest = play.frame(at(t + 30.0));
                assert!(
                    rest.shown.len() == 1 && near(rest.shown[0].weight, 1.0),
                    "{:?} to {:?}, then {:?}: {rest:?}",
                    from.told,
                    to.told,
                    event.told
                );
                assert_eq!(rest.shown[0].scene, event.told.scene());
            }
        }
    }
}

#[test]
fn the_light_follows_the_bytes_and_may_go_back() {
    let mut play = Play::new(at(0.0), flying(0.0, 12.0));
    assert!(near(play.frame(at(0.5)).light.0, 160.0));
    play.tell(at(1.0), flying(0.5, 12.0));
    let mut last = play.frame(at(1.0)).light.0;
    for step in 1..=14 {
        let now = play.frame(at(1.0 + step as f32 * 0.05)).light.0;
        assert!(
            now <= last + 1e-3 && last - now < 20.0,
            "it glides: {last} {now}"
        );
        last = now;
    }
    assert!(near(play.frame(at(1.7)).light.0, 95.0));
    assert!(near(play.frame(at(1.7)).light.1, 6.8));
    // A file is taken again: the light goes back a little, without a jump.
    play.tell(at(2.0), flying(0.4, 12.0));
    let before = play.frame(at(2.0)).light.0;
    assert!(near(before, 95.0));
    assert!(near(play.frame(at(2.7)).light.0, 108.0));
}

#[test]
fn the_ground_goes_on_from_where_it_was_when_the_speed_changes() {
    let mut play = Play::new(at(0.0), flying(0.2, 12.0));
    let speed = ground_speed(12.0);
    let (a, b) = (play.frame(at(1.0)).way, play.frame(at(2.0)).way);
    assert!((b - a - speed).abs() < 0.5, "{}", b - a);
    play.tell(at(2.0), flying(0.3, 100.0));
    assert!((play.frame(at(2.0)).way - b).abs() < 1e-3);
    let (c, d) = (play.frame(at(4.0)).way, play.frame(at(5.0)).way);
    assert!((d - c - ground_speed(100.0)).abs() < 0.5, "{}", d - c);
    assert!(c > b + speed);
}

/// A transfer of 100 ms: the ship does not take off; the jets go out and it
/// settles, then the result shows.
#[test]
fn a_transfer_of_100_ms_does_not_take_off() {
    let mut play = Play::new(at(0.0), with_prints(Told::Ramp, 2));
    play.tell(at(10.0), with_prints(Told::Asking, 2));
    play.tell(at(11.0), flying(0.0, 40.0));
    play.tell(at(11.1), told(Told::Arrival));
    let mut t = 11.0;
    while t < 14.0 {
        let frame = play.frame(at(t));
        assert!(frame.dust < 0.9, "{t}: {frame:?}");
        assert!(frame.weight(Scene::Flight) < 0.01, "{t}");
        t += 0.01;
    }
    let settled = play.frame(at(11.5));
    assert!(near(settled.fire, 0.0) && near(settled.lift, 0.0));
    assert!(near(play.frame(at(12.0)).weight(Scene::Arrival), 1.0));
}

#[test]
fn a_change_asks_for_60_pictures_a_second_the_rest_for_30() {
    let play = changed(told(Told::Home), with_prints(Told::Ramp, 2));
    assert_eq!(play.frame(at(10.1)).next, Some(CHANGING));
    let mut flight = Play::new(at(0.0), flying(0.3, 12.0));
    assert_eq!(flight.frame(at(5.0)).next, Some(MOVING));
    flight.tell(at(6.0), flying(0.35, 12.0));
    assert_eq!(flight.frame(at(6.1)).next, Some(CHANGING));
}

#[test]
fn the_story_of_a_new_play_is_at_rest() {
    for told in [
        Told::Home,
        Told::Ramp,
        Told::Waiting,
        Told::Arrival,
        Told::Landing,
    ] {
        let play = Play::new(at(0.0), Story::of(told));
        let frame = play.frame(at(0.1));
        assert_eq!(frame.next, None, "{told:?}");
        assert!(frame.is_still(), "{told:?}");
        assert_eq!(frame.shown[0].scene, told.scene());
    }
}

/// A visitor that hovered long enough to rest comes alive again, jets lit,
/// when its files start to come in.
#[test]
fn a_resting_visitor_lights_its_jets_again_for_its_files() {
    let mut play = Play::new(at(90.0), told(Told::Home));
    play.tell(at(100.0), told(Told::Landing));
    assert!(play.frame(at(113.0)).is_still());
    play.tell(
        at(114.0),
        Story {
            done: 0.6,
            ..told(Told::Settling)
        },
    );
    let frame = play.frame(at(115.0));
    assert!(near(frame.visitor_jets, 1.0), "{frame:?}");
    assert!(near(frame.visitor, 0.06) && !frame.is_still(), "{frame:?}");
}
