use inkthread_core::capacity::{Node::*, Overflow::*, *};

fn limit(n: usize) -> Mode {
    Mode::Physical(n.try_into().unwrap())
}

#[test]
fn a02_defaults_and_explicit_continuation() {
    let text = "字".repeat(302);
    let body = [Text(&text)];
    let settings = Settings::default();
    assert_eq!(
        settings.front.plan(&body, Reject),
        Err(Error::Exceeded {
            used: 302,
            limit: 300
        })
    );
    let cards = settings.front.plan(&body, Continue).unwrap();
    assert_eq!(cards, [vec![Text(&text[..900])], vec![Text(&text[900..])]]);
    for mode in [settings.back, Mode::Scroll] {
        assert_eq!(mode.plan(&body, Reject).unwrap(), [body]);
    }
}

#[test]
fn existing_title_and_paste_share_one_budget() {
    let body = [Text("题"), Text("\r\n"), Text("e\u{301}👩🏽‍💻🇨🇳")];
    assert_eq!(measure(&body), 5);
    assert_eq!(
        limit(3).plan(&body, Continue).unwrap(),
        [
            vec![Text("题"), Text("\r\n"), Text("e\u{301}")],
            vec![Text("👩🏽‍💻🇨🇳")]
        ]
    );
}

#[test]
fn inline_objects_move_whole_and_keep_their_targets() {
    let url = format!("https://example.org/{}", "x".repeat(10000));
    let link = Link {
        label: "链接",
        target: &url,
    };
    let reference = Reference {
        label: "旧名",
        id: "stable-id",
    };
    let image = Image("asset-id");
    let body = [Text("甲乙"), link, reference, image, Formula("x+y")];
    assert_eq!(measure(&body), 10);
    assert_eq!(
        limit(3).plan(&body, Continue).unwrap(),
        [
            vec![Text("甲乙")],
            vec![link],
            vec![reference, image],
            vec![Formula("x+y")]
        ]
    );
}

#[test]
fn indivisible_node_cannot_return_partial_cards() {
    let draft = [Text("前文"), Formula("a+b")];
    assert_eq!(
        limit(2).plan(&draft, Continue),
        Err(Error::TooLarge {
            index: 1,
            used: 3,
            limit: 2
        })
    );
    assert_eq!(measure(&draft), 5);
}

#[test]
fn empty_and_exact_fit_have_one_card() {
    for nodes in [&[][..], &[Text("ab"), Text("")]] {
        assert_eq!(limit(2).plan(nodes, Continue).unwrap(), [nodes]);
    }
}

#[test]
fn formatting_boundaries_do_not_break_graphemes() {
    let nodes = [Text("ae"), Text("\u{301}b")];
    assert_eq!(measure(&nodes), 3);
    assert_eq!(
        limit(2).plan(&nodes, Continue).unwrap(),
        [vec![Text("ae"), Text("\u{301}")], vec![Text("b")]]
    );
}
