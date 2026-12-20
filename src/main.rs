mod command;
mod help;
mod locale;
mod preferences;
mod protocol;
mod rest;
mod theme;
mod ui;

use command::{
    Command as _, ControlAction, ControlCommand, ControlState, Direction, MAX_OUTPUT_TRIM,
    OutputSource,
};
use crossterm::event::{Event as TerminalEvent, EventStream, KeyCode, KeyEventKind, KeyModifiers};
use futures_util::{Sink, SinkExt, Stream, StreamExt};
use locale::Locale;
use preferences::{
    load_last_selected_source, load_legacy_theme, remove_legacy_theme, save_last_selected_source,
};
use protocol::{Event as DeviceEvent, MeterFrame, decode_event, decode_meter_frame, encode_action};
use std::{
    env,
    error::Error,
    time::{Duration, Instant},
};
use theme::Theme;
use tokio::time::{MissedTickBehavior, interval, timeout};
use tokio_tungstenite::{connect_async, tungstenite::Message};

const DEFAULT_HOST: &str = "127.0.0.1";
const DEFAULT_PORT: u16 = 1281;
const DEFAULT_SERIAL: &str = "828E0000XX";
const HOLD_REPEAT_INTERVAL: Duration = Duration::from_millis(250);
const HOLD_TICKER_INTERVAL: Duration = Duration::from_millis(25);
const KEY_REPEAT_TIMEOUT: Duration = Duration::from_millis(250);
const INITIAL_REPEAT_DELAY: Duration = Duration::from_millis(750);

fn decode_key(code: KeyCode, modifiers: KeyModifiers, source: OutputSource) -> Option<KeyInput> {
    match code {
        KeyCode::Left => Some(KeyInput::SelectSource(source.previous())),
        KeyCode::Right => Some(KeyInput::SelectSource(source.next())),
        KeyCode::Up => Some(KeyInput::Command(ControlCommand::AdjustVolume {
            source,
            direction: Direction::Louder,
            step: if modifiers.contains(KeyModifiers::SHIFT) {
                3
            } else {
                1
            },
        })),
        KeyCode::Down => Some(KeyInput::Command(ControlCommand::AdjustVolume {
            source,
            direction: Direction::Quieter,
            step: if modifiers.contains(KeyModifiers::SHIFT) {
                3
            } else {
                1
            },
        })),
        KeyCode::Char('a' | 'A') if source.is_line() => {
            Some(KeyInput::Command(ControlCommand::AlignLine(source)))
        }
        KeyCode::Char('m' | 'M') if source.has_mute_mapping() => {
            Some(KeyInput::Command(ControlCommand::ToggleMute(source)))
        }
        KeyCode::Char('o' | 'O') => Some(KeyInput::Command(ControlCommand::ToggleMono(source))),
        KeyCode::Char('t' | 'T') => Some(KeyInput::OpenThemePicker),
        KeyCode::Char('-') => Some(KeyInput::MeterCeiling(-1)),
        KeyCode::Char('+' | '=') => Some(KeyInput::MeterCeiling(1)),
        KeyCode::Char('q') | KeyCode::Esc => Some(KeyInput::Quit),
        _ => None,
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyInput {
    Command(ControlCommand),
    SelectSource(OutputSource),
    OpenThemePicker,
    MeterCeiling(i8),
    Quit,
}

struct RestoreTui;
impl Drop for RestoreTui {
    fn drop(&mut self) {
        ratatui::restore();
    }
}
fn format_db(db: i16) -> String {
    if db == -i16::from(MAX_OUTPUT_TRIM) {
        "-∞".to_owned()
    } else {
        db.to_string()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TraceFormat {
    Raw,
    Events,
}

#[derive(Clone, Copy)]
enum Mode {
    Interactive,
    Trace(TraceFormat),
    Rest,
    Command(ControlCommand),
}

#[derive(Clone, Copy)]
struct HeldArrow {
    source: OutputSource,
    direction: Direction,
    started_at: Instant,
    last_event_at: Instant,
    saw_repeat: bool,
    next_tick_at: Instant,
}

impl HeldArrow {
    fn new(source: OutputSource, direction: Direction, now: Instant) -> Self {
        Self {
            source,
            direction,
            started_at: now,
            last_event_at: now,
            saw_repeat: false,
            next_tick_at: now + HOLD_REPEAT_INTERVAL,
        }
    }

    fn observe_repeat(&mut self, now: Instant) {
        self.last_event_at = now;
        self.saw_repeat = true;
    }

    fn is_active(self, now: Instant) -> bool {
        let since_last_event = now.saturating_duration_since(self.last_event_at);
        if self.saw_repeat {
            since_last_event <= KEY_REPEAT_TIMEOUT
        } else {
            now.saturating_duration_since(self.started_at) <= INITIAL_REPEAT_DELAY
        }
    }
}

fn trace_format_option(argument: Option<&str>) -> Option<TraceFormat> {
    match argument {
        Some("--raw") => Some(TraceFormat::Raw),
        Some("--events") => Some(TraceFormat::Events),
        _ => None,
    }
}

fn arrow_direction(code: KeyCode) -> Option<Direction> {
    match code {
        KeyCode::Up => Some(Direction::Louder),
        KeyCode::Down => Some(Direction::Quieter),
        _ => None,
    }
}

fn hold_step(held_for: Duration) -> u8 {
    if held_for < Duration::from_secs(1) {
        1
    } else if held_for < Duration::from_secs(3) {
        2
    } else if held_for < Duration::from_secs(5) {
        3
    } else {
        5
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let _ = locale::Locale::ensure_config_file();
    let locale = locale::Locale::current();
    let mut host = env::var("MOTU_HOST").unwrap_or_else(|_| DEFAULT_HOST.to_owned());
    let mut port = env::var("MOTU_PORT")
        .unwrap_or_else(|_| DEFAULT_PORT.to_string())
        .parse::<u16>()?;
    let mut serial = env::var("MOTU_SERIAL").unwrap_or_else(|_| DEFAULT_SERIAL.to_owned());
    let mut mode = None;
    let mut output = None;
    let mut log_level = None;
    let mut args = env::args().skip(1).peekable();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--host" => {
                host = args
                    .next()
                    .ok_or_else(|| locale.text("MISSING_OPTION").replace("{OPTION}", "--host"))?
            }
            "--port" => {
                port = args
                    .next()
                    .ok_or_else(|| locale.text("MISSING_OPTION").replace("{OPTION}", "--port"))?
                    .parse()?
            }
            "--serial" => {
                serial = args.next().ok_or_else(|| {
                    locale
                        .text("MISSING_OPTION")
                        .replace("{OPTION}", "--serial")
                })?
            }
            "--output" => {
                let value = args
                    .next()
                    .ok_or("--output requires an output identifier")?;
                output = Some(
                    OutputSource::ALL
                        .into_iter()
                        .find(|source| source.id() == value)
                        .ok_or_else(|| format!("Unknown output: {value}"))?,
                );
            }
            "up" => {
                mode = Some(Mode::Command(ControlCommand::AdjustVolume {
                    source: OutputSource::Monitor,
                    direction: Direction::Louder,
                    step: 1,
                }))
            }
            "down" => {
                mode = Some(Mode::Command(ControlCommand::AdjustVolume {
                    source: OutputSource::Monitor,
                    direction: Direction::Quieter,
                    step: 1,
                }))
            }
            "mute" => {
                mode = Some(Mode::Command(ControlCommand::SetMute {
                    source: OutputSource::Monitor,
                    muted: true,
                }))
            }
            "unmute" => {
                mode = Some(Mode::Command(ControlCommand::SetMute {
                    source: OutputSource::Monitor,
                    muted: false,
                }))
            }
            "toggle-mute" => {
                mode = Some(Mode::Command(ControlCommand::ToggleMute(
                    OutputSource::Monitor,
                )))
            }
            "mono-on" | "mono-off" => {
                mode = Some(Mode::Command(ControlCommand::SetMono {
                    source: OutputSource::Monitor,
                    mono: arg == "mono-on",
                }))
            }
            "toggle-mono" => {
                mode = Some(Mode::Command(ControlCommand::ToggleMono(
                    OutputSource::Monitor,
                )))
            }
            "interactive" => mode = Some(Mode::Interactive),
            "serve" => mode = Some(Mode::Rest),
            "--no-logs" => log_level = Some(log::LevelFilter::Off),
            "--log-level" => {
                let value = args.next().ok_or_else(|| {
                    locale
                        .text("MISSING_OPTION")
                        .replace("{OPTION}", "--log-level")
                })?;
                log_level = Some(
                    value
                        .parse::<log::LevelFilter>()
                        .map_err(|_| "--log-level: off|error|warn|info|debug|trace")?,
                );
            }
            "trace" => {
                let format = match trace_format_option(args.peek().map(String::as_str)) {
                    Some(format) => {
                        args.next();
                        format
                    }
                    None => TraceFormat::Raw,
                };
                mode = Some(Mode::Trace(format));
            }
            "--help" | "-h" => {
                if let Some(mode) = mode {
                    help::print(&help::command(mode, locale));
                    return Ok(());
                }
                let help = match locale {
                    locale::Locale::En => {
                        "Usage: remote-828 [--host HOST] [--port PORT] [--serial SERIAL] [interactive|trace [--raw|--events]|up|down|mute|unmute|toggle-mono]\nNo command starts interactive mode and the last selected panel is restored ({MONITOR} by default). `trace` passively prints raw WebSocket frames; `trace --events` shows five-byte parameter-event candidates, including unknown IDs. ←/→ changes panel; Space opens the panel list; ↑/↓ adjusts volume; Shift+↑/↓: ±3 dB; m toggles mute when state is known; o toggles {MONITOR} mono; t previews color themes (arrows browse, Enter applies, Esc cancels); - and + lower or raise the level at which the meter is full; q/Esc quits.\nDefaults: {HOST}:{PORT}/{SERIAL}\nEnvironment: MOTU_HOST, MOTU_PORT, MOTU_SERIAL (CLI options override these); MOTU_WS_URL overrides the full URL"
                    }
                    locale::Locale::Fr => {
                        "Utilisation : remote-828 [--host HÔTE] [--port PORT] [--serial SÉRIE] [interactive|trace [--raw|--events]|up|down|mute|unmute|toggle-mono]\nSans commande, l’application démarre en mode interactif et restaure le dernier panneau sélectionné ({MONITOR} par défaut). `trace` affiche les trames WebSocket brutes ; `trace --events` affiche les événements candidats de cinq octets, y compris les identifiants inconnus. ←/→ change de panneau ; Espace ouvre la liste ; ↑/↓ règle le volume ; Maj+↑/↓ : ±3 dB ; m active/désactive le muet si l’état est connu ; o active/désactive le mono de {MONITOR} ; t prévisualise les thèmes (flèches pour parcourir, Entrée valide, Échap annule) ; - et + règlent le niveau où le vumètre est plein ; q/Échap quitte.\nValeurs par défaut : {HOST}:{PORT}/{SERIAL}\nVariables d’environnement : MOTU_HOST, MOTU_PORT, MOTU_SERIAL (options CLI prioritaires) ; MOTU_WS_URL remplace l’adresse complète"
                    }
                    locale::Locale::Es => {
                        "Uso: remote-828 [--host HOST] [--port PUERTO] [--serial SERIE] [interactive|trace [--raw|--events]|up|down|mute|unmute|toggle-mono]\nSin comando se inicia el modo interactivo y se restaura el último panel seleccionado ({MONITOR} por defecto). `trace` muestra tramas WebSocket sin procesar; `trace --events` muestra eventos candidatos de cinco bytes, incluidos identificadores desconocidos. ←/→ cambia de panel; Espacio abre la lista; ↑/↓ ajusta el volumen; Mayús+↑/↓: ±3 dB; m alterna el silencio si se conoce el estado; o alterna mono en {MONITOR}; t previsualiza temas (flechas para recorrer, Intro aplica, Esc cancela); - y + ajustan el nivel con el que el vúmetro está lleno; q/Esc sale.\nValores predeterminados: {HOST}:{PORT}/{SERIAL}\nEntorno: MOTU_HOST, MOTU_PORT, MOTU_SERIAL (las opciones CLI tienen prioridad); MOTU_WS_URL reemplaza la URL completa"
                    }
                    locale::Locale::De => {
                        "Verwendung: remote-828 [--host HOST] [--port PORT] [--serial SERIENNUMMER] [interactive|trace [--raw|--events]|up|down|mute|unmute|toggle-mono]\nOhne Befehl startet der interaktive Modus und stellt den zuletzt gewählten Ausgang wieder her ({MONITOR} als Vorgabe). `trace` gibt rohe WebSocket-Frames aus; `trace --events` zeigt fünf Byte lange Parameter-Ereigniskandidaten einschließlich unbekannter IDs. ←/→ wechselt den Ausgang; Leertaste öffnet die Ausgangsliste; ↑/↓ regelt die Lautstärke; Umschalt+↑/↓: ±3 dB; m schaltet Stummschaltung um, falls der Status bekannt ist; o schaltet Mono für {MONITOR} um; t zeigt Farbthemen als Vorschau (Pfeile wählen, Enter übernimmt, Esc bricht ab); - und + stellen den Pegel ein, bei dem die Anzeige voll ist; q/Esc beendet.\nVorgaben: {HOST}:{PORT}/{SERIAL}\nUmgebung: MOTU_HOST, MOTU_PORT, MOTU_SERIAL (CLI-Optionen haben Vorrang); MOTU_WS_URL ersetzt die vollständige URL"
                    }
                };
                let commands = match locale {
                    Locale::En => "Commands",
                    Locale::Fr => "Commandes",
                    Locale::Es => "Comandos",
                    Locale::De => "Befehle",
                };
                let (before_controls, _) = help.split_once(". `trace`").unwrap();
                let help = format!("{before_controls}.")
                    .replace(
                        " [interactive|trace [--raw|--events]|up|down|mute|unmute|toggle-mono]",
                        " [COMMAND]",
                    )
                    .replace("{MONITOR}", OutputSource::Monitor.label())
                    .replace("{HOST}", &host)
                    .replace("{PORT}", &port.to_string())
                    .replace("{SERIAL}", &serial)
                    .replace(
                        &format!(" ({MONITOR}", MONITOR = OutputSource::Monitor.label()),
                        &format!("\n  ({MONITOR}", MONITOR = OutputSource::Monitor.label()),
                    );
                help::print(&format!(
                    "{}\n\n{}\n\n{commands}:\n{}\n\n  remote-828 up --output headphones1\n  remote-828 <COMMAND> --help",
                    help,
                    help::connection(locale),
                    help::command_list(locale)
                ));
                return Ok(());
            }
            _ => {
                return Err(locale.text("UNKNOWN_ARG").replace("{ARG}", &arg).into());
            }
        }
    }
    if host.is_empty() || host.contains('/') || serial.is_empty() || serial.contains('/') {
        return Err(locale.text("BAD_HOST_SERIAL").into());
    }
    let mode = match (mode.unwrap_or(Mode::Interactive), output) {
        (
            Mode::Command(ControlCommand::AdjustVolume {
                direction, step, ..
            }),
            Some(source),
        ) => Mode::Command(ControlCommand::AdjustVolume {
            source,
            direction,
            step,
        }),
        (Mode::Command(ControlCommand::SetMute { muted, .. }), Some(source)) => {
            Mode::Command(ControlCommand::SetMute { source, muted })
        }
        (Mode::Command(ControlCommand::ToggleMute(_)), Some(source)) => {
            Mode::Command(ControlCommand::ToggleMute(source))
        }
        (_, Some(_)) => {
            return Err(
                "--output is only available for up, down, mute, unmute and toggle-mute".into(),
            );
        }
        (mode, None) => mode,
    };
    if let Mode::Command(
        ControlCommand::SetMute { source, .. } | ControlCommand::ToggleMute(source),
    ) = mode
        && !source.has_mute_mapping()
    {
        return Err(command::CommandError::UnsupportedMute(source)
            .to_string()
            .into());
    }
    if matches!(mode, Mode::Rest) {
        log::set_logger(&rest::ServerLogger).map_err(|_| "Cannot initialize server logger")?;
        log::set_max_level(log_level.unwrap_or(log::LevelFilter::Info));
    } else if log_level.is_some() {
        return Err("--log-level / --no-logs: serve only".into());
    }
    let initial_source = match mode {
        Mode::Interactive => {
            let enabled = locale::Locale::load_enabled_outputs();
            let last = load_last_selected_source();
            if enabled[last.index()] {
                last
            } else {
                first_enabled_source(enabled)
            }
        }
        _ => OutputSource::Monitor,
    };
    let initial_theme = if matches!(mode, Mode::Interactive) {
        load_interactive_theme()
    } else {
        Theme::default()
    };
    let url = env::var("MOTU_WS_URL").unwrap_or_else(|_| format!("ws://{host}:{port}/{serial}"));
    if matches!(mode, Mode::Rest) {
        log::info!("CueMix: connexion");
    } else {
        println!("{}", locale.text("CONNECTING").replace("{URL}", &url));
    }
    let (mut socket, _) = if matches!(mode, Mode::Rest) {
        connect_async(&url)
            .await
            .map_err(|_| "CueMix connection failed")?
    } else {
        connect_async(&url).await?
    };
    if matches!(mode, Mode::Rest) {
        log::info!("CueMix: connexion établie");
    }
    let mut state = ControlState::default();
    if let Some(source) = required_initial_volume(mode, initial_source) {
        println!(
            "{}",
            locale
                .text("WAITING_VOLUME")
                .replace("{SOURCE}", source.label())
        );
        timeout(Duration::from_secs(10), async {
            loop {
                match socket.next().await {
                    Some(Ok(Message::Binary(data))) => {
                        if let Some(event) = decode_event(&data) {
                            if let DeviceEvent::MonitorTrim(value) = event
                                && value > MAX_OUTPUT_TRIM
                            {
                                break Err(locale
                                    .text("UNEXPECTED_MONITOR_VALUE")
                                    .replace("{SOURCE}", OutputSource::Monitor.label())
                                    .replace("{VALUE}", &value.to_string()));
                            }
                            apply_event(&mut state, event);
                        }
                        if state.output(source).trim.is_some() {
                            break Ok(());
                        }
                    }
                    Some(Ok(Message::Ping(data))) => {
                        if let Err(e) = socket.send(Message::Pong(data)).await {
                            break Err(e.to_string());
                        }
                    }
                    Some(Ok(Message::Close(frame))) => {
                        break Err(Locale::current()
                            .text("CONNECTION_CLOSED")
                            .replace("{FRAME:?}", &format!("{frame:?}")));
                    }
                    Some(Ok(_)) => {}
                    Some(Err(e)) => break Err(e.to_string()),
                    None => break Err(locale.text("WEBSOCKET_CLOSED").to_owned()),
                }
            }
        })
        .await
        .map_err(|_| {
            locale
                .text("TIMEOUT_VOLUME")
                .replace("{SOURCE}", source.label())
        })??;
    } else if !matches!(mode, Mode::Rest) {
        println!("{}", locale.text("CONNECTED"));
    }

    if needs_additional_initial_state(mode, &state) {
        let _ = timeout(Duration::from_millis(400), async {
            loop {
                if !needs_additional_initial_state(mode, &state) {
                    break;
                }
                match socket.next().await {
                    Some(Ok(Message::Binary(data))) => {
                        if let Some(event) = decode_event(&data) {
                            apply_event(&mut state, event);
                        }
                    }
                    Some(Ok(Message::Ping(data))) => {
                        if socket.send(Message::Pong(data)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(_)) => {}
                    Some(Err(_)) | None => break,
                }
            }
        })
        .await;
    }
    if matches!(mode, Mode::Interactive) {
        show_splash(initial_theme).await?;
    }
    match mode {
        Mode::Interactive => run_interactive(socket, state, initial_source, initial_theme).await?,
        Mode::Trace(format) => run_trace(socket, format, locale).await?,
        Mode::Rest => rest::serve(socket, state).await?,
        Mode::Command(command) => run_one_shot(socket, state, command, locale).await?,
    }
    Ok(())
}

async fn run_trace<S>(
    mut socket: S,
    format: TraceFormat,
    locale: locale::Locale,
) -> Result<(), Box<dyn Error>>
where
    S: Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>>
        + Sink<Message, Error = tokio_tungstenite::tungstenite::Error>
        + Unpin,
{
    match format {
        TraceFormat::Raw => println!("{}", locale.text("TRACE_RAW")),
        TraceFormat::Events => println!("{}", locale.text("TRACE_EVENTS")),
    }
    while let Some(message) = socket.next().await {
        match message? {
            Message::Binary(data) => match format {
                TraceFormat::Raw => println!(
                    "{} ({} bytes): {}",
                    locale.text("RX_BINARY"),
                    data.len(),
                    format_binary_frame(&data)
                ),
                TraceFormat::Events => {
                    if let Some(event) = format_parameter_event(&data, locale) {
                        println!("{event}");
                    }
                }
            },
            Message::Text(text) if matches!(format, TraceFormat::Raw) => {
                println!("{}: {text}", locale.text("RX_TEXT"))
            }
            Message::Text(_) => {}
            Message::Ping(data) => socket.send(Message::Pong(data)).await?,
            Message::Close(frame) => {
                println!(
                    "{}",
                    Locale::current()
                        .text("CONNECTION_CLOSED")
                        .replace("{FRAME:?}", &format!("{frame:?}"))
                );
                break;
            }
            _ => {}
        }
    }
    Ok(())
}

fn format_parameter_event(data: &[u8], locale: locale::Locale) -> Option<String> {
    if data.len() != 5 {
        return None;
    }
    let id = format_binary_frame(&data[..4]).replace(' ', "");
    let value = data[4];
    let label = match decode_event(data) {
        Some(DeviceEvent::MonitorTrim(_)) => format!(
            "{} {}",
            locale.text("VOLUME_LABEL"),
            OutputSource::Monitor.label()
        ),
        Some(DeviceEvent::MonitorMono(_)) => {
            format!("{} {}", locale.text("MONO"), OutputSource::Monitor.label())
        }
        Some(DeviceEvent::MonitorMute(_)) => format!(
            "{} {}",
            locale.text("MUTE_LABEL"),
            OutputSource::Monitor.label()
        ),
        Some(DeviceEvent::Headphones1Trim(_)) => format!(
            "{} {} PHONES #1",
            locale.text("VOLUME_LABEL"),
            locale.text("POSSIBLE")
        ),
        Some(DeviceEvent::Headphones1Mute(_)) => {
            format!("{} PHONES #1", locale.text("MUTE_LABEL"))
        }
        Some(DeviceEvent::Headphones2Trim(_)) => format!(
            "{} {} PHONES #2",
            locale.text("VOLUME_LABEL"),
            locale.text("POSSIBLE")
        ),
        Some(DeviceEvent::Headphones2Mute(_)) => {
            format!("{} PHONES #2", locale.text("MUTE_LABEL"))
        }
        Some(DeviceEvent::LineMute(source, _)) => {
            format!("{} {}", locale.text("MUTE_LABEL"), source.label())
        }
        Some(DeviceEvent::LineTrim(OutputSource::Line34, 0, _)) => {
            format!("{} LINE OUT 3", locale.text("VOLUME_LABEL"))
        }
        Some(DeviceEvent::LineTrim(OutputSource::Line34, 1, _)) => {
            format!("{} LINE OUT 4", locale.text("VOLUME_LABEL"))
        }
        Some(DeviceEvent::LineTrim(source, _, _)) => {
            format!("{} {}", locale.text("VOLUME_LABEL"), source.label())
        }
        None => locale.text("UNKNOWN_PARAM").to_owned(),
    };
    Some(format!(
        "{} {label} [{id}] = 0x{value:02x}",
        locale.text("RX_EVENT")
    ))
}

fn format_binary_frame(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn required_initial_volume(mode: Mode, initial_source: OutputSource) -> Option<OutputSource> {
    match mode {
        // Unequal line trims must not prevent the carousel from opening.
        Mode::Interactive if initial_source.is_line() => None,
        Mode::Interactive => Some(initial_source),
        Mode::Trace(_) | Mode::Rest => None,
        Mode::Command(ControlCommand::AdjustVolume { source, .. }) => Some(source),
        Mode::Command(_) => None,
    }
}

fn needs_additional_initial_state(mode: Mode, state: &ControlState) -> bool {
    match mode {
        Mode::Trace(_) | Mode::Rest => false,
        Mode::Interactive => {
            state.monitor.muted.is_none()
                || state.monitor.mono.is_none()
                || state.headphones1.trim.is_none()
                || state.headphones1.muted.is_none()
                || state.headphones2.trim.is_none()
                || state.headphones2.muted.is_none()
                || state.line34.muted.is_none()
                || state.line_channels.iter().any(|pair| pair.contains(&None))
        }
        Mode::Command(ControlCommand::AdjustVolume { source, .. }) => {
            state.output(source).trim.is_none()
        }
        Mode::Command(ControlCommand::ToggleMute(source)) => state.output(source).muted.is_none(),
        Mode::Command(ControlCommand::ToggleMono(source)) => {
            source.supports_mono() && state.output(source).mono.is_none()
        }
        Mode::Command(
            ControlCommand::SetMute { .. }
            | ControlCommand::SetMono { .. }
            | ControlCommand::AlignLine(_),
        ) => false,
    }
}

fn update_switch(state: &mut Option<bool>, value: u8) {
    match value {
        0 => *state = Some(false),
        1 => *state = Some(true),
        _ => {}
    }
}

fn apply_meter_frame(state: &mut ControlState, frame: MeterFrame) {
    state.monitor.meter = Some(frame.monitor);
    state.headphones1.meter = Some(frame.headphones1);
    state.headphones2.meter = Some(frame.headphones2);
}

fn apply_event(state: &mut ControlState, event: DeviceEvent) {
    match event {
        DeviceEvent::MonitorTrim(value) if value <= MAX_OUTPUT_TRIM => {
            state.monitor.trim = Some(value)
        }
        DeviceEvent::MonitorMono(value) => update_switch(&mut state.monitor.mono, value),
        DeviceEvent::MonitorMute(value) => update_switch(&mut state.monitor.muted, value),
        DeviceEvent::Headphones1Trim(value) if value <= MAX_OUTPUT_TRIM => {
            state.headphones1.trim = Some(value)
        }
        DeviceEvent::Headphones1Mute(value) => update_switch(&mut state.headphones1.muted, value),
        DeviceEvent::Headphones2Trim(value) if value <= MAX_OUTPUT_TRIM => {
            state.headphones2.trim = Some(value)
        }
        DeviceEvent::Headphones2Mute(value) => update_switch(&mut state.headphones2.muted, value),
        DeviceEvent::LineMute(source, value) => {
            update_switch(&mut state.output_mut(source).muted, value)
        }
        DeviceEvent::LineTrim(source, channel, value) => state.observe_line(source, channel, value),
        _ => {}
    }
}

async fn send_command<S>(
    socket: &mut S,
    state: &mut ControlState,
    command: ControlCommand,
) -> Result<Option<ControlAction>, Box<dyn Error>>
where
    S: Sink<Message> + Unpin,
    S::Error: Error + 'static,
{
    let action = command.apply(state)?;
    if let Some(action) = action {
        for frame in encode_action(action)? {
            log::debug!("CueMix: envoi {action:?} paramètre={:02x?}", &frame[..4]);
            socket.send(Message::Binary(frame.into())).await?;
        }
    }
    Ok(action)
}

async fn run_one_shot<S>(
    mut socket: tokio_tungstenite::WebSocketStream<S>,
    mut state: ControlState,
    command: ControlCommand,
    locale: locale::Locale,
) -> Result<(), Box<dyn Error>>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let source = command_source(command);
    let previous_trim = state.output(source).trim.unwrap_or_default();
    let Some(action) = send_command(&mut socket, &mut state, command).await? else {
        let trim = state.output(source).trim.unwrap_or_default();
        println!(
            "{}",
            locale.text("LIMIT").replace("{TRIM}", &trim.to_string())
        );
        return Ok(());
    };

    let ControlAction::SetVolume {
        source,
        trim: target,
    } = action
    else {
        let status = match action {
            ControlAction::SetMute { source, muted } => {
                format!(
                    "{} {} {}",
                    source.label(),
                    locale.text("MUTE_LABEL"),
                    locale.text(if muted { "OUI" } else { "NON" })
                )
            }
            ControlAction::SetMono { source, mono } => {
                format!(
                    "{} {} {}",
                    source.label(),
                    locale.text("MONO"),
                    locale.text(if mono { "OUI" } else { "NON" })
                )
            }
            ControlAction::SetVolume { .. } => unreachable!(),
        };
        println!("{}", locale.text("SENT").replace("{STATUS}", &status));
        return Ok(());
    };

    let status = format!(
        "{} {}: trim {previous_trim} → {target}/100",
        source.label(),
        locale.text("VOLUME_LABEL")
    );
    println!("{}", locale.text("SENT").replace("{STATUS}", &status));
    Ok(())
}

async fn show_splash(theme: Theme) -> Result<(), Box<dyn Error>> {
    let mut terminal = ratatui::init();
    let _restore_tui = RestoreTui;
    let colors = theme.palette();
    for frame_index in 0..15 {
        terminal.draw(|frame| {
            use ratatui::{
                layout::{Alignment, Constraint, Direction, Layout},
                style::{Modifier, Style},
                text::{Line, Span},
                widgets::{Block, Borders, Paragraph},
            };
            let area = frame.area();
            frame.render_widget(
                Block::default().style(Style::default().bg(colors.background)),
                area,
            );
            let [content] = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Length(7)])
                .vertical_margin(area.height.saturating_sub(7) / 2)
                .areas(area);
            let bars = [
                "▁ ▂ ▄ ▆ ▄ ▂ ▁",
                "▂ ▄ ▆ ▇ ▆ ▄ ▂",
                "▄ ▆ ▇ ▅ ▇ ▆ ▄",
                "▆ ▇ ▅ ▂ ▅ ▇ ▆",
            ];
            let wave = bars[frame_index % bars.len()];
            let lines = vec![
                Line::from(Span::styled(wave, Style::default().fg(colors.accent))),
                Line::from(Span::styled(
                    "MOTU Remote",
                    Style::default()
                        .fg(colors.text)
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from(Span::styled(
                    format!("v{}", env!("CARGO_PKG_VERSION")),
                    Style::default().fg(colors.muted_text),
                )),
            ];
            frame.render_widget(
                Paragraph::new(lines)
                    .alignment(Alignment::Center)
                    .block(Block::default().borders(Borders::NONE)),
                content,
            );
        })?;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    Ok(())
}

async fn run_interactive<S>(
    socket: tokio_tungstenite::WebSocketStream<S>,
    mut state: ControlState,
    initial_source: OutputSource,
    initial_theme: Theme,
) -> Result<(), Box<dyn Error>>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let mut terminal = ratatui::init();
    let _restore_tui = RestoreTui;
    let mut events = EventStream::new();
    let (mut sink, mut stream) = socket.split();
    let mut hold_ticker = interval(HOLD_TICKER_INTERVAL);
    hold_ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);
    hold_ticker.tick().await;
    let mut enabled_sources = locale::Locale::load_enabled_outputs();
    let mut selected_source = if enabled_sources[initial_source.index()] {
        initial_source
    } else {
        first_enabled_source(enabled_sources)
    };
    let mut picker_open = false;
    let mut picker_source = selected_source;
    let mut picker_enabled = enabled_sources;
    let mut selected_theme = initial_theme;
    let mut theme_picker_open = false;
    let mut theme_choice = selected_theme;
    let mut held_arrow: Option<HeldArrow> = None;
    let mut notice: Option<(String, Instant)> = None;
    let mut panel_transition_until: Option<Instant> = None;
    ui::set_panel_transition(false);
    draw_tui(
        &mut terminal,
        &state,
        selected_source,
        None,
        None,
        selected_theme,
        None,
    )?;

    loop {
        tokio::select! {
            event = events.next() => {
                match event {
                    Some(Ok(TerminalEvent::Key(key))) => {
                        let now = Instant::now();
                        match key.kind {
                            KeyEventKind::Release => {
                                let released_arrow = arrow_direction(key.code);
                                if held_arrow.is_some_and(|held| Some(held.direction) == released_arrow) {
                                    held_arrow = None;
                                }
                            }
                            KeyEventKind::Press | KeyEventKind::Repeat => {
                                let plain_arrow = arrow_direction(key.code)
                                    .filter(|_| key.modifiers == KeyModifiers::NONE && !picker_open && !theme_picker_open);
                                if let Some(direction) = plain_arrow {
                                    let is_repeat = held_arrow.is_some_and(|held| {
                                        held.source == selected_source
                                            && held.direction == direction
                                            && (key.kind == KeyEventKind::Repeat
                                                || if held.saw_repeat {
                                                    now.saturating_duration_since(held.last_event_at)
                                                        <= KEY_REPEAT_TIMEOUT
                                                } else {
                                                    now.saturating_duration_since(held.started_at)
                                                        <= INITIAL_REPEAT_DELAY
                                                })
                                    });
                                    if is_repeat {
                                        if let Some(held) = held_arrow.as_mut() {
                                            held.observe_repeat(now);
                                        }
                                    } else {
                                        let command = ControlCommand::AdjustVolume {
                                            source: selected_source,
                                            direction,
                                            step: 1,
                                        };
                                        if let Some(message) = command_notice(&state, command, Locale::current()) {
                                            held_arrow = None;
                                            notice = Some((message, now + Duration::from_secs(2)));
                                        } else {
                                            notice = None;
                                            held_arrow = Some(HeldArrow::new(selected_source, direction, now));
                                            send_command(&mut sink, &mut state, command).await?;
                                        }
                                        draw_tui(
                                            &mut terminal,
                                            &state,
                                            selected_source,
                                            notice.as_ref().map(|(message, _)| message.as_str()),
                                            Some((picker_open, picker_source, picker_enabled)),
                                            selected_theme,
                                            theme_picker_open.then_some(theme_choice),
                                        )?;
                                    }
                                } else if key.kind == KeyEventKind::Press {
                                    held_arrow = None;
                                    if theme_picker_open {
                                        match key.code {
                                            KeyCode::Esc => theme_picker_open = false,
                                            KeyCode::Up | KeyCode::Left => theme_choice = theme_choice.next(false),
                                            KeyCode::Down | KeyCode::Right => theme_choice = theme_choice.next(true),
                                            KeyCode::Enter => {
                                                theme_picker_open = false;
                                                selected_theme = theme_choice;
                                                notice = Locale::save_theme(selected_theme).err().map(|error| (
                                                    Locale::current().text("SAVE_THEME_ERROR").replace("{ERROR}", &error.to_string()),
                                                    now + Duration::from_secs(2),
                                                ));
                                            }
                                            _ => {}
                                        }
                                        draw_tui(
                                            &mut terminal,
                                            &state,
                                            selected_source,
                                            notice.as_ref().map(|(message, _)| message.as_str()),
                                            Some((picker_open, picker_source, picker_enabled)),
                                            selected_theme,
                                            theme_picker_open.then_some(theme_choice),
                                        )?;
                                        continue;
                                    }
                                    if picker_open {
                                        match key.code {
                                            KeyCode::Esc => {
                                                picker_open = false;
                                                picker_enabled = enabled_sources;
                                            }
                                            KeyCode::Char(' ') => {
                                                let index = picker_source.index();
                                                if !picker_enabled[index] || picker_enabled.iter().filter(|enabled| **enabled).count() > 1 {
                                                    picker_enabled[index] = !picker_enabled[index];
                                                }
                                            }
                                            KeyCode::Up | KeyCode::Left => picker_source = picker_source.previous(),
                                            KeyCode::Down | KeyCode::Right => picker_source = picker_source.next(),
                                            KeyCode::Enter => {
                                                picker_open = false;
                                                if let Err(error) = locale::Locale::save_enabled_outputs(picker_enabled) {
                                                    notice = Some((Locale::current().text("SAVE_PANEL_ERROR").replace("{ERROR}", &error.to_string()), now + Duration::from_secs(2)));
                                                    picker_enabled = enabled_sources;
                                                } else {
                                                    let chosen = if picker_enabled[picker_source.index()] {
                                                        picker_source
                                                    } else {
                                                        first_enabled_source(picker_enabled)
                                                    };
                                                    if chosen != selected_source {
                                                        panel_transition_until = Some(now + Duration::from_millis(350));
                                                    }
                                                    selected_source = chosen;
                                                    enabled_sources = picker_enabled;
                                                    notice = save_last_selected_source(selected_source).err().map(|error| (Locale::current().text("SAVE_PANEL_ERROR").replace("{ERROR}", &error.to_string()), now + Duration::from_secs(2)));
                                                }
                                            }
                                            _ => {}
                                        }
                                        draw_tui(
                                            &mut terminal,
                                            &state,
                                            selected_source,
                                            notice.as_ref().map(|(message, _)| message.as_str()),
                                            Some((picker_open, picker_source, picker_enabled)),
                                            selected_theme,
                                            None,
                                        )?;
                                        continue;
                                    }
                                    if key.code == KeyCode::Char(' ') {
                                        picker_open = true;
                                        picker_source = selected_source;
                                        picker_enabled = enabled_sources;
                                        draw_tui(
                                            &mut terminal,
                                            &state,
                                            selected_source,
                                            None,
                                            Some((true, picker_source, picker_enabled)),
                                            selected_theme,
                                            None,
                                        )?;
                                        continue;
                                    }
                                    match decode_key(key.code, key.modifiers, selected_source) {
                                        Some(KeyInput::Quit) => break,
                                        Some(KeyInput::OpenThemePicker) => {
                                            theme_picker_open = true;
                                            theme_choice = selected_theme;
                                            notice = None;
                                            draw_tui(
                                                &mut terminal,
                                                &state,
                                                selected_source,
                                                None,
                                                Some((picker_open, picker_source, picker_enabled)),
                                                selected_theme,
                                                Some(theme_choice),
                                            )?;
                                        }
                                        Some(KeyInput::MeterCeiling(delta)) => {
                                            ui::adjust_meter_ceiling(delta);
                                            draw_tui(
                                                &mut terminal,
                                                &state,
                                                selected_source,
                                                notice.as_ref().map(|(message, _)| message.as_str()),
                                                Some((picker_open, picker_source, picker_enabled)),
                                                selected_theme,
                                                None,
                                            )?;
                                        }
                                        Some(KeyInput::SelectSource(source)) => {
                                            let forward = source == selected_source.next();
                                            let next_source = next_enabled_source(selected_source, forward, enabled_sources);
                                            if next_source != selected_source {
                                                panel_transition_until = Some(now + Duration::from_millis(350));
                                            }
                                            selected_source = next_source;
                                            notice = match save_last_selected_source(selected_source) {
                                                Ok(()) => None,
                                                Err(error) => Some((
                                                    Locale::current().text("SAVE_PANEL_ERROR").replace("{ERROR}", &error.to_string()),
                                                    now + Duration::from_secs(2),
                                                )),
                                            };
                                            draw_tui(
                                                &mut terminal,
                                                &state,
                                                selected_source,
                                                notice.as_ref().map(|(message, _)| message.as_str()),
                                                Some((picker_open, picker_source, picker_enabled)),
                                                selected_theme,
                                                None,
                                            )?;
                                        }
                                        Some(KeyInput::Command(command)) => {
                                            if let Some(message) = command_notice(&state, command, Locale::current()) {
                                                notice = Some((message, now + Duration::from_secs(2)));
                                            } else {
                                                notice = None;
                                                send_command(&mut sink, &mut state, command).await?;
                                            }
                                            draw_tui(
                                                &mut terminal,
                                                &state,
                                                selected_source,
                                                notice.as_ref().map(|(message, _)| message.as_str()),
                                                Some((picker_open, picker_source, picker_enabled)),
                                                selected_theme,
                                                None,
                                            )?;
                                        }
                                        None => {}
                                    }
                                }
                            }
                        }
                    }
                    Some(Ok(TerminalEvent::Resize(_, _))) => {
                        draw_tui(
                            &mut terminal,
                            &state,
                            selected_source,
                            notice.as_ref().map(|(message, _)| message.as_str()),
                            Some((picker_open, picker_source, picker_enabled)),
                            selected_theme,
                            theme_picker_open.then_some(theme_choice),
                        )?;
                    }
                    Some(Ok(_)) => {}
                    Some(Err(error)) => return Err(Box::new(error)),
                    None => break,
                }
            }
            message = stream.next() => {
                match message {
                    Some(Ok(Message::Binary(data))) => {
                        if let Some(frame) = decode_meter_frame(&data) {
                            apply_meter_frame(&mut state, frame);
                        }
                        if let Some(event) = decode_event(&data) {
                            apply_event(&mut state, event);
                        }
                        draw_tui(
                            &mut terminal,
                            &state,
                            selected_source,
                            notice.as_ref().map(|(message, _)| message.as_str()),
                            Some((picker_open, picker_source, picker_enabled)),
                            selected_theme,
                            theme_picker_open.then_some(theme_choice),
                        )?;
                    }
                    Some(Ok(Message::Ping(data))) => sink.send(Message::Pong(data)).await?,
                    Some(Ok(Message::Close(frame))) => {
                        eprintln!("{}", Locale::current().text("CONNECTION_CLOSED").replace("{FRAME:?}", &format!("{frame:?}")));
                        break;
                    }
                    Some(Ok(_)) => {}
                    Some(Err(error)) => return Err(Box::new(error)),
                    None => break,
                }
            }
            _ = hold_ticker.tick() => {
                let now = Instant::now();
                let mut redraw = false;
                if notice.as_ref().is_some_and(|(_, expires_at)| now >= *expires_at) {
                    notice = None;
                    redraw = true;
                }
                if let Some(until) = panel_transition_until {
                    if now < until {
                        ui::set_panel_transition((until.duration_since(now).as_millis() / 70) % 2 == 0);
                        redraw = true;
                    } else {
                        panel_transition_until = None;
                        ui::set_panel_transition(false);
                        redraw = true;
                    }
                }
                if held_arrow.is_some_and(|held| !held.is_active(now)) {
                    held_arrow = None;
                }
                let repeat_command = held_arrow.as_mut().and_then(|held| {
                    if held.saw_repeat && now >= held.next_tick_at {
                        let held_for = now.saturating_duration_since(held.started_at);
                        let step = hold_step(held_for);
                        held.next_tick_at = now + HOLD_REPEAT_INTERVAL;
                        Some(ControlCommand::AdjustVolume {
                            source: held.source,
                            direction: held.direction,
                            step,
                        })
                    } else {
                        None
                    }
                });
                if let Some(command) = repeat_command {
                    if let Some(message) = command_notice(&state, command, Locale::current()) {
                        held_arrow = None;
                        notice = Some((message, now + Duration::from_secs(2)));
                    } else {
                        send_command(&mut sink, &mut state, command).await?;
                    }
                    redraw = true;
                }
                if redraw {
                    draw_tui(
                        &mut terminal,
                        &state,
                        selected_source,
                        notice.as_ref().map(|(message, _)| message.as_str()),
                        Some((picker_open, picker_source, picker_enabled)),
                        selected_theme,
                        theme_picker_open.then_some(theme_choice),
                    )?;
                }
            }
        }
    }

    let _ = sink.close().await;
    Ok(())
}

fn load_interactive_theme() -> Theme {
    if let Some(theme) = Locale::load_theme() {
        let _ = remove_legacy_theme();
        return theme;
    }
    let Some(theme) = load_legacy_theme() else {
        return Theme::default();
    };
    let home = env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .filter(|home| !home.is_empty())
        .map(std::path::PathBuf::from);
    if Locale::config_path(home.as_deref()).is_some() && Locale::save_theme(theme).is_ok() {
        let _ = remove_legacy_theme();
    }
    theme
}

fn first_enabled_source(enabled: [bool; OutputSource::ALL.len()]) -> OutputSource {
    OutputSource::ALL
        .into_iter()
        .find(|source| enabled[source.index()])
        .unwrap_or(OutputSource::Monitor)
}

fn next_enabled_source(
    current: OutputSource,
    forward: bool,
    enabled: [bool; OutputSource::ALL.len()],
) -> OutputSource {
    let mut candidate = current;
    for _ in 0..enabled.len() {
        candidate = if forward {
            candidate.next()
        } else {
            candidate.previous()
        };
        if enabled[candidate.index()] {
            return candidate;
        }
    }
    current
}

fn command_source(command: ControlCommand) -> OutputSource {
    match command {
        ControlCommand::AlignLine(source)
        | ControlCommand::AdjustVolume { source, .. }
        | ControlCommand::SetMute { source, .. }
        | ControlCommand::SetMono { source, .. }
        | ControlCommand::ToggleMute(source)
        | ControlCommand::ToggleMono(source) => source,
    }
}

fn alignment_hint(state: &ControlState, source: OutputSource, locale: Locale) -> Option<String> {
    if !source.is_line() {
        return None;
    }
    let [Some(left), Some(right)] = state.line_channels(source) else {
        return None;
    };
    if left == right {
        return None;
    }
    let db = |trim| format_db(-i16::from(trim));
    Some(
        locale
            .text("ALIGN_LINE")
            .replace(
                "{PAIR}",
                source
                    .label()
                    .trim_start_matches("MAIN OUT ")
                    .trim_start_matches("LINE OUT "),
            )
            .replace("{L}", &db(left))
            .replace("{R}", &db(right))
            .replace("{DB}", &db(left.max(right))),
    )
}

fn command_notice(state: &ControlState, command: ControlCommand, locale: Locale) -> Option<String> {
    let (key, source) = match command {
        ControlCommand::AdjustVolume { source, .. } if !source.has_volume_mapping() => {
            ("VOLUME_UNAVAILABLE", source)
        }
        ControlCommand::AdjustVolume { source, .. } if state.output(source).trim.is_none() => {
            return alignment_hint(state, source, locale).or_else(|| {
                Some(
                    locale
                        .text("UNKNOWN_VOLUME")
                        .replace("{SOURCE}", source.label()),
                )
            });
        }
        ControlCommand::AlignLine(source) if state.line_channels(source).contains(&None) => {
            ("UNKNOWN_VOLUME", source)
        }
        ControlCommand::ToggleMute(source) if state.output(source).muted.is_none() => {
            ("UNKNOWN_MUTE", source)
        }
        ControlCommand::ToggleMono(source) if !source.supports_mono() => {
            ("MONO_UNAVAILABLE", source)
        }
        ControlCommand::ToggleMono(source) if state.output(source).mono.is_none() => {
            ("UNKNOWN_MONO", source)
        }
        _ => return None,
    };
    Some(locale.text(key).replace("{SOURCE}", source.label()))
}

fn draw_tui(
    terminal: &mut ratatui::DefaultTerminal,
    state: &ControlState,
    source: OutputSource,
    notice: Option<&str>,
    picker: Option<(bool, OutputSource, [bool; OutputSource::ALL.len()])>,
    theme: Theme,
    theme_preview: Option<Theme>,
) -> Result<(), Box<dyn Error>> {
    let theme = theme_preview.unwrap_or(theme);
    let output = state.output(source);
    let locale = Locale::current();
    let hint = alignment_hint(state, source, locale);
    terminal.draw(|frame| {
        ui::draw(
            frame,
            source,
            output,
            hint.as_deref().or(notice),
            locale,
            theme,
        );
        if let Some((true, highlighted, enabled)) = picker {
            ui::draw_source_picker(frame, highlighted, enabled, Locale::current(), theme);
        }
        if theme_preview.is_some() {
            ui::draw_theme_picker(frame, theme, Locale::current());
        }
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::command::OutputState;

    use super::*;

    #[test]
    fn mapped_line_mutes_follow_cuemix_and_keyboard() {
        for (source, id) in [
            (OutputSource::Line12, 0),
            (OutputSource::Line34, 2),
            (OutputSource::Line56, 4),
            (OutputSource::Line78, 6),
            (OutputSource::Line910, 8),
        ] {
            let mut state = ControlState::default();
            let Some(KeyInput::Command(toggle)) =
                decode_key(KeyCode::Char('m'), KeyModifiers::NONE, source)
            else {
                panic!()
            };
            assert!(command_notice(&state, toggle, Locale::En).is_some());
            for value in [1, 0, 1, 0] {
                apply_event(&mut state, decode_event(&[4, 4, 0, id, value]).unwrap());
                assert_eq!(state.output(source).muted, Some(value == 1));
            }
            assert_eq!(
                toggle.apply(&mut state).unwrap(),
                Some(ControlAction::SetMute {
                    source,
                    muted: true
                })
            );
        }
    }

    #[test]
    fn unequal_line_trims_are_not_missing_cuemix_events() {
        let mut state = ControlState::default();
        let command = ControlCommand::AdjustVolume {
            source: OutputSource::Line34,
            direction: Direction::Quieter,
            step: 1,
        };
        let notice = |state: &ControlState| command_notice(state, command, Locale::En);
        for frame in [[0x13, 0x88, 0, 1, 22], [0x13, 0x88, 0, 3, 14]] {
            apply_event(&mut state, decode_event(&frame).unwrap());
        }
        assert_eq!(
            state.line_channels(OutputSource::Line34),
            [Some(22), Some(14)]
        );
        assert_eq!(
            notice(&state).as_deref(),
            Some("3-4: -22 / -14 dB | [A] align at -22 dB")
        );
        let source = OutputSource::Line34;
        let Some(KeyInput::Command(align)) =
            decode_key(KeyCode::Char('a'), KeyModifiers::NONE, source)
        else {
            panic!()
        };
        assert_eq!(
            align.apply(&mut state).unwrap(),
            Some(ControlAction::SetVolume { source, trim: 22 })
        );
        assert_eq!(state.line_channels(source), [Some(22); 2]);
        assert_eq!(notice(&state), None);
        assert_eq!(align.apply(&mut state).unwrap(), None);
        assert_eq!(
            decode_key(
                KeyCode::Char('a'),
                KeyModifiers::NONE,
                OutputSource::Monitor
            ),
            None
        );
        assert!(command_notice(&ControlState::default(), align, Locale::En).is_some());
        assert_eq!(
            alignment_hint(&ControlState::default(), source, Locale::En),
            None
        );
        assert_eq!(alignment_hint(&state, source, Locale::En), None);
    }

    #[test]
    fn output_navigation_skips_sources_disabled_in_the_picker() {
        let enabled = [true, false, true, false, false, false, false, false];
        assert_eq!(
            next_enabled_source(OutputSource::Monitor, true, enabled),
            OutputSource::Headphones2
        );
        assert_eq!(
            next_enabled_source(OutputSource::Monitor, false, enabled),
            OutputSource::Headphones2
        );
        assert_eq!(
            next_enabled_source(OutputSource::Headphones2, true, enabled),
            OutputSource::Monitor
        );
        assert_eq!(
            first_enabled_source([false, false, true, false, false, false, false, false]),
            OutputSource::Headphones2
        );
        assert_eq!(
            next_enabled_source(
                OutputSource::Headphones2,
                true,
                [false, false, true, false, false, false, false, false]
            ),
            OutputSource::Headphones2
        );
    }

    #[test]
    fn raw_binary_frames_are_rendered_as_hex_for_trace_mode() {
        assert_eq!(
            format_binary_frame(&[0x04, 0x04, 0, 0x0a, 1]),
            "04 04 00 0a 01"
        );
    }

    #[test]
    fn theme_picker_shortcut_accepts_t_and_uppercase_t() {
        assert_eq!(
            decode_key(
                KeyCode::Char('t'),
                KeyModifiers::NONE,
                OutputSource::Monitor
            ),
            Some(KeyInput::OpenThemePicker)
        );
        assert_eq!(
            decode_key(
                KeyCode::Char('T'),
                KeyModifiers::SHIFT,
                OutputSource::Monitor
            ),
            Some(KeyInput::OpenThemePicker)
        );
    }

    #[test]
    fn trace_format_defaults_to_raw_and_accepts_explicit_modes() {
        assert_eq!(trace_format_option(None), None);
        assert_eq!(trace_format_option(Some("--raw")), Some(TraceFormat::Raw));
        assert_eq!(
            trace_format_option(Some("--events")),
            Some(TraceFormat::Events)
        );
        assert_eq!(trace_format_option(Some("--unknown")), None);
    }

    #[test]
    fn event_trace_labels_known_ids_keeps_unknown_ids_and_skips_other_frames() {
        assert_eq!(
            format_parameter_event(&[0x04, 0x04, 0, 0x0a, 1], locale::Locale::Fr).as_deref(),
            Some("ÉVÉNEMENT MUET PHONES #1 [0404000a] = 0x01")
        );
        assert_eq!(
            format_parameter_event(&[0x04, 0x04, 0, 0x0c, 1], locale::Locale::Fr).as_deref(),
            Some("ÉVÉNEMENT MUET PHONES #2 [0404000c] = 0x01")
        );
        assert_eq!(
            format_parameter_event(&[0x13, 0x88, 0, 0x0d, 25], locale::Locale::Fr).as_deref(),
            Some("ÉVÉNEMENT VOLUME POSSIBLE PHONES #2 [1388000d] = 0x19")
        );
        assert_eq!(
            format_parameter_event(&[0x13, 0x88, 0, 1, 0x16], locale::Locale::Fr).as_deref(),
            Some("ÉVÉNEMENT VOLUME LINE OUT 3 [13880001] = 0x16")
        );
        assert_eq!(
            format_parameter_event(&[0x13, 0x88, 0, 3, 0x0e], locale::Locale::Fr).as_deref(),
            Some("ÉVÉNEMENT VOLUME LINE OUT 4 [13880003] = 0x0e")
        );
        assert_eq!(
            format_parameter_event(&[0xaa, 0xbb, 0xcc, 0xdd, 7], locale::Locale::Fr).as_deref(),
            Some("ÉVÉNEMENT PARAMÈTRE INCONNU [aabbccdd] = 0x07")
        );
        assert_eq!(
            format_parameter_event(&[0x04, 0x04, 0, 0x0a], locale::Locale::Fr),
            None
        );
        assert_eq!(format_parameter_event(&[0; 132], locale::Locale::Fr), None);
    }

    #[test]
    fn held_arrow_expires_after_keyboard_repeat_stops() {
        let started_at = Instant::now();
        let mut held = HeldArrow::new(OutputSource::Monitor, Direction::Louder, started_at);
        assert!(held.is_active(started_at + INITIAL_REPEAT_DELAY));
        assert!(!held.is_active(started_at + INITIAL_REPEAT_DELAY + Duration::from_millis(1)));

        held.observe_repeat(started_at + Duration::from_millis(300));
        assert!(held.is_active(started_at + Duration::from_millis(500)));
        assert!(!held.is_active(started_at + Duration::from_millis(600)));
    }

    #[test]
    fn initial_state_waits_only_for_the_mode_required_output_data() {
        let empty = ControlState::default();
        let trace_mode = Mode::Trace(TraceFormat::Raw);
        assert_eq!(
            required_initial_volume(trace_mode, OutputSource::Monitor),
            None
        );
        assert!(!needs_additional_initial_state(trace_mode, &empty));
        assert_eq!(
            required_initial_volume(Mode::Interactive, OutputSource::Headphones2),
            Some(OutputSource::Headphones2)
        );
        assert_eq!(
            required_initial_volume(
                Mode::Command(ControlCommand::AdjustVolume {
                    source: OutputSource::Headphones1,
                    direction: Direction::Louder,
                    step: 1,
                }),
                OutputSource::Monitor
            ),
            Some(OutputSource::Headphones1)
        );
        assert_eq!(
            required_initial_volume(
                Mode::Command(ControlCommand::SetMute {
                    source: OutputSource::Monitor,
                    muted: true,
                }),
                OutputSource::Monitor
            ),
            None
        );
        assert!(!needs_additional_initial_state(
            Mode::Command(ControlCommand::SetMute {
                source: OutputSource::Monitor,
                muted: true,
            }),
            &empty
        ));
        assert!(needs_additional_initial_state(
            Mode::Command(ControlCommand::ToggleMono(OutputSource::Monitor)),
            &empty
        ));
        assert!(needs_additional_initial_state(Mode::Interactive, &empty));
        assert_eq!(
            required_initial_volume(Mode::Interactive, OutputSource::Line34),
            None
        );
        let known_without_headphones2_mute = ControlState {
            line_channels: [[Some(22), Some(14)]; 5],
            line34: OutputState {
                muted: Some(false),
                ..OutputState::default()
            },
            monitor: OutputState {
                muted: Some(false),
                mono: Some(false),
                ..OutputState::default()
            },
            headphones1: OutputState {
                trim: Some(40),
                muted: Some(false),
                ..OutputState::default()
            },
            headphones2: OutputState {
                trim: Some(35),
                ..OutputState::default()
            },
            ..ControlState::default()
        };
        let mut fully_known = known_without_headphones2_mute;
        fully_known.headphones2.muted = Some(false);
        assert!(needs_additional_initial_state(
            Mode::Interactive,
            &known_without_headphones2_mute
        ));
        assert!(!needs_additional_initial_state(
            Mode::Interactive,
            &fully_known
        ));
        assert!(needs_additional_initial_state(
            Mode::Command(ControlCommand::ToggleMute(OutputSource::Headphones1)),
            &empty
        ));
    }

    #[test]
    fn meter_frames_update_each_output_independently() {
        let mut state = ControlState::default();
        apply_meter_frame(
            &mut state,
            MeterFrame {
                monitor: [80, 81],
                headphones1: [90, 91],
                headphones2: [92, 93],
            },
        );
        assert_eq!(state.monitor.meter, Some([80, 81]));
        assert_eq!(state.headphones1.meter, Some([90, 91]));
        assert_eq!(state.headphones2.meter, Some([92, 93]));
    }

    #[test]
    fn events_update_only_the_matching_output_state() {
        let mut state = ControlState::default();
        apply_event(&mut state, DeviceEvent::MonitorTrim(57));
        apply_event(&mut state, DeviceEvent::MonitorMute(1));
        apply_event(&mut state, DeviceEvent::Headphones1Trim(31));
        apply_event(&mut state, DeviceEvent::Headphones1Mute(1));
        apply_event(&mut state, DeviceEvent::Headphones2Trim(22));
        apply_event(&mut state, DeviceEvent::Headphones2Mute(0));
        assert_eq!(state.monitor.trim, Some(57));
        assert_eq!(state.monitor.muted, Some(true));
        assert_eq!(state.headphones1.trim, Some(31));
        assert_eq!(state.headphones1.muted, Some(true));
        assert_eq!(state.headphones2.trim, Some(22));
        assert_eq!(state.headphones2.muted, Some(false));
    }

    #[test]
    fn hold_step_accelerates_at_the_requested_time_boundaries() {
        assert_eq!(HOLD_REPEAT_INTERVAL, Duration::from_millis(250));
        assert_eq!(hold_step(Duration::from_millis(999)), 1);
        assert_eq!(hold_step(Duration::from_secs(1)), 2);
        assert_eq!(hold_step(Duration::from_millis(2_999)), 2);
        assert_eq!(hold_step(Duration::from_secs(3)), 3);
        assert_eq!(hold_step(Duration::from_millis(4_999)), 3);
        assert_eq!(hold_step(Duration::from_secs(5)), 5);
    }

    #[test]
    fn key_mapping_produces_shared_commands() {
        assert!(matches!(
            decode_key(KeyCode::Up, KeyModifiers::SHIFT, OutputSource::Monitor),
            Some(KeyInput::Command(ControlCommand::AdjustVolume {
                source: OutputSource::Monitor,
                direction: Direction::Louder,
                step: 3,
            }))
        ));
        assert!(matches!(
            decode_key(KeyCode::Down, KeyModifiers::NONE, OutputSource::Headphones1),
            Some(KeyInput::Command(ControlCommand::AdjustVolume {
                source: OutputSource::Headphones1,
                direction: Direction::Quieter,
                step: 1,
            }))
        ));
        assert!(matches!(
            decode_key(
                KeyCode::Char('m'),
                KeyModifiers::NONE,
                OutputSource::Headphones1
            ),
            Some(KeyInput::Command(ControlCommand::ToggleMute(
                OutputSource::Headphones1
            )))
        ));
        assert_eq!(
            decode_key(KeyCode::Right, KeyModifiers::NONE, OutputSource::Monitor),
            Some(KeyInput::SelectSource(OutputSource::Headphones1))
        );
        assert_eq!(
            decode_key(
                KeyCode::Right,
                KeyModifiers::NONE,
                OutputSource::Headphones1
            ),
            Some(KeyInput::SelectSource(OutputSource::Headphones2))
        );
        assert_eq!(
            decode_key(KeyCode::Left, KeyModifiers::NONE, OutputSource::Headphones2),
            Some(KeyInput::SelectSource(OutputSource::Headphones1))
        );
        assert_eq!(
            decode_key(KeyCode::Left, KeyModifiers::NONE, OutputSource::Headphones1),
            Some(KeyInput::SelectSource(OutputSource::Monitor))
        );
        assert_eq!(
            decode_key(KeyCode::Left, KeyModifiers::NONE, OutputSource::Monitor),
            Some(KeyInput::SelectSource(OutputSource::Line910))
        );
        assert_eq!(
            decode_key(
                KeyCode::Right,
                KeyModifiers::NONE,
                OutputSource::Headphones2
            ),
            Some(KeyInput::SelectSource(OutputSource::Line12))
        );
        assert_eq!(
            decode_key(KeyCode::Right, KeyModifiers::NONE, OutputSource::Line910),
            Some(KeyInput::SelectSource(OutputSource::Monitor))
        );
    }
}
