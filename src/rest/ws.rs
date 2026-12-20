use super::{
    Operation, OutputSource, Request, ResultBody, WRITE_TIMEOUT, enqueue, reply_without_trim,
    resolve,
};
use axum::{
    extract::{
        State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::StatusCode,
    response::Response,
};
use futures_util::{SinkExt, StreamExt, stream::FuturesOrdered};
use serde::{Deserialize, Serialize};
use tokio::{
    sync::{mpsc, watch},
    time::timeout,
};

const MAX_IN_FLIGHT: usize = 32;
const MAX_BYTES: usize = 4096;

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Snapshot<T>([T; OutputSource::ALL.len()]);

pub(super) type Volumes = Snapshot<Option<i16>>;
pub(super) type Modes = Snapshot<Mode>;
pub(super) type Meters = Snapshot<Option<[u8; 2]>>;

impl From<crate::protocol::MeterFrame> for Meters {
    fn from(frame: crate::protocol::MeterFrame) -> Self {
        let activity = |raw: u8| (u16::from(254u8.saturating_sub(raw)) * 100 / 254) as u8;
        let mut meters = Self::default();
        meters.0[OutputSource::Monitor.index()] = Some(frame.monitor.map(activity));
        meters.0[OutputSource::Headphones1.index()] = Some(frame.headphones1.map(activity));
        meters.0[OutputSource::Headphones2.index()] = Some(frame.headphones2.map(activity));
        meters
    }
}

#[derive(Clone, Copy, PartialEq, Serialize)]
pub(super) struct Mode {
    mute: Option<bool>,
    mono: Option<bool>,
}

impl From<&super::ControlState> for Modes {
    fn from(state: &super::ControlState) -> Self {
        Self(OutputSource::ALL.map(|source| {
            let output = state.output(source);
            Mode {
                mute: output.muted,
                mono: if source.supports_mono() {
                    output.mono
                } else {
                    None
                },
            }
        }))
    }
}

impl Modes {
    pub(super) fn update(&mut self, state: &super::ControlState) -> bool {
        let previous = *self;
        *self = Self::from(state);
        *self != previous
    }
}

impl<T: Serialize> Serialize for Snapshot<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(
            OutputSource::ALL
                .into_iter()
                .map(|source| (source.id(), &self.0[source.index()])),
        )
    }
}

impl From<&super::ControlState> for Volumes {
    fn from(state: &super::ControlState) -> Self {
        Self(OutputSource::ALL.map(|source| state.output(source).trim.map(|trim| -i16::from(trim))))
    }
}

impl Volumes {
    pub(super) fn update(&mut self, state: &super::ControlState) -> bool {
        let previous = *self;
        // CueMix reports stereo channels separately; keep the last coherent display value.
        for (last, current) in self.0.iter_mut().zip(Self::from(state).0) {
            *last = current.or(*last);
        }
        *self != previous
    }
}

pub(super) async fn observe<T: Serialize + Copy + Send + Sync + 'static, const REPLAY: bool>(
    ws: WebSocketUpgrade,
    State(mut updates): State<watch::Receiver<T>>,
) -> Response {
    if REPLAY {
        updates.mark_changed();
    } else {
        // A cached meter frame may predate a pause in the CueMix stream.
        updates.mark_unchanged();
    }
    ws.max_frame_size(MAX_BYTES).max_message_size(MAX_BYTES).on_upgrade(move |mut socket| async move {
        log::debug!("WS client: début d’écoute");
        loop {
            tokio::select! {
                changed = updates.changed() => {
                    if changed.is_err() { break; }
                    let snapshot = *updates.borrow_and_update();
                    let Ok(text) = serde_json::to_string(&snapshot) else { break };
                    if !matches!(timeout(WRITE_TIMEOUT, socket.send(Message::Text(text.into()))).await, Ok(Ok(()))) {
                        break;
                    }
                }
                frame = socket.recv() => match frame {
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                    Some(Ok(Message::Close(_))) => {
                        let _ = timeout(WRITE_TIMEOUT, socket.flush()).await;
                        break;
                    }
                    _ => break,
                }
            }
        }
        log::debug!("WS client: fin d’écoute");
    })
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
enum Command {
    Set {
        id: u64,
        output: String,
        db: i16,
    },
    Adjust {
        id: u64,
        output: String,
        db: i16,
    },
    SetMute {
        id: u64,
        output: String,
        enabled: bool,
    },
    SetMono {
        id: u64,
        output: String,
        enabled: bool,
    },
}

impl Command {
    fn parts(self) -> (u64, String, Operation) {
        match self {
            Self::Set { id, output, db } => (id, output, Operation::Absolute(db)),
            Self::Adjust { id, output, db } => (id, output, Operation::Relative(db)),
            Self::SetMute {
                id,
                output,
                enabled,
            } => (id, output, Operation::Mute(enabled)),
            Self::SetMono {
                id,
                output,
                enabled,
            } => (id, output, Operation::Mono(enabled)),
        }
    }
}

#[derive(Serialize)]
struct Reply {
    id: Option<u64>,
    #[serde(flatten)]
    body: ResultBody,
}

pub(super) async fn upgrade(
    ws: WebSocketUpgrade,
    State(tx): State<mpsc::Sender<Request>>,
) -> Response {
    ws.max_frame_size(MAX_BYTES)
        .max_message_size(MAX_BYTES)
        .on_upgrade(move |socket| client(socket, tx))
}

async fn client(mut socket: WebSocket, tx: mpsc::Sender<Request>) {
    log::debug!("WS client: connexion établie");
    let mut replies = FuturesOrdered::new();
    loop {
        tokio::select! {
            frame = socket.recv(), if replies.len() < MAX_IN_FLIGHT => {
                let command = match frame {
                    Some(Ok(Message::Text(text))) if text.trim_start().starts_with('{') => serde_json::from_str::<Command>(&text).ok(),
                    Some(Ok(Message::Text(_) | Message::Binary(_))) => None,
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                    Some(Ok(Message::Close(_))) => {
                        drop(replies);
                        // Tungstenite queues the close acknowledgement on read.
                        let _ = timeout(WRITE_TIMEOUT, socket.flush()).await;
                        break;
                    }
                    None => break,
                    Some(Err(_)) => {
                        log::warn!("WS client: erreur de réception");
                        break;
                    }
                };
                // Enqueue serially so latest_target sees commands in wire order.
                let (id, pending) = match command {
                    Some(cmd) => {
                        let (id, output, operation) = cmd.parts();
                        (Some(id), enqueue(&tx, &output, operation).await)
                    },
                    None => (None, Err(reply_without_trim(StatusCode::BAD_REQUEST, "invalid_payload"))),
                };
                replies.push_back(async move { Reply { id, body: resolve(pending).await.1 } });
            }
            Some(reply) = replies.next(), if !replies.is_empty() => {
                log::debug!("WS client: réponse id={:?} status={}", reply.id, reply.body.status);
                let Ok(text) = serde_json::to_string(&reply) else {
                    log::error!("WS client: échec de sérialisation");
                    break;
                };
                if !matches!(timeout(WRITE_TIMEOUT, socket.send(Message::Text(text.into()))).await, Ok(Ok(()))) {
                    log::warn!("WS client: écriture échouée ou délai dépassé");
                    break;
                }
            }
        }
    }
    log::debug!("WS client: connexion fermée");
}

#[cfg(test)]
mod tests {
    use super::{Request, WRITE_TIMEOUT, mpsc, timeout};
    use crate::rest::{Operation, OutputSource, latest_target, router, tests::LINE_PAIRS};
    use futures_util::{SinkExt, StreamExt};
    use serde_json::{Value, json};
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{
        WebSocketStream, connect_async,
        tungstenite::{Error, Message, client::IntoClientRequest},
    };

    type Client = WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>;

    async fn server() -> (
        String,
        mpsc::Receiver<Request>,
        super::watch::Sender<super::Volumes>,
        super::watch::Sender<super::Modes>,
        super::watch::Sender<super::Meters>,
    ) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}/ws", listener.local_addr().unwrap());
        let (tx, rx) = mpsc::channel(32);
        let (updates, volumes) = super::watch::channel(super::Volumes::from(
            &crate::command::ControlState::default(),
        ));
        let (mode_updates, modes) =
            super::watch::channel(super::Modes::from(&crate::command::ControlState::default()));
        let (meter_updates, meters) = super::watch::channel(super::Meters::default());
        tokio::spawn(async move {
            axum::serve(listener, router(tx, volumes, modes, meters))
                .await
                .unwrap()
        });
        (url, rx, updates, mode_updates, meter_updates)
    }

    async fn connect() -> (Client, mpsc::Receiver<Request>) {
        let (url, rx, ..) = server().await;
        (open(&url).await, rx)
    }

    async fn open(url: &str) -> Client {
        let mut req = url.into_client_request().unwrap();
        req.headers_mut()
            .insert("Host", "localhost:8280".parse().unwrap());
        connect_async(req).await.unwrap().0
    }

    async fn reply(client: &mut Client) -> Value {
        let frame = timeout(WRITE_TIMEOUT, client.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        serde_json::from_str(frame.to_text().unwrap()).unwrap()
    }

    #[test]
    fn stereo_updates_keep_last_display_value_without_masking_unknown_control_state() {
        let mut state = crate::command::ControlState::default();
        let mut tracking = crate::rest::Tracking::default();
        let mut volumes = super::Volumes::from(&state);
        tracking.event(&mut state, &[0x13, 0x88, 0, 0x0d, 96]);
        assert!(!volumes.update(&state));
        assert_eq!(volumes.0[OutputSource::Headphones2.index()], None);
        tracking.event(&mut state, &[0x13, 0x88, 0, 0x09, 96]);
        assert!(volumes.update(&state));
        tracking.event(&mut state, &[0x13, 0x88, 0, 0x0d, 97]);
        assert!(!volumes.update(&state));
        state.monitor.trim = Some(19);
        assert!(volumes.update(&state));
        assert_eq!(volumes.0[OutputSource::Monitor.index()], Some(-19));
        assert_eq!(volumes.0[OutputSource::Headphones2.index()], Some(-96));
        assert_eq!(state.headphones2.trim, None);
        tracking.event(&mut state, &[0x13, 0x88, 0, 0x09, 97]);
        assert!(volumes.update(&state));
        assert_eq!(volumes.0[OutputSource::Headphones2.index()], Some(-97));

        for (source, a, b) in LINE_PAIRS {
            tracking.event(&mut state, &[0x13, 0x88, 0, a, 42]);
            assert!(!volumes.update(&state));
            tracking.event(&mut state, &[0x13, 0x88, 0, b, 42]);
            assert!(volumes.update(&state));
            tracking.event(&mut state, &[0x13, 0x88, 0, a, 43]);
            assert!(!volumes.update(&state));
            assert_eq!(volumes.0[source.index()], Some(-42));
            assert_eq!(state.output(source).trim, None);
        }
    }

    #[tokio::test]
    async fn ten_observers_receive_initial_and_changed_volumes_without_writing() {
        let (url, mut rx, updates, ..) = server().await;
        let mut clients = Vec::new();
        for _ in 0..10 {
            let mut req = format!("{url}/watch").into_client_request().unwrap();
            req.headers_mut()
                .insert("Host", "localhost:8280".parse().unwrap());
            let mut client = connect_async(req).await.unwrap().0;
            assert_eq!(
                reply(&mut client).await,
                json!({"monitors12":null,"headphones1":null,"headphones2":null,"line34":null,"line56":null,"line78":null,"line910":null,"line12":null})
            );
            clients.push(client);
        }
        let mut state = crate::command::ControlState::default();
        state.headphones2.trim = Some(61);
        for ((source, _, _), trim) in LINE_PAIRS.into_iter().zip([42, 43, 44, 45]) {
            state.observe_line(source, 0, trim);
            state.observe_line(source, 1, trim);
        }
        updates.send_replace(super::Volumes::from(&state));
        for client in &mut clients {
            assert_eq!(
                reply(client).await,
                json!({"monitors12":null,"headphones1":null,"headphones2":-61,"line34":-42,"line56":-43,"line78":-44,"line910":-45,"line12":null})
            );
        }
        assert!(rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn modes_follow_commands_without_echo_and_resync_from_cuemix() {
        let (url, mut rx, _, updates, _) = server().await;
        let mut observer = open(&format!("{url}/modes")).await;
        let mut client = open(&url).await;
        let mut expected = reply(&mut observer).await;
        assert_eq!(expected.as_object().unwrap().len(), 8);
        for source in OutputSource::ALL {
            assert_eq!(expected[source.id()], json!({"mute":null,"mono":null}));
        }
        assert!(rx.try_recv().is_err());

        let mut state = crate::command::ControlState::default();
        let mut tracking = crate::rest::Tracking::default();
        let mut frames = Vec::new();
        let mut socket = futures_util::sink::unfold((), |(), frame: Message| {
            frames.push(frame.into_data().to_vec());
            std::future::ready(Ok::<_, std::io::Error>(()))
        });
        for (id, action, output, status) in [
            (1, "setMute", "headphones1", "unknown_state"),
            (2, "setMono", "monitors12", "unknown_state"),
            (3, "setMono", "headphones1", "unsupported"),
            (4, "setMute", "headphones1", "sent"),
            (5, "setMono", "monitors12", "sent"),
            (6, "setMute", "headphones1", "unchanged"),
            (7, "setMono", "monitors12", "unchanged"),
            (8, "setMute", "headphones1", "sent"),
            (9, "setMono", "monitors12", "sent"),
        ] {
            if id == 4 {
                let enabled = false;
                tracking.event(&mut state, &[4, 4, 0, 10, enabled.into()]);
                tracking.event(&mut state, &[0x13, 0x9a, 0, 0, enabled.into()]);
                tracking.event(&mut state, &[4, 4, 0, 0, 1]);
                assert!(updates.send_if_modified(|modes| modes.update(&state)));
                expected["headphones1"]["mute"] = json!(enabled);
                expected["monitors12"]["mono"] = json!(enabled);
                expected["line12"]["mute"] = json!(true);
                assert_eq!(reply(&mut observer).await, expected);
            }
            client
                .send(Message::text(
                    json!({"id":id,"action":action,"output":output,"enabled":id < 8}).to_string(),
                ))
                .await
                .unwrap();
            let request = timeout(WRITE_TIMEOUT, rx.recv()).await.unwrap().unwrap();
            crate::rest::process_request(&mut socket, &mut state, &mut tracking, request)
                .await
                .unwrap();
            assert_eq!(
                reply(&mut client).await,
                json!({"id":id,"status":status,"trim":null})
            );
            let changed = updates.send_if_modified(|modes| modes.update(&state));
            assert_eq!(changed, status == "sent");
            if changed {
                let key = if action == "setMute" { "mute" } else { "mono" };
                expected[output][key] = json!(id < 8);
                assert_eq!(reply(&mut observer).await, expected);
            }
        }
        assert_eq!(
            frames,
            [
                vec![4, 4, 0, 10, 0, 1, 1],
                vec![0x13, 0x9a, 0, 0, 0, 1, 1],
                vec![4, 4, 0, 10, 0, 1, 0],
                vec![0x13, 0x9a, 0, 0, 0, 1, 0],
            ]
        );
        tracking.event(&mut state, &[4, 4, 0, 10, 1]);
        assert!(updates.send_if_modified(|modes| modes.update(&state)));
        expected["headphones1"]["mute"] = json!(true);
        assert_eq!(reply(&mut observer).await, expected);
        observer
            .send(Message::text(
                r#"{"id":8,"action":"setMute","output":"line12","enabled":false}"#,
            ))
            .await
            .unwrap();
        assert!(!matches!(
            timeout(WRITE_TIMEOUT, observer.next()).await.unwrap(),
            Some(Ok(Message::Text(_)))
        ));
        assert!(rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn meters_skip_cached_activity_and_repeat_identical_frames() {
        let (url, mut rx, _, _, updates) = server().await;
        let mut data = [0; 132];
        data[..2].copy_from_slice(&[0x17, 0x70]);
        let publish = |data: &[u8]| {
            updates.send_replace(super::Meters::from(
                crate::protocol::decode_meter_frame(data).unwrap(),
            ));
        };
        publish(&data);
        let mut client = open(&format!("{url}/meters")).await;
        data[80..82].copy_from_slice(&[0, 127]);
        data[90..94].copy_from_slice(&[254, 255, 190, 63]);
        for _ in 0..2 {
            publish(&data);
            assert_eq!(
                reply(&mut client).await,
                json!({
                    "monitors12": [100, 50], "headphones1": [0, 0], "headphones2": [25, 75],
                    "line12": null, "line34": null, "line56": null, "line78": null, "line910": null
                })
            );
        }
        assert!(rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn upgrade_requires_safe_headers() {
        let (url, _rx, ..) = server().await;
        for path in ["", "/watch", "/modes", "/meters"] {
            for host in ["evil.example:8280", "localhost:8280"] {
                let mut req = format!("{url}{path}").into_client_request().unwrap();
                req.headers_mut().insert("Host", host.parse().unwrap());
                if host == "localhost:8280" {
                    req.headers_mut()
                        .insert("Origin", "http://localhost:8280".parse().unwrap());
                }
                assert!(
                    matches!(connect_async(req).await, Err(Error::Http(r)) if r.status() == 403)
                );
            }
        }
    }

    #[tokio::test]
    async fn pipelines_all_outputs_and_cancels_pending_on_close() {
        let (mut client, mut rx) = connect().await;
        for (id, action, output, db) in [
            (1, "set", "headphones2", -61),
            (2, "set", "headphones2", -60),
            (3, "adjust", "monitors12", 1),
            (4, "adjust", "headphones1", -1),
            (5, "set", "line34", -42),
            (6, "adjust", "line34", 2),
            (7, "adjust", "line56", 2),
            (8, "adjust", "line78", 2),
            (9, "adjust", "line910", 2),
            (10, "adjust", "line12", 2),
        ] {
            client
                .send(Message::text(
                    json!({"id":id,"action":action,"output":output,"db":db}).to_string(),
                ))
                .await
                .unwrap();
        }
        // Withhold all replies until all commands have reached the manager.
        timeout(WRITE_TIMEOUT, async {
            while rx.len() < 10 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let mut deferred = None;
        let (source, volume, send) =
            latest_target(rx.recv().await.unwrap(), &mut rx, &mut deferred);
        assert!(matches!(
            (source, volume),
            (OutputSource::Headphones2, Operation::Absolute(-60))
        ));
        let (source, volume, next) = deferred.unwrap();
        assert!(matches!(
            (source, volume),
            (OutputSource::Monitor, Operation::Relative(1))
        ));
        let (source, volume, _hp) = rx.recv().await.unwrap();
        assert!(matches!(
            (source, volume),
            (OutputSource::Headphones1, Operation::Relative(-1))
        ));
        let (source, volume, _set) = rx.recv().await.unwrap();
        assert!(matches!(
            (source, volume),
            (OutputSource::Line34, Operation::Absolute(-42))
        ));
        let mut pending = Vec::new();
        for (expected, _, _) in LINE_PAIRS {
            let (source, volume, reply) = rx.recv().await.unwrap();
            assert_eq!(source, expected);
            assert!(matches!(volume, Operation::Relative(2)));
            pending.push(reply);
        }
        drop(next);
        assert!(
            send.send((
                axum::http::StatusCode::OK,
                super::ResultBody {
                    status: "sent",
                    trim: Some(60)
                }
            ))
            .is_ok()
        );
        assert_eq!(
            reply(&mut client).await,
            json!({"id":1,"status":"superseded","trim":null})
        );
        assert_eq!(
            reply(&mut client).await,
            json!({"id":2,"status":"sent","trim":60})
        );
        assert_eq!(
            reply(&mut client).await,
            json!({"id":3,"status":"disconnected","trim":null})
        );
        client.close(None).await.unwrap();
        for mut reply in pending {
            timeout(WRITE_TIMEOUT, reply.closed()).await.unwrap();
        }
        assert!(matches!(client.next().await, Some(Ok(Message::Close(_)))));
    }

    #[tokio::test]
    async fn malformed_messages_do_not_reach_manager_or_end_session() {
        let (mut client, mut rx) = connect().await;
        for frame in [
            Message::binary(vec![1]),
            Message::text("{"),
            Message::text(r#"{"id":1,"action":"setMute","output":"line12","enabled":1}"#),
            Message::text(r#"{"id":1,"action":"setMono","output":"monitors12","db":0}"#),
            Message::text(r#"{"id":1,"action":"setMute","output":"line12","enabled":true,"db":0}"#),
            Message::text(r#"{"id":1,"action":{"set":null},"output":"monitors12","db":0}"#),
            Message::text("[1,\"set\",\"monitors12\",0]"),
            Message::text(r#"{"action":"set","output":"monitors12","db":0}"#),
            Message::text(r#"{"id":-1,"action":"set","output":"monitors12","db":0}"#),
            Message::text(r#"{"id":1,"action":"subscribe","output":"monitors12","db":0}"#),
            Message::text(r#"{"id":1,"action":"set","output":"monitors12","db":0,"extra":1}"#),
        ] {
            client.send(frame).await.unwrap();
            assert_eq!(
                reply(&mut client).await,
                json!({"id":null,"status":"invalid_payload","trim":null})
            );
        }
        for (output, status) in [("monitors12", "invalid_db"), ("monitor", "unknown_output")] {
            client
                .send(Message::text(
                    json!({"id":u64::MAX,"action":"adjust","output":output,"db":0}).to_string(),
                ))
                .await
                .unwrap();
            assert_eq!(
                reply(&mut client).await,
                json!({"id":u64::MAX,"status":status,"trim":null})
            );
        }
        assert!(rx.try_recv().is_err());
    }
}
