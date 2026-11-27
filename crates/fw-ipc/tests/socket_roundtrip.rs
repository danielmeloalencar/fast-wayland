//! Roundtrip do protocolo v1 sobre um socket Unix real (M2-01).

use std::os::unix::net::UnixStream;

use fw_ipc::{negotiate, read_frame, write_frame, Message, PatchOp, SlicePatch, PROTOCOL_VERSION};
use serde_json::json;

fn exchange(client: &mut UnixStream, server: &mut UnixStream, message: &Message) -> Message {
    write_frame(client, message).expect("write_frame");
    read_frame(server).expect("read_frame")
}

#[test]
fn handshake_and_state_sync_over_unix_socket() {
    let (mut client, mut server) = UnixStream::pair().expect("UnixStream::pair");

    // Negociação: cliente "v2" recebe a versão atual (v1).
    let version = negotiate(2).expect("negociação");
    assert_eq!(version, PROTOCOL_VERSION);
    let hello = Message::Hello {
        version: 2,
        client: "fw-shell-host".to_owned(),
    };
    assert_eq!(exchange(&mut client, &mut server, &hello), hello);
    write_frame(&mut server, &Message::HelloOk { version }).expect("hello-ok");
    assert_eq!(
        read_frame(&mut client).expect("hello-ok"),
        Message::HelloOk { version }
    );

    // Snapshot, patch, comando com resultado, eventos e ack.
    let snapshot = Message::Snapshot {
        state: json!({"windows": [], "outputs": [{"name": "DP-1"}]}),
    };
    assert_eq!(exchange(&mut client, &mut server, &snapshot), snapshot);

    let patch = Message::Patch {
        patches: vec![SlicePatch {
            slice: "windows".to_owned(),
            op: PatchOp::Set,
            key: "42".to_owned(),
            value: json!({"title": "foot", "app_id": "foot"}),
        }],
    };
    assert_eq!(exchange(&mut server, &mut client, &patch), patch);

    let command = Message::Command {
        id: 9,
        name: "focus".to_owned(),
        args: json!({"id": 42}),
    };
    assert_eq!(exchange(&mut client, &mut server, &command), command);
    let result = Message::CommandResult {
        id: 9,
        ok: true,
        result: json!({"applied": true}),
    };
    assert_eq!(exchange(&mut server, &mut client, &result), result);

    let event = Message::Event {
        name: "hotplug".to_owned(),
        data: json!({"output": "DP-1", "connected": true}),
    };
    assert_eq!(exchange(&mut server, &mut client, &event), event);

    let holes = Message::Holes {
        output: "DP-1".to_owned(),
        regions: vec![fw_ipc::Region {
            x: 0,
            y: 0,
            width: 800,
            height: 30,
        }],
    };
    assert_eq!(exchange(&mut client, &mut server, &holes), holes);

    let ack = Message::Ack { serial: 77 };
    assert_eq!(exchange(&mut client, &mut server, &ack), ack);
}
