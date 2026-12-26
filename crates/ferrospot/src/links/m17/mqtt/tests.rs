use super::*;

#[test]
fn changes_become_plain_text_commands_without_now() {
    let link = Change::Link {
        reflector: "M17-XOR".into(),
        module: "A".into(),
    };
    assert_eq!(change_text(&link).unwrap(), "link M17-XOR A");
    assert_eq!(change_text(&Change::Unlink).unwrap(), "unlink");
    // Anything that could add a word (a trailing "now") is refused.
    for (reflector, module) in [
        ("M17-XOR now", "A"),
        ("M17-XOR", "A now"),
        ("m17-xor", "A"),
        ("", "A"),
    ] {
        let change = Change::Link {
            reflector: reflector.into(),
            module: module.into(),
        };
        assert!(change_text(&change).is_err(), "{reflector:?} {module:?}");
    }
    let parsed: Change = serde_json::from_str(r#"{"action": "unlink"}"#).unwrap();
    assert!(matches!(parsed, Change::Unlink));
    // Whatever else the body says, the command has no "now".
    let parsed: Change = serde_json::from_str(r#"{"action": "unlink", "now": true}"#).unwrap();
    assert_eq!(change_text(&parsed).unwrap(), "unlink");
}

#[test]
fn the_reflector_search_takes_one_plain_word() {
    assert_eq!(reflectors_text(None).unwrap(), "reflectors");
    assert_eq!(reflectors_text(Some("  ")).unwrap(), "reflectors");
    assert_eq!(reflectors_text(Some("xor")).unwrap(), "reflectors xor");
    for q in ["a b", "x;y", "seventeen-letters"] {
        assert!(reflectors_text(Some(q)).is_err(), "{q}");
    }
}

#[test]
fn answers_are_matched_on_the_echoed_command() {
    let ok = br#"{"command":"status","ok":true,"result":{"state":"linked"}}"#;
    assert_eq!(
        read_answer("status", ok),
        Outcome::Answered {
            command: "status".into(),
            ok: true,
            result: json!({"state": "linked"}),
            error: Value::Null,
        }
    );
    let refused = br#"{"command":"link M17-NO A","ok":false,"error":{"code":"unknown_reflector","message":"no such reflector"}}"#;
    let Outcome::Answered { ok, error, .. } = read_answer("link M17-NO A", refused) else {
        panic!("an answer");
    };
    assert!(!ok);
    assert_eq!(error["code"], "unknown_reflector");
    let unknown = |reason| Outcome::Unknown {
        command: "status".into(),
        reason,
    };
    assert_eq!(read_answer("status", b"not json"), unknown("unreadable"));
    assert_eq!(
        read_answer("status", br#"{"command":"unlink","ok":true}"#),
        unknown("mismatch")
    );
    let json = serde_json::to_value(unknown("timeout")).unwrap();
    assert_eq!(
        json,
        json!({"state": "unknown", "command": "status", "reason": "timeout"})
    );
}

#[test]
fn link_changes_wait_ten_seconds_after_an_accepted_one() {
    let at = Instant::now();
    assert_eq!(wait_left(None, at), None);
    assert_eq!(
        wait_left(Some(at), at + Duration::from_secs(3)),
        Some(Duration::from_secs(7))
    );
    assert_eq!(wait_left(Some(at), at + MIN_CHANGE_GAP), None);
    assert_eq!(wait_left(Some(at), at + Duration::from_secs(60)), None);
}

#[tokio::test]
async fn an_exchange_sends_then_waits_for_the_answer() {
    let (tx, rx) = broadcast::channel(8);
    let sent = std::sync::Mutex::new(Vec::new());
    let answer = tokio::spawn({
        let tx = tx.clone();
        async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            tx.send(br#"{"command":"unlink","ok":true,"result":{}}"#.to_vec())
        }
    });
    let outcome = exchange(
        rx,
        |t| {
            sent.lock().unwrap().push(t.to_owned());
            Ok(())
        },
        "unlink",
        Duration::from_secs(2),
    )
    .await
    .unwrap();
    answer.await.unwrap().unwrap();
    assert_eq!(*sent.lock().unwrap(), ["unlink"]);
    assert!(matches!(outcome, Outcome::Answered { ok: true, .. }));
}

#[tokio::test]
async fn no_answer_in_time_is_unknown_and_a_failed_send_is_an_error() {
    let (tx, rx) = broadcast::channel::<Vec<u8>>(8);
    let outcome = exchange(rx, |_| Ok(()), "status", Duration::from_millis(30)).await;
    assert!(matches!(
        outcome,
        Ok(Outcome::Unknown {
            reason: "timeout",
            ..
        })
    ));
    let failed = exchange(
        tx.subscribe(),
        |_| Err(CommandError::NotConnected),
        "status",
        ANSWER_TIMEOUT,
    )
    .await;
    assert_eq!(failed, Err(CommandError::NotConnected));
    // Answers missed while lagging don't count: the next one does.
    let (tx, rx) = broadcast::channel(1);
    tx.send(b"{}".to_vec()).unwrap();
    tx.send(br#"{"command":"status","ok":true}"#.to_vec())
        .unwrap();
    let outcome = exchange(rx, |_| Ok(()), "status", ANSWER_TIMEOUT)
        .await
        .unwrap();
    assert!(matches!(outcome, Outcome::Answered { ok: true, .. }));
}
