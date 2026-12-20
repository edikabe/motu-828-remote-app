use crate::{
    apply_event,
    command::{ControlCommand, ControlState, Direction, MAX_OUTPUT_TRIM, OutputSource},
    protocol::{
        Event, PARAMETER_ID_HEADPHONES_1_TRIM, PARAMETER_ID_HEADPHONES_2_TRIM, decode_event,
        decode_meter_frame,
    },
    send_command,
};
use axum::{
    Json, Router,
    extract::Request as HttpRequest,
    extract::{Path, State},
    http::{HeaderMap, Method, StatusCode, header},
    middleware::{self, Next},
    response::Response,
    routing::{get, post},
};
use futures_util::{Sink, SinkExt, Stream, StreamExt};
use serde::{Deserialize, Serialize};
use std::error::Error;
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::Duration,
};
use tokio_tungstenite::tungstenite::Message;

mod ws;

pub struct ServerLogger;

impl log::Log for ServerLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        // Never print dependency traces (WebSocket URLs, headers, raw frames).
        matches!(
            metadata.target(),
            module_path!() | concat!(module_path!(), "::ws") | env!("CARGO_CRATE_NAME")
        ) && metadata.level() <= log::max_level()
    }

    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            eprintln!("[{}] {}", record.level(), record.args());
        }
    }

    fn flush(&self) {}
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Adjustment {
    db: i16,
}

#[derive(Serialize)]
struct ResultBody {
    status: &'static str,
    trim: Option<u8>,
}

#[derive(Clone, Copy, Debug)]
enum Operation {
    Relative(i16),
    Absolute(i16),
    Mute(bool),
    Mono(bool),
}

impl std::fmt::Display for Operation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Self::Mute(enabled) => write!(f, "setMute enabled={enabled}"),
            Self::Mono(enabled) => write!(f, "setMono enabled={enabled}"),
            Self::Relative(db) => write!(f, "adjust db={db}"),
            Self::Absolute(db) => write!(f, "set db={}", crate::format_db(db)),
        }
    }
}

type Request = (OutputSource, Operation, oneshot::Sender<Reply>);
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);

fn safe_headers(headers: &HeaderMap) -> bool {
    let mut hosts = headers.get_all(header::HOST).iter();
    matches!(
        hosts.next().and_then(|v| v.to_str().ok()),
        Some("localhost:8280" | "127.0.0.1:8280")
    ) && hosts.next().is_none()
        && !headers.contains_key(header::ORIGIN)
}

async fn guard(request: HttpRequest, next: Next) -> Result<Response, StatusCode> {
    let api = if matches!(
        request.uri().path(),
        "/ws" | "/ws/watch" | "/ws/modes" | "/ws/meters"
    ) {
        "WS client"
    } else {
        "REST"
    };
    let method = match *request.method() {
        Method::GET => "GET",
        Method::POST => "POST",
        Method::PUT => "PUT",
        _ => "autre",
    };
    log::debug!("{api}: requête {method}");
    if !safe_headers(request.headers()) {
        log::warn!("{api}: réponse 403");
        return Err(StatusCode::FORBIDDEN);
    }
    let response = next.run(request).await;
    let status = response.status();
    if status.is_server_error() {
        log::error!("{api}: réponse {status}");
    } else if status.is_client_error() {
        log::warn!("{api}: réponse {status}");
    } else {
        log::debug!("{api}: réponse {status}");
    }
    Ok(response)
}

#[derive(Default)]
struct Tracking {
    invalid: [bool; OutputSource::ALL.len()],
    channels: [[Option<u8>; 2]; 2],
}

impl Tracking {
    fn event(&mut self, state: &mut ControlState, data: &[u8]) {
        let Some(event) = decode_event(data) else {
            return;
        };
        let (source, value, channel) = match event {
            Event::MonitorTrim(v) => (OutputSource::Monitor, v, 0),
            Event::Headphones1Trim(v) => (
                OutputSource::Headphones1,
                v,
                if data[..4] == PARAMETER_ID_HEADPHONES_1_TRIM[0] {
                    0
                } else {
                    1
                },
            ),
            Event::Headphones2Trim(v) => (
                OutputSource::Headphones2,
                v,
                if data[..4] == PARAMETER_ID_HEADPHONES_2_TRIM[0] {
                    0
                } else {
                    1
                },
            ),
            Event::LineTrim(source, _, v) => {
                let invalid = &mut self.invalid[source.index()];
                if !*invalid {
                    *invalid = v > MAX_OUTPUT_TRIM;
                    apply_event(state, event);
                }
                return;
            }
            _ => {
                apply_event(state, event);
                return;
            }
        };
        let i = source.index();
        if self.invalid[i] {
            return;
        }
        if value > MAX_OUTPUT_TRIM {
            self.invalid[i] = true;
            state.output_mut(source).trim = None;
        } else {
            if i > 0 {
                self.channels[i - 1][channel] = Some(value);
            }
            if i == 0 {
                state.output_mut(source).trim = Some(value);
            } else {
                let [left, right] = self.channels[i - 1];
                state.output_mut(source).trim = if left.is_some() && left == right {
                    left
                } else {
                    None
                };
            }
        }
    }
}

async fn adjust(
    method: Method,
    Path(output): Path<String>,
    State(tx): State<mpsc::Sender<Request>>,
    Json(body): Json<Adjustment>,
) -> (StatusCode, Json<ResultBody>) {
    let operation = if method == Method::PUT {
        Operation::Absolute(body.db)
    } else {
        Operation::Relative(body.db)
    };
    let (status, body) = resolve(enqueue(&tx, &output, operation).await).await;
    (status, Json(body))
}

type Reply = (StatusCode, ResultBody);
type Pending = Result<oneshot::Receiver<Reply>, Reply>;

fn reply_without_trim(status: StatusCode, message: &'static str) -> Reply {
    (
        status,
        ResultBody {
            status: message,
            trim: None,
        },
    )
}

async fn enqueue(tx: &mpsc::Sender<Request>, output: &str, operation: Operation) -> Pending {
    let Some(source) = OutputSource::ALL
        .into_iter()
        .find(|source| source.id() == output)
    else {
        return Err(match operation {
            Operation::Mute(_) | Operation::Mono(_) => {
                reply_without_trim(StatusCode::BAD_REQUEST, "invalid_payload")
            }
            _ => reply_without_trim(StatusCode::NOT_FOUND, "unknown_output"),
        });
    };
    let max = i16::from(MAX_OUTPUT_TRIM);
    let valid = match operation {
        Operation::Relative(db) => db != 0 && (-max..=max).contains(&db),
        Operation::Absolute(db) => (-max..=0).contains(&db),
        Operation::Mute(_) | Operation::Mono(_) => true,
    };
    if !valid {
        return Err(reply_without_trim(StatusCode::BAD_REQUEST, "invalid_db"));
    }
    let (reply, rx) = oneshot::channel();
    log::debug!("API: {source:?} {operation}");
    tx.send((source, operation, reply))
        .await
        .map_err(|_| reply_without_trim(StatusCode::SERVICE_UNAVAILABLE, "disconnected"))?;
    Ok(rx)
}

async fn resolve(pending: Pending) -> Reply {
    match pending {
        Ok(rx) => rx.await.unwrap_or_else(|_| {
            reply_without_trim(StatusCode::SERVICE_UNAVAILABLE, "disconnected")
        }),
        Err(reply) => reply,
    }
}

async fn execute<S>(
    socket: &mut S,
    state: &mut ControlState,
    tracking: &mut Tracking,
    source: OutputSource,
    operation: Operation,
) -> Result<(StatusCode, ResultBody), Box<dyn Error>>
where
    S: Sink<Message> + Unpin,
    S::Error: Error + 'static,
{
    let output = state.output(source);
    let mode = match operation {
        Operation::Mute(muted) if source.has_mute_mapping() => Some((
            output.muted,
            muted,
            ControlCommand::SetMute { source, muted },
        )),
        Operation::Mono(mono) if source.supports_mono() => {
            Some((output.mono, mono, ControlCommand::SetMono { source, mono }))
        }
        Operation::Mute(_) | Operation::Mono(_) => {
            return Ok(reply_without_trim(StatusCode::BAD_REQUEST, "unsupported"));
        }
        _ => None,
    };
    if let Some((current, enabled, command)) = mode {
        let Some(current) = current else {
            return Ok(reply_without_trim(StatusCode::CONFLICT, "unknown_state"));
        };
        if current == enabled {
            return Ok(reply_without_trim(StatusCode::OK, "unchanged"));
        }
        // CueMix may not echo our own writes. Commit the estimate only after a successful send.
        let mut next = *state;
        tokio::time::timeout(WRITE_TIMEOUT, send_command(socket, &mut next, command)).await??;
        *state = next;
        return Ok(reply_without_trim(StatusCode::OK, "sent"));
    }
    let headphones = matches!(
        source,
        OutputSource::Headphones1 | OutputSource::Headphones2
    );
    let trim = state.output(source).trim;
    let trim = if source.is_line() {
        let channels = state.line_channels(source);
        match (operation, channels) {
            (Operation::Absolute(target), [Some(left), Some(right)])
                if left != right && left <= MAX_OUTPUT_TRIM && right <= MAX_OUTPUT_TRIM =>
            {
                // Base the adjustment on a channel that must change so both frames are sent.
                let base = if i16::from(left) == -target {
                    right
                } else {
                    left
                };
                state.output_mut(source).trim = Some(base);
                Some(base)
            }
            _ => trim.filter(|&v| channels == [Some(v); 2]),
        }
    } else if headphones {
        trim.filter(|&v| tracking.channels[source.index() - 1] == [Some(v); 2])
    } else {
        trim
    };
    let Some(trim) = trim else {
        return Ok(reply_without_trim(StatusCode::CONFLICT, "unknown_volume"));
    };
    let db = match operation {
        Operation::Relative(delta) => delta,
        Operation::Absolute(target) => target + i16::from(trim),
        Operation::Mute(_) | Operation::Mono(_) => unreachable!(),
    };
    let command = ControlCommand::AdjustVolume {
        source,
        direction: if db > 0 {
            Direction::Louder
        } else {
            Direction::Quieter
        },
        step: db.unsigned_abs() as u8,
    };
    match tokio::time::timeout(WRITE_TIMEOUT, send_command(socket, state, command)).await {
        Ok(Ok(action)) => {
            if action.is_some() && headphones {
                tracking.channels[source.index() - 1] = [state.output(source).trim; 2];
            }
            Ok((
                StatusCode::OK,
                ResultBody {
                    status: match (action, operation) {
                        (Some(_), _) => "sent",
                        (None, Operation::Absolute(_)) => "unchanged",
                        _ => "limit",
                    },
                    trim: state.output(source).trim,
                },
            ))
        }
        result => {
            log::error!("CueMix: écriture échouée ou délai dépassé");
            if source.is_line() {
                state.clear_line(source);
            } else {
                state.output_mut(source).trim = None;
                if headphones {
                    tracking.channels[source.index() - 1] = [None; 2];
                }
            }
            Err(match result {
                Ok(Err(error)) => error,
                Err(error) => error.into(),
                Ok(Ok(_)) => unreachable!(),
            })
        }
    }
}

async fn process_request<S>(
    socket: &mut S,
    state: &mut ControlState,
    tracking: &mut Tracking,
    (source, operation, reply): Request,
) -> Result<(), Box<dyn Error>>
where
    S: Sink<Message> + Unpin,
    S::Error: Error + 'static,
{
    if reply.is_closed() {
        log::debug!("CueMix: {source:?} {operation} annulé avant traitement");
        return Ok(());
    }
    match execute(socket, state, tracking, source, operation).await {
        Ok(result) => {
            log::debug!(
                "CueMix: résultat {source:?} {operation} status={} trim={:?}",
                result.1.status,
                result.1.trim
            );
            let _ = reply.send(result);
            Ok(())
        }
        Err(_) => {
            log::error!("CueMix: résultat {source:?} {operation} status=write_failed");
            let _ = reply.send((
                StatusCode::SERVICE_UNAVAILABLE,
                ResultBody {
                    status: "write_failed",
                    trim: None,
                },
            ));
            Err("CueMix write failed or timed out".into())
        }
    }
}

// Only adjacent absolute targets for the same output can replace each other.
fn latest_target(
    mut current: Request,
    rx: &mut mpsc::Receiver<Request>,
    deferred: &mut Option<Request>,
) -> Request {
    if matches!(current.1, Operation::Absolute(_)) {
        for _ in 0..rx.len() {
            let Ok(next) = rx.try_recv() else { break };
            if next.2.is_closed() {
                continue;
            }
            if next.0 != current.0 || !matches!(next.1, Operation::Absolute(_)) {
                *deferred = Some(next);
                break;
            }
            log::debug!("CueMix: {:?} {} status=superseded", current.0, current.1);
            let _ = current.2.send((
                StatusCode::OK,
                ResultBody {
                    status: "superseded",
                    trim: None,
                },
            ));
            current = next;
        }
    }
    current
}

enum Input {
    Device(Option<Result<Message, tokio_tungstenite::tungstenite::Error>>),
    Request(Option<Request>),
}

async fn next_input<S>(
    socket: &mut S,
    rx: &mut mpsc::Receiver<Request>,
    deferred: &mut Option<Request>,
) -> Input
where
    S: Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    tokio::select! {
        biased;
        message = socket.next() => Input::Device(message),
        request = async {
            match deferred.take() {
                Some(request) => Some(request),
                None => rx.recv().await,
            }
        } => Input::Request(request.map(|r| latest_target(r, rx, deferred))),
    }
}

fn router(
    tx: mpsc::Sender<Request>,
    volumes: watch::Receiver<ws::Volumes>,
    modes: watch::Receiver<ws::Modes>,
    meters: watch::Receiver<ws::Meters>,
) -> Router {
    Router::new()
        .route("/volume/{output}", post(adjust).put(adjust))
        .route("/ws", get(ws::upgrade))
        .route(
            "/ws/watch",
            get(ws::observe::<ws::Volumes, true>).with_state(volumes),
        )
        .route(
            "/ws/modes",
            get(ws::observe::<ws::Modes, true>).with_state(modes),
        )
        .route(
            "/ws/meters",
            get(ws::observe::<ws::Meters, false>).with_state(meters),
        )
        .layer(middleware::from_fn(guard))
        .with_state(tx)
}

pub async fn serve<S>(mut socket: S, mut state: ControlState) -> Result<(), Box<dyn Error>>
where
    S: Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>>
        + Sink<Message, Error = tokio_tungstenite::tungstenite::Error>
        + Unpin,
{
    // A single decoded headphone event cannot establish both channel values.
    state.headphones1.trim = None;
    state.headphones2.trim = None;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8280").await?;
    let (tx, mut rx) = mpsc::channel::<Request>(32);
    let (updates, volumes) = watch::channel(ws::Volumes::from(&state));
    let (mode_updates, modes) = watch::channel(ws::Modes::from(&state));
    let (meter_updates, meters) = watch::channel(ws::Meters::default());
    let app = router(tx, volumes, modes, meters);
    let mut tracking = Tracking::default();
    log::info!("API: http://127.0.0.1:8280 + ws://127.0.0.1:8280/ws");
    let server = async { axum::serve(listener, app).await };
    tokio::pin!(server);
    let mut deferred = None;
    loop {
        tokio::select! {
            result = &mut server => return result.map_err(Into::into),
            input = next_input(&mut socket, &mut rx, &mut deferred) => match input {
                Input::Request(Some(request)) => process_request(&mut socket, &mut state, &mut tracking, request).await?,
                Input::Request(None) => return Err("API request queue closed".into()),
                Input::Device(Some(Ok(Message::Binary(data)))) => {
                    if let Some(frame) = decode_meter_frame(&data) {
                        meter_updates.send_replace(ws::Meters::from(frame));
                        continue;
                    }
                    if let Some(event) = decode_event(&data) {
                        log::debug!("CueMix: réception {event:?}");
                    } else {
                        log::trace!("CueMix: réception binaire inconnue longueur={}", data.len());
                    }
                    tracking.event(&mut state, &data);
                },
                Input::Device(Some(Ok(Message::Ping(data)))) => {
                    log::trace!("CueMix: réception Ping longueur={}", data.len());
                    log::trace!("CueMix: envoi Pong longueur={}", data.len());
                    if !matches!(tokio::time::timeout(WRITE_TIMEOUT, socket.send(Message::Pong(data))).await, Ok(Ok(()))) {
                        log::error!("CueMix: échec ou délai dépassé pour Pong");
                        return Err("CueMix Pong failed".into());
                    }
                },
                Input::Device(Some(Ok(Message::Pong(data)))) => log::trace!("CueMix: réception Pong longueur={}", data.len()),
                Input::Device(Some(Ok(Message::Text(data)))) => log::trace!("CueMix: réception texte longueur={}", data.len()),
                Input::Device(Some(Ok(Message::Close(_))) | None) => {
                    log::error!("CueMix: connexion fermée");
                    return Err("CueMix disconnected".into());
                },
                Input::Device(Some(Err(_))) => {
                    log::error!("CueMix: erreur de réception");
                    return Err("CueMix receive failed".into());
                },
                Input::Device(Some(Ok(Message::Frame(_)))) => log::trace!("CueMix: réception trame inconnue"),
            }
        }
        updates.send_if_modified(|published| published.update(&state));
        mode_updates.send_if_modified(|published| published.update(&state));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::sink;

    pub(super) const LINE_PAIRS: [(OutputSource, u8, u8); 5] = [
        (OutputSource::Line34, 1, 3),
        (OutputSource::Line56, 5, 7),
        (OutputSource::Line78, 6, 4),
        (OutputSource::Line910, 2, 0),
        (OutputSource::Line12, 12, 8),
    ];

    #[test]
    fn host_and_origin_are_restricted() {
        let mut headers = HeaderMap::new();
        assert!(!safe_headers(&headers));
        headers.insert(header::HOST, "localhost:8280".parse().unwrap());
        assert!(safe_headers(&headers));
        headers.insert(header::HOST, "127.0.0.1:8280".parse().unwrap());
        assert!(safe_headers(&headers));
        headers.insert(header::ORIGIN, "http://localhost:8280".parse().unwrap());
        assert!(!safe_headers(&headers));
        headers.remove(header::ORIGIN);
        headers.insert(header::HOST, "evil.example:8280".parse().unwrap());
        assert!(!safe_headers(&headers));
    }

    #[tokio::test]
    async fn repeated_hp2_writes_without_echo_use_estimated_channels() {
        let mut state = ControlState::default();
        let mut tracking = Tracking::default();
        tracking.event(&mut state, &[0x13, 0x88, 0, 0x0d, 28]);
        tracking.event(&mut state, &[0x13, 0x88, 0, 0x09, 28]);
        let mut socket = sink::drain::<Message>();
        for expected in [27, 26] {
            let (status, result) = execute(
                &mut socket,
                &mut state,
                &mut tracking,
                OutputSource::Headphones2,
                Operation::Relative(1),
            )
            .await
            .unwrap();
            assert_eq!(status, StatusCode::OK);
            assert_eq!(result.status, "sent");
            assert_eq!(result.trim, Some(expected));
        }
    }

    #[tokio::test]
    async fn stereo_adjustments_require_equal_channels_and_latest_matching_events() {
        for (source, a, b) in [
            (OutputSource::Headphones1, 0x0f, 0x0b),
            (OutputSource::Headphones2, 0x0d, 0x09),
        ]
        .into_iter()
        .chain(LINE_PAIRS)
        {
            let mut state = ControlState::default();
            // Even pre-populated state cannot stand in for two channel events.
            state.output_mut(source).trim = Some(20);
            let mut tracking = Tracking::default();
            let mut socket = sink::drain::<Message>();
            assert_eq!(
                execute(
                    &mut socket,
                    &mut state,
                    &mut tracking,
                    source,
                    Operation::Relative(1)
                )
                .await
                .unwrap()
                .1
                .status,
                "unknown_volume"
            );
            tracking.event(&mut state, &[0x13, 0x88, 0, a, 20]);
            assert_eq!(state.output(source).trim, None);
            tracking.event(&mut state, &[0x13, 0x88, 0, b, 21]);
            assert_eq!(
                execute(
                    &mut socket,
                    &mut state,
                    &mut tracking,
                    source,
                    Operation::Relative(1)
                )
                .await
                .unwrap()
                .1
                .status,
                "unknown_volume"
            );
            tracking.event(&mut state, &[0x13, 0x88, 0, b, 20]);
            assert_eq!(
                execute(
                    &mut socket,
                    &mut state,
                    &mut tracking,
                    source,
                    Operation::Relative(1)
                )
                .await
                .unwrap()
                .1
                .status,
                "sent"
            );
            // An external change to one channel makes the estimate unsafe.
            tracking.event(&mut state, &[0x13, 0x88, 0, a, 25]);
            assert_eq!(
                execute(
                    &mut socket,
                    &mut state,
                    &mut tracking,
                    source,
                    Operation::Relative(1)
                )
                .await
                .unwrap()
                .1
                .status,
                "unknown_volume"
            );
            tracking.event(&mut state, &[0x13, 0x88, 0, b, 25]);
            assert_eq!(state.output(source).trim, Some(25));
            assert_eq!(
                execute(
                    &mut socket,
                    &mut state,
                    &mut tracking,
                    source,
                    Operation::Relative(1)
                )
                .await
                .unwrap()
                .1
                .status,
                "sent"
            );
        }
    }

    #[tokio::test]
    async fn line_set_aligns_both_channels_then_adjusts_without_echo() {
        for (source, a, b) in LINE_PAIRS {
            for target in [20, 21, 30] {
                let mut state = ControlState::default();
                let mut tracking = Tracking::default();
                let mut frames = Vec::new();
                let mut socket = sink::unfold((), |(), frame: Message| {
                    frames.push(frame);
                    std::future::ready(Ok::<_, std::io::Error>(()))
                });
                tracking.event(&mut state, &[0x13, 0x88, 0, a, 20]);
                let set = Operation::Absolute(-i16::from(target));
                let (_, result) = execute(&mut socket, &mut state, &mut tracking, source, set)
                    .await
                    .unwrap();
                assert_eq!(result.status, "unknown_volume");
                tracking.event(&mut state, &[0x13, 0x88, 0, b, 21]);
                for (operation, status) in [
                    (set, "sent"),
                    (set, "unchanged"),
                    (Operation::Relative(1), "sent"),
                ] {
                    let (_, result) =
                        execute(&mut socket, &mut state, &mut tracking, source, operation)
                            .await
                            .unwrap();
                    assert_eq!(result.status, status);
                }
                assert_eq!(state.line_channels(source), [Some(target - 1); 2]);
                assert_eq!(
                    frames,
                    [target, target - 1]
                        .into_iter()
                        .flat_map(|trim| [a, b]
                            .map(|id| Message::binary(vec![0x13, 0x88, 0, id, 0, 1, trim])))
                        .collect::<Vec<_>>()
                );
            }
        }
    }

    #[tokio::test]
    async fn line_invalid_channel_blocks_alignment() {
        for (source, a, b) in LINE_PAIRS {
            let mut state = ControlState::default();
            let mut tracking = Tracking::default();
            for (id, value) in [(a, 20), (b, 21), (a, 101), (a, 20)] {
                tracking.event(&mut state, &[0x13, 0x88, 0, id, value]);
            }
            let (_, result) = execute(
                &mut sink::drain::<Message>(),
                &mut state,
                &mut tracking,
                source,
                Operation::Absolute(-30),
            )
            .await
            .unwrap();
            assert_eq!(result.status, "unknown_volume");
        }
    }

    #[tokio::test]
    async fn ready_device_events_and_disconnect_precede_requests() {
        let (tx, mut rx) = mpsc::channel(2);
        let (reply, result) = oneshot::channel();
        tx.send((OutputSource::Monitor, Operation::Relative(1), reply))
            .await
            .unwrap();
        let mut events =
            futures_util::stream::iter([Ok(Message::Binary(vec![0x13, 0x93, 0, 0, 30].into()))]);
        let mut state = ControlState::default();
        state.monitor.trim = Some(20);
        let mut tracking = Tracking::default();
        match next_input(&mut events, &mut rx, &mut None).await {
            Input::Device(Some(Ok(Message::Binary(data)))) => tracking.event(&mut state, &data),
            _ => panic!("device event must come first"),
        }
        // The ready disconnect must also precede the queued request.
        assert!(matches!(
            next_input(&mut events, &mut rx, &mut None).await,
            Input::Device(None)
        ));
        let mut idle = futures_util::stream::pending();
        let Input::Request(Some(request)) = next_input(&mut idle, &mut rx, &mut None).await else {
            panic!("request should be ready");
        };
        process_request(
            &mut sink::drain::<Message>(),
            &mut state,
            &mut tracking,
            request,
        )
        .await
        .unwrap();
        assert_eq!(result.await.unwrap().1.trim, Some(29));
    }

    #[tokio::test]
    async fn stalled_second_headphone_frame_fails_closed() {
        let mut state = ControlState::default();
        let mut tracking = Tracking::default();
        tracking.event(&mut state, &[0x13, 0x88, 0, 0x0f, 20]);
        tracking.event(&mut state, &[0x13, 0x88, 0, 0x0b, 20]);
        let socket = sink::unfold(0, |count, _: Message| async move {
            if count == 0 {
                Ok::<_, std::io::Error>(count + 1)
            } else {
                std::future::pending().await
            }
        });
        tokio::pin!(socket);
        let (reply, result) = oneshot::channel();
        assert!(
            process_request(
                &mut socket,
                &mut state,
                &mut tracking,
                (OutputSource::Headphones1, Operation::Relative(1), reply)
            )
            .await
            .is_err()
        );
        let (status, body) = result.await.unwrap();
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body.status, "write_failed");
        assert_eq!(state.headphones1.trim, None);
    }

    #[tokio::test]
    async fn cancelled_request_is_not_executed() {
        let mut state = ControlState::default();
        state.monitor.trim = Some(20);
        let mut tracking = Tracking::default();
        let mut socket = sink::drain::<Message>();
        let (reply, receiver) = oneshot::channel();
        drop(receiver);
        process_request(
            &mut socket,
            &mut state,
            &mut tracking,
            (OutputSource::Monitor, Operation::Relative(1), reply),
        )
        .await
        .unwrap();
        assert_eq!(state.monitor.trim, Some(20));
    }

    #[tokio::test]
    async fn failed_second_stereo_frame_invalidates_state() {
        for (source, a, b, right, operation) in [(
            OutputSource::Headphones1,
            0x0f,
            0x0b,
            20,
            Operation::Relative(1),
        )]
        .into_iter()
        .chain(LINE_PAIRS.map(|(source, a, b)| (source, a, b, 21, Operation::Absolute(-20))))
        {
            let mut state = ControlState::default();
            let mut tracking = Tracking::default();
            tracking.event(&mut state, &[0x13, 0x88, 0, a, 20]);
            tracking.event(&mut state, &[0x13, 0x88, 0, b, right]);
            let socket = sink::unfold(0, |count, _: Message| async move {
                if count == 0 {
                    Ok(count + 1)
                } else {
                    Err(std::io::Error::other("write failed"))
                }
            });
            tokio::pin!(socket);
            assert!(
                execute(&mut socket, &mut state, &mut tracking, source, operation)
                    .await
                    .is_err()
            );
            assert_eq!(state.output(source).trim, None);
            assert_eq!(tracking.channels[0], [None; 2]);
            assert_eq!(state.line_channels, [[None; 2]; 5]);
        }
    }

    #[tokio::test]
    async fn pot_burst_sends_last_target_then_preserves_relative_steps() {
        let (tx, mut rx) = mpsc::channel(8);
        let mut replies = Vec::new();
        for operation in [
            Operation::Absolute(-21),
            Operation::Absolute(-22),
            Operation::Absolute(-23),
            Operation::Mute(true),
            Operation::Relative(-1),
            Operation::Absolute(-24),
        ] {
            let (reply, result) = oneshot::channel();
            tx.try_send((OutputSource::Headphones2, operation, reply))
                .unwrap();
            replies.push(result);
        }
        let mut state = ControlState::default();
        let mut tracking = Tracking::default();
        for id in [0x0d, 0x09] {
            tracking.event(&mut state, &[0x13, 0x88, 0, id, 20]);
        }
        let mut idle = futures_util::stream::pending();
        let mut frames = Vec::new();
        let mut socket = sink::unfold((), |(), frame: Message| {
            frames.push(frame);
            std::future::ready(Ok::<_, std::io::Error>(()))
        });
        let mut deferred = None;
        while deferred.is_some() || !rx.is_empty() {
            let Input::Request(Some(request)) = next_input(&mut idle, &mut rx, &mut deferred).await
            else {
                panic!()
            };
            process_request(&mut socket, &mut state, &mut tracking, request)
                .await
                .unwrap();
        }
        for (reply, expected) in replies.into_iter().zip([
            "superseded",
            "superseded",
            "sent",
            "unknown_state",
            "sent",
            "unchanged",
        ]) {
            assert_eq!(reply.await.unwrap().1.status, expected);
        }
        let expected: Vec<_> = [23, 24]
            .into_iter()
            .flat_map(|trim| {
                crate::protocol::encode_action(crate::command::ControlAction::SetVolume {
                    source: OutputSource::Headphones2,
                    trim,
                })
                .unwrap()
                .into_iter()
                .map(|frame| Message::Binary(frame.into()))
            })
            .collect();
        assert_eq!(frames, expected);
    }

    #[tokio::test]
    async fn absolute_targets_reject_invalid_levels_and_unknown_state() {
        let (tx, _rx) = mpsc::channel(1);
        for db in [-101, 1] {
            let (status, _) = adjust(
                Method::PUT,
                Path("monitors12".into()),
                State(tx.clone()),
                Json(Adjustment { db }),
            )
            .await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
        }
        let (status, _) = execute(
            &mut sink::drain::<Message>(),
            &mut ControlState::default(),
            &mut Tracking::default(),
            OutputSource::Monitor,
            Operation::Absolute(0),
        )
        .await
        .unwrap();
        assert_eq!(status, StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn validates_requests() {
        let (tx, _) = mpsc::channel(1);
        let (status, _) = adjust(
            Method::POST,
            Path("bad".into()),
            State(tx.clone()),
            Json(Adjustment { db: 1 }),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = adjust(
            Method::POST,
            Path("monitors12".into()),
            State(tx),
            Json(Adjustment { db: 101 }),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn unknown_and_relative_volume_are_safe() {
        let mut state = ControlState::default();
        let mut socket = sink::drain::<Message>();
        let mut tracking = Tracking::default();
        let (status, _) = execute(
            &mut socket,
            &mut state,
            &mut tracking,
            OutputSource::Monitor,
            Operation::Relative(3),
        )
        .await
        .unwrap();
        assert_eq!(status, StatusCode::CONFLICT);
        state.monitor.trim = Some(2);
        let (_, result) = execute(
            &mut socket,
            &mut state,
            &mut tracking,
            OutputSource::Monitor,
            Operation::Relative(3),
        )
        .await
        .unwrap();
        assert_eq!(result.trim, Some(0));
        tracking.event(&mut state, &[0x13, 0x93, 0, 0, 0]);
        let (_, result) = execute(
            &mut socket,
            &mut state,
            &mut tracking,
            OutputSource::Monitor,
            Operation::Relative(-5),
        )
        .await
        .unwrap();
        assert_eq!(result.trim, Some(5));
        assert_eq!(state.headphones1.trim, None);
    }
}
