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
fn every_command_gets_a_fresh_id_m17_gateway_accepts() {
    let ids: Vec<String> = (0..100).map(|_| next_id()).collect();
    let unique: std::collections::HashSet<&String> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len(), "ids repeat");
    for id in &ids {
        // m17-gateway's rule: 1 to 64 of A-Z, a-z, 0-9, '.', '_', '-'.
        assert!(id.starts_with("fs-") && id.len() <= 64, "{id}");
        assert!(
            id.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
            "{id}"
        );
    }
    // The id is the command's last word, after a '#'.
    assert_eq!(with_id("link M17-XOR A", "fs-7"), "link M17-XOR A #fs-7");
    assert_eq!(with_id("status", "fs-8"), "status #fs-8");
}

#[test]
fn answers_are_matched_on_their_id() {
    let ok = br#"{"id":"fs-1","command":"status","ok":true,"result":{"state":"linked"}}"#;
    assert_eq!(
        read_answer("status", "fs-1", ok),
        Some(Outcome::Answered {
            command: "status".into(),
            id: "fs-1".into(),
            ok: true,
            result: json!({"state": "linked"}),
            error: Value::Null,
        })
    );
    let refused = br#"{"id":"fs-2","command":"link M17-NO A","ok":false,"error":{"code":"unknown_reflector","message":"no such reflector"}}"#;
    let Some(Outcome::Answered { ok, error, .. }) = read_answer("link M17-NO A", "fs-2", refused)
    else {
        panic!("an answer");
    };
    assert!(!ok);
    assert_eq!(error["code"], "unknown_reflector");
    // Not ours: another controller's id, the same command without an id,
    // or not JSON. The id decides, not the command text.
    for other in [
        &br#"{"id":"dash-1","command":"status","ok":true}"#[..],
        br#"{"command":"status","ok":true}"#,
        br#"{"id":"fs-11","command":"status","ok":true}"#,
        b"not json",
    ] {
        assert_eq!(read_answer("status", "fs-1", other), None);
    }
    let unknown = Outcome::Unknown {
        command: "status".into(),
        id: "fs-3".into(),
        reason: "timeout",
    };
    assert_eq!(
        serde_json::to_value(unknown).unwrap(),
        json!({"state": "unknown", "command": "status", "id": "fs-3", "reason": "timeout"})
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
async fn an_exchange_sends_with_its_id_and_skips_other_answers() {
    let (tx, rx) = broadcast::channel(8);
    let sent = std::sync::Mutex::new(Vec::new());
    let answer = tokio::spawn({
        let tx = tx.clone();
        async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            // Someone else's answer to the same command comes first.
            tx.send(br#"{"id":"dash-9","command":"unlink","ok":false}"#.to_vec())?;
            tx.send(br#"{"command":"unlink","ok":false}"#.to_vec())?;
            tx.send(br#"{"id":"fs-5","command":"unlink","ok":true,"result":{}}"#.to_vec())
        }
    });
    let outcome = exchange(
        rx,
        |t| {
            sent.lock().unwrap().push(t.to_owned());
            Ok(())
        },
        "unlink",
        "fs-5",
        Duration::from_secs(2),
    )
    .await
    .unwrap();
    answer.await.unwrap().unwrap();
    assert_eq!(*sent.lock().unwrap(), ["unlink #fs-5"]);
    assert!(
        matches!(&outcome, Outcome::Answered { ok: true, id, .. } if id == "fs-5"),
        "{outcome:?}"
    );
}

#[tokio::test]
async fn no_answer_in_time_is_unknown_and_a_failed_send_is_an_error() {
    let (tx, rx) = broadcast::channel::<Vec<u8>>(8);
    let outcome = exchange(rx, |_| Ok(()), "status", "fs-1", Duration::from_millis(30)).await;
    assert_eq!(
        outcome,
        Ok(Outcome::Unknown {
            command: "status".into(),
            id: "fs-1".into(),
            reason: "timeout",
        })
    );
    // Only other controllers' answers in time: still unknown.
    let rx = tx.subscribe();
    tx.send(br#"{"id":"dash-1","command":"status","ok":true}"#.to_vec())
        .unwrap();
    let outcome = exchange(rx, |_| Ok(()), "status", "fs-2", Duration::from_millis(30)).await;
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
        "fs-3",
        ANSWER_TIMEOUT,
    )
    .await;
    assert_eq!(failed, Err(CommandError::NotConnected));
    // Answers missed while lagging don't count: ours may still come.
    let (tx, rx) = broadcast::channel(1);
    tx.send(b"{}".to_vec()).unwrap();
    tx.send(br#"{"id":"fs-4","command":"status","ok":true}"#.to_vec())
        .unwrap();
    let outcome = exchange(rx, |_| Ok(()), "status", "fs-4", ANSWER_TIMEOUT)
        .await
        .unwrap();
    assert!(matches!(outcome, Outcome::Answered { ok: true, .. }));
}
