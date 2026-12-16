#[test]
fn refused_tile_keeps_the_confirmed_choice_and_can_be_activated_again() {
    fn refuse_once() -> Element {
        let mut state = use_signal(|| State::Ready("station".into()));
        rsx! {
            Picker {
                language: "en".to_owned(), state: state(),
                on_select: move |id: String| {
                    let refused = matches!(&*state.peek(), State::Failed { .. });
                    state.set(if refused { State::Ready(id) } else {
                        State::Failed { current: Some("station".into()), reason: "Device declined".into() }
                    });
                }, on_retry: |_| {},
            }
        }
    }
    let mut dom = VirtualDom::new(refuse_once);
    let mounted = dom.rebuild_to_vec();
    let dish = mounted
        .edits
        .iter()
        .filter_map(|edit| match edit {
            dioxus::core::Mutation::NewEventListener { name, id } if name == "click" => Some(*id),
            _ => None,
        })
        .nth(2)
        .expect("third icon tile");
    click_tile(&mut dom, dish);
    let refused = dioxus::ssr::render(&dom);
    assert!(pressed_tile(&refused, "station") && refused.contains("Device declined"));
    click_tile(&mut dom, dish);
    assert!(pressed_tile(&dioxus::ssr::render(&dom), "dish"));
}
