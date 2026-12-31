//! Ten complete create / route / nest / Undo cycles. Both the main
//! output and the Send use the held source strip, with a -12 dB fader
//! distinguishing alternating Pre and Post taps.
use super::*;
use blue_data::project::LiveMixerRoutingGraph;

fn command(step: u32, doc: &ProjectDocument) -> Command<'static> {
    let strips = doc.mixer_snapshot().channels;
    let edit = match step % 10 {
        1 | 4 => MixerEdit::AddSubchannel {},
        2 => MixerEdit::AddSend {
            channel: strips[0].id.clone(),
            tap: if step % 20 == 2 {
                MixerTap::Post
            } else {
                MixerTap::Pre
            },
            destination: strips[1].id.clone(),
        },
        3 => MixerEdit::SetOutput {
            target: strips[0].id.clone(),
            destination: strips[1].id.clone(),
        },
        5 => MixerEdit::SetOutput {
            target: strips[1].id.clone(),
            destination: strips[2].id.clone(),
        },
        _ => return Command::Undo,
    };
    ProjectOperation::Mixer(doc.mixer_patch(edit)).into()
}

fn level(step: usize) -> (f64, Transition) {
    let strip = 10_f64.powf(-12. / 20.);
    let extra = match step % 10 {
        2..=8 if step % 20 < 10 => strip,
        2..=8 => 1.,
        _ => 0.,
    };
    // MixerRevisionPublication::makePlan marks changes to existing
    // outputs and removals for master smoothing, even at unity. Adding
    // an empty strip leaves the signal alone. A new Send has its own gate.
    let transition = match step % 10 {
        1 | 4 => Transition::Direct,
        2 => Transition::OpenSend,
        _ => Transition::Smooth,
    };
    ((strip + extra) * 10_f64.powf(-6. / 20.), transition)
}

fn check_graph(initial: &LiveMixerRoutingGraph, graph: &LiveMixerRoutingGraph, step: u32) {
    let phase = step % 10;
    let count = match phase {
        0 => 0,
        4..=6 => 2,
        _ => 1,
    };
    assert_eq!(graph.strips.len(), count + 2);
    let source = graph.strips[0];
    let master = graph.strips.last().unwrap();
    assert_eq!((source.role, master.role), (0, 2));
    assert_eq!(source.slot, initial.strips[0].slot);
    assert_eq!(source.incarnation, initial.strips[0].incarnation);
    assert_eq!(master, initial.strips.last().unwrap());
    if phase == 0 {
        assert_eq!(graph.strips, initial.strips);
        assert!(graph.sends.is_empty() && graph.chains.iter().all(Vec::is_empty));
        return;
    }
    let room = graph.strips[1];
    assert_eq!(room.role, 1);
    let output = if (3..=7).contains(&phase) {
        room.slot
    } else {
        master.slot
    };
    assert_eq!(source.output, output);
    if count == 2 {
        let hall = graph.strips[2];
        assert_eq!(hall.role, 1);
        assert_ne!(room.slot, hall.slot);
        assert_eq!(hall.output, master.slot);
        assert_eq!(
            room.output,
            if phase == 5 { hall.slot } else { master.slot }
        );
    } else {
        assert_eq!(room.output, master.slot);
    }
    if (2..=8).contains(&phase) {
        let [send] = graph.sends.as_slice() else {
            panic!("expected just the Room Send")
        };
        assert_eq!(send.destination, room.slot);
        let site = usize::from(source.slot) * 2 + usize::from(step % 20 < 10);
        assert_eq!(graph.chains[site], [send.token]);
    } else {
        assert!(graph.sends.is_empty());
    }
}

fn exercise_room(cx: &mut TestAppContext, rate: usize, sources: Sources, powered: bool) {
    let (dir, _, input) = editable(&dry_fixture(rate, sources));
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("room.pcm");
    let mut initial = None;
    let run = Run {
        rate,
        sources,
        powered,
        shell: &shell,
        pcm: &pcm,
    };
    let (start, changes, high) = run.perform(cx, 100, command, |step, doc, dirty, player| {
        let graph = player.confirmed_mixer_graph();
        let (origin, saved) = initial.get_or_insert_with(|| (graph.clone(), doc.mixer_snapshot()));
        check_graph(origin, &graph, step);
        assert_eq!(dirty, step % 10 != 0);
        if step % 10 == 0 {
            assert_eq!(&doc.mixer_snapshot(), saved);
        }
    });
    verify_capture(&pcm, rate, sources, start, &changes, high.as_ref(), level);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn room_ordinary_44100_on_demand(cx: &mut TestAppContext) {
    exercise_room(cx, 44100, Sources::Ordinary, false);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn room_ordinary_48000_on_demand(cx: &mut TestAppContext) {
    exercise_room(cx, 48000, Sources::Ordinary, false);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn room_score_44100_on_demand(cx: &mut TestAppContext) {
    exercise_room(cx, 44100, Sources::Score, false);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn room_score_48000_on_demand(cx: &mut TestAppContext) {
    exercise_room(cx, 48000, Sources::Score, false);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn room_score_44100_powered(cx: &mut TestAppContext) {
    exercise_room(cx, 44100, Sources::Score, true);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn room_score_48000_powered(cx: &mut TestAppContext) {
    exercise_room(cx, 48000, Sources::Score, true);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn room_clips_44100_on_demand(cx: &mut TestAppContext) {
    exercise_room(cx, 44100, Sources::Clips, false);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn room_clips_48000_on_demand(cx: &mut TestAppContext) {
    exercise_room(cx, 48000, Sources::Clips, false);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn room_clips_44100_powered(cx: &mut TestAppContext) {
    exercise_room(cx, 44100, Sources::Clips, true);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn room_clips_48000_powered(cx: &mut TestAppContext) {
    exercise_room(cx, 48000, Sources::Clips, true);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn room_joined_44100_on_demand(cx: &mut TestAppContext) {
    exercise_room(cx, 44100, Sources::Joined, false);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn room_joined_48000_on_demand(cx: &mut TestAppContext) {
    exercise_room(cx, 48000, Sources::Joined, false);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn room_joined_44100_powered(cx: &mut TestAppContext) {
    exercise_room(cx, 44100, Sources::Joined, true);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn room_joined_48000_powered(cx: &mut TestAppContext) {
    exercise_room(cx, 48000, Sources::Joined, true);
}
