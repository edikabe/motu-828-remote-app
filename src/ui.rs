use std::{
    f64::consts::PI,
    sync::atomic::{AtomicBool, AtomicI8, Ordering},
};

static PANEL_TRANSITION: AtomicBool = AtomicBool::new(false);

const METER_FLOOR_DB: i16 = -60;
static METER_CEILING_DB: AtomicI8 = AtomicI8::new(0);

/// Moves the level at which the VU is full, between 0 and −40 dB. Kept for the session only.
pub fn adjust_meter_ceiling(delta: i8) {
    let next = shifted_ceiling(METER_CEILING_DB.load(Ordering::Relaxed), delta);
    METER_CEILING_DB.store(next, Ordering::Relaxed);
}

fn shifted_ceiling(current: i8, delta: i8) -> i8 {
    current.saturating_add(delta).clamp(-40, 0)
}

fn meter_ceiling() -> i16 {
    i16::from(METER_CEILING_DB.load(Ordering::Relaxed))
}

pub fn set_panel_transition(active: bool) {
    PANEL_TRANSITION.store(active, Ordering::Relaxed);
}

use crate::{
    command::{OutputSource, OutputState},
    locale::Locale,
    theme::{Palette, THEMES, Theme},
};
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction as LayoutDirection, Layout, Rect},
    style::{Color, Modifier, Style},
    symbols::Marker,
    text::{Line, Span},
    widgets::{
        Block, BorderType, Borders, Paragraph,
        canvas::{Canvas, Line as CanvasLine},
    },
};

#[derive(Clone, Copy)]
enum SwitchKind {
    Mute,
    Mono,
}

#[derive(Clone, Copy)]
enum SwitchValue {
    On,
    Off,
    Unknown,
    Unavailable,
}

fn tr(locale: Locale, key: &'static str) -> &'static str {
    locale.text(key)
}

pub fn draw(
    frame: &mut Frame<'_>,
    source: OutputSource,
    state: &OutputState,
    notice: Option<&str>,
    locale: Locale,
    theme: Theme,
) {
    let colors = theme.palette();
    let area = frame.area();
    frame.render_widget(
        Block::default().style(Style::default().bg(colors.background)),
        area,
    );

    if area.width < 34 || area.height < 16 {
        draw_too_small(frame, area, source, state, notice, locale, colors);
        return;
    }

    let wide = area.width >= 78 && area.height >= 18;
    let multiline_legend = notice.is_none() && area.width < 43;
    let footer_height = if notice.is_some() {
        3
    } else {
        (command_legend(area.width.min(100), source, locale).len() as u16 + 2)
            .min(area.height.saturating_sub(6))
    };
    let max_height = if wide {
        18
    } else if multiline_legend {
        22
    } else {
        21
    };
    let app_width = area.width.min(100);
    let app_height = area.height.min(max_height);
    let app_area = Rect::new(
        area.x + area.width.saturating_sub(app_width) / 2,
        area.y + area.height.saturating_sub(app_height) / 2,
        app_width,
        app_height,
    );

    let [header, body, footer] = Layout::default()
        .direction(LayoutDirection::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(1),
            Constraint::Length(footer_height),
        ])
        .areas(app_area);

    draw_header(
        frame,
        header,
        source,
        state.trim.map(|trim| -i16::from(trim)),
        colors,
        PANEL_TRANSITION.load(Ordering::Relaxed),
    );
    if !source.has_mute_mapping() && !source.supports_mono() {
        draw_front_display(frame, body, source, state.trim, state.meter, locale, colors);
    } else if wide {
        draw_wide_body(frame, body, source, state, locale, colors);
    } else {
        draw_narrow_body(frame, body, source, state, locale, colors);
    }
    draw_footer(frame, footer, source, notice, locale, colors);
}

pub fn draw_source_picker(
    frame: &mut Frame<'_>,
    selected: OutputSource,
    enabled: [bool; OutputSource::ALL.len()],
    locale: Locale,
    theme: Theme,
) {
    use ratatui::widgets::Clear;
    let colors = theme.palette();
    let area = frame.area();
    let width = 48.min(area.width);
    let height = (OutputSource::ALL.len() as u16 + 2).min(area.height);
    let scroll = (selected.index() as u16 + 3).saturating_sub(height);
    let popup = Rect::new(
        area.x + area.width.saturating_sub(width) / 2,
        area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    );
    frame.render_widget(Clear, popup);
    let items = OutputSource::ALL
        .into_iter()
        .enumerate()
        .map(|(index, source)| {
            let marker = if source == selected { "▶ " } else { "  " };
            let checkbox = if enabled[index] { "[x]" } else { "[ ]" };
            Line::from(Span::styled(
                format!("{marker}{checkbox} {}", source.label()),
                if source == selected {
                    Style::default()
                        .fg(colors.accent)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(colors.text)
                },
            ))
        })
        .collect::<Vec<_>>();
    frame.render_widget(
        Paragraph::new(items)
            .scroll((scroll, 0))
            .block(panel_block(tr(locale, "PICKER_HELP"), colors)),
        popup,
    );
}

pub fn draw_theme_picker(frame: &mut Frame<'_>, selected: Theme, locale: Locale) {
    use ratatui::widgets::Clear;
    let colors = selected.palette();
    let area = frame.area();
    let width = 52.min(area.width);
    let height = 9.min(area.height);
    let popup = Rect::new(
        area.x + area.width.saturating_sub(width) / 2,
        area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    );
    frame.render_widget(Clear, popup);
    let mut items = THEMES
        .into_iter()
        .map(|theme| {
            let marker = if theme == selected { "▶ " } else { "  " };
            let swatch = "██";
            Line::from(vec![
                Span::styled(
                    marker,
                    Style::default().fg(if theme == selected {
                        colors.accent
                    } else {
                        colors.muted_text
                    }),
                ),
                Span::styled(swatch, Style::default().fg(theme.palette().accent)),
                Span::raw("  "),
                Span::styled(
                    theme.name(),
                    Style::default()
                        .fg(if theme == selected {
                            colors.text
                        } else {
                            colors.muted_text
                        })
                        .add_modifier(if theme == selected {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                ),
            ])
        })
        .collect::<Vec<_>>();
    items.push(Line::from(Span::styled(
        tr(locale, "THEME_HELP"),
        Style::default().fg(colors.muted_text),
    )));
    frame.render_widget(
        Paragraph::new(items).block(panel_block(tr(locale, "THEME_TITLE"), colors)),
        popup,
    );
}

fn format_db_label(db: Option<i16>) -> String {
    db.map_or_else(
        || "— dB".to_owned(),
        |value| format!("{} dB", crate::format_db(value)),
    )
}

fn draw_header(
    frame: &mut Frame<'_>,
    area: Rect,
    source: OutputSource,
    db: Option<i16>,
    colors: Palette,
    transition: bool,
) {
    let mut spans = vec![
        Span::styled("←  ", Style::default().fg(colors.accent)),
        Span::styled(
            source.label(),
            Style::default()
                .fg(if transition {
                    colors.accent
                } else {
                    colors.text
                })
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("  →", Style::default().fg(colors.accent)),
    ];
    if frame.area().height < 18 {
        spans.push(Span::styled(
            format!("   {}", format_db_label(db)),
            Style::default()
                .fg(colors.green)
                .add_modifier(Modifier::BOLD),
        ));
    }
    let title = Line::from(spans);
    frame.render_widget(
        Paragraph::new(title)
            .alignment(Alignment::Center)
            .block(panel_block("828 REMOTE", colors)),
        area,
    );
}

fn draw_wide_body(
    frame: &mut Frame<'_>,
    area: Rect,
    source: OutputSource,
    state: &OutputState,
    locale: Locale,
    colors: Palette,
) {
    let [mute, center, mono] = Layout::default()
        .direction(LayoutDirection::Horizontal)
        .constraints([
            Constraint::Length(18),
            Constraint::Min(34),
            Constraint::Length(if source.supports_mono() { 18 } else { 0 }),
        ])
        .areas(area);

    draw_switch(
        frame,
        mute,
        SwitchKind::Mute,
        switch_value(state.muted, !source.has_mute_mapping()),
        locale,
        colors,
    );
    draw_front_display(
        frame,
        center,
        source,
        state.trim,
        state.meter,
        locale,
        colors,
    );
    if source.supports_mono() {
        draw_switch(
            frame,
            mono,
            SwitchKind::Mono,
            switch_value(state.mono, false),
            locale,
            colors,
        );
    }
}

fn draw_narrow_body(
    frame: &mut Frame<'_>,
    area: Rect,
    source: OutputSource,
    state: &OutputState,
    locale: Locale,
    colors: Palette,
) {
    let switches_height = area.height.min(3);
    let display_height = area.height.saturating_sub(switches_height).min(12);
    let [display, switches] = Layout::default()
        .direction(LayoutDirection::Vertical)
        .constraints([
            Constraint::Length(display_height),
            Constraint::Length(switches_height),
        ])
        .areas(area);

    draw_front_display(
        frame,
        display,
        source,
        state.trim,
        state.meter,
        locale,
        colors,
    );
    let [mute, mono] = Layout::default()
        .direction(LayoutDirection::Horizontal)
        .constraints([
            if source.supports_mono() {
                Constraint::Percentage(50)
            } else {
                Constraint::Percentage(100)
            },
            if source.supports_mono() {
                Constraint::Percentage(50)
            } else {
                Constraint::Length(0)
            },
        ])
        .areas(switches);
    draw_switch(
        frame,
        mute,
        SwitchKind::Mute,
        switch_value(state.muted, !source.has_mute_mapping()),
        locale,
        colors,
    );
    if source.supports_mono() {
        draw_switch(
            frame,
            mono,
            SwitchKind::Mono,
            switch_value(state.mono, false),
            locale,
            colors,
        );
    }
}

fn switch_value(value: Option<bool>, unavailable: bool) -> SwitchValue {
    if unavailable {
        SwitchValue::Unavailable
    } else {
        match value {
            Some(true) => SwitchValue::On,
            Some(false) => SwitchValue::Off,
            None => SwitchValue::Unknown,
        }
    }
}

fn draw_front_display(
    frame: &mut Frame<'_>,
    area: Rect,
    source: OutputSource,
    trim: Option<u8>,
    meter: Option<[u8; 2]>,
    locale: Locale,
    colors: Palette,
) {
    let block = display_block(locale, colors);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.width < 12 || inner.height < 3 {
        return;
    }

    let [title, display_content] = Layout::default()
        .direction(LayoutDirection::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(1)])
        .areas(inner);
    let has_meter = !source.is_line();
    draw_carousel_heading(frame, title, locale, colors, has_meter);
    if display_content.height < 4 {
        return;
    }
    // shortcut: hide the vertical meter below 36 display columns or 6 rows, when the pair no longer fits
    let (gauge, meter_area) = if has_meter && inner.width >= 36 && display_content.height >= 6 {
        let [gauge, meter] = Layout::default()
            .direction(LayoutDirection::Horizontal)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .areas(display_content);
        (gauge, Some(meter))
    } else {
        (display_content, None)
    };

    let drawable_width = f64::from(gauge.width.max(1));
    let drawable_height = f64::from(gauge.height.max(1));
    let x_half = (drawable_width / (2.0 * drawable_height)).max(0.8);
    let progress = volume_arc_progress(trim);
    frame.render_widget(
        Canvas::default()
            .marker(Marker::Braille)
            .background_color(colors.display_background)
            .x_bounds([-x_half, x_half])
            .y_bounds([-1.0, 1.0])
            .paint(|context| {
                const SEGMENTS: usize = 64;
                const START: f64 = 220.0 * PI / 180.0;
                const SWEEP: f64 = 260.0 * PI / 180.0;
                for radius in [0.72, 0.76, 0.80] {
                    for segment in 0..SEGMENTS {
                        let from = START - SWEEP * segment as f64 / SEGMENTS as f64;
                        let to = START - SWEEP * (segment + 1) as f64 / SEGMENTS as f64;
                        let fraction = (segment as f64 + 0.5) / SEGMENTS as f64;
                        let color = if progress.is_some_and(|value| fraction <= value) {
                            colors.accent
                        } else {
                            colors.border
                        };
                        context.draw(&CanvasLine::new(
                            radius * from.cos(),
                            radius * from.sin(),
                            radius * to.cos(),
                            radius * to.sin(),
                            color,
                        ));
                    }
                }
            }),
        gauge,
    );

    let db = trim.map(|value| -(i16::from(value)));
    let db_label = format_db_label(db);
    let value_width = u16::try_from(db_label.chars().count() + 2)
        .unwrap_or(gauge.width)
        .min(gauge.width);
    let center_y = gauge.y + gauge.height / 2;
    let value_area = Rect::new(
        gauge.x + gauge.width.saturating_sub(value_width) / 2,
        center_y,
        value_width,
        1,
    );
    frame.render_widget(
        Paragraph::new(Span::styled(
            db_label,
            Style::default()
                .fg(colors.text)
                .add_modifier(Modifier::BOLD),
        ))
        .alignment(Alignment::Center)
        .style(Style::default().bg(colors.display_background)),
        value_area,
    );
    let channel_y = (center_y + 1).min(gauge.y + gauge.height.saturating_sub(1));
    let channel_area = Rect::new(gauge.x, channel_y, gauge.width, 1);
    frame.render_widget(
        Paragraph::new(Span::styled(
            display_channel_label(source),
            Style::default().fg(colors.muted_text),
        ))
        .alignment(Alignment::Center)
        .style(Style::default().bg(colors.display_background)),
        channel_area,
    );
    if let Some(area) = meter_area {
        draw_vertical_meter(frame, area, meter, trim, colors);
    }
}

fn draw_vertical_meter(
    frame: &mut Frame<'_>,
    area: Rect,
    meter: Option<[u8; 2]>,
    trim: Option<u8>,
    colors: Palette,
) {
    if area.width < 18 || area.height < 6 {
        return;
    }
    let track_height = usize::from(area.height - 1);
    let channels = Line::from(vec![
        Span::styled("  dB", Style::default().fg(colors.muted_text)),
        Span::raw("  "),
        Span::styled("L ", Style::default().fg(colors.muted_text)),
        Span::raw("     "),
        Span::styled("R ", Style::default().fg(colors.muted_text)),
    ]);
    frame.render_widget(
        Paragraph::new(channels)
            .alignment(Alignment::Center)
            .style(Style::default().bg(colors.display_background)),
        Rect::new(area.x, area.y, area.width, 1),
    );

    let ceiling = meter_ceiling();
    let positions = meter
        .unwrap_or([u8::MAX; 2])
        .map(|level| meter_position(level, trim, ceiling));
    for row in 0..track_height {
        let tick_label = [0, 12, 24, 36, 48]
            .iter()
            .map(|drop| ceiling - drop)
            .filter(|db| *db >= METER_FLOOR_DB)
            .find(|db| {
                let position = ((db - METER_FLOOR_DB) * 100 / (ceiling - METER_FLOOR_DB)) as usize;
                (100 - position) * (track_height - 1) / 100 == row
            })
            .map_or(String::new(), |db| db.to_string());
        let row_from_bottom = track_height - 1 - row;
        let row_db = METER_FLOOR_DB
            + ((row_from_bottom as i16 + 1) * (ceiling - METER_FLOOR_DB)) / track_height as i16;
        let fill_color = meter_color(row_db, ceiling, colors.accent);
        let left_fill = meter_fill_eighths(positions[0], track_height, row_from_bottom);
        let right_fill = meter_fill_eighths(positions[1], track_height, row_from_bottom);
        let left_glyph = VERTICAL_METER_GLYPHS[usize::from(left_fill)];
        let right_glyph = VERTICAL_METER_GLYPHS[usize::from(right_fill)];
        let left = [left_glyph; 2].into_iter().collect::<String>();
        let right = [right_glyph; 2].into_iter().collect::<String>();
        let line = Line::from(vec![
            Span::styled(
                format!("{tick_label:>4}"),
                Style::default().fg(colors.muted_text),
            ),
            Span::raw("  "),
            Span::styled(
                left,
                Style::default().fg(if left_fill > 0 {
                    fill_color
                } else {
                    colors.border
                }),
            ),
            Span::raw("     "),
            Span::styled(
                right,
                Style::default().fg(if right_fill > 0 {
                    fill_color
                } else {
                    colors.border
                }),
            ),
        ]);
        frame.render_widget(
            Paragraph::new(line)
                .alignment(Alignment::Center)
                .style(Style::default().bg(colors.display_background)),
            Rect::new(area.x, area.y + row as u16 + 1, area.width, 1),
        );
    }
}

/// Estimates the output level in dB: CueMix meters before the output volume, at 2 raw steps per dB
/// (calibrated on PHONES #2 only, see docs/en/cuemix-protocol.md). Unknown volume leaves the meter dark.
fn meter_db(level: u8, trim: Option<u8>) -> Option<i16> {
    let trim = trim.filter(|_| level != u8::MAX)?;
    Some(((20 - i16::from(level)) / 2).min(0) - i16::from(trim))
}

/// Position 0–100 on a linear scale from −60 dB to the chosen ceiling.
fn meter_position(level: u8, trim: Option<u8>, ceiling: i16) -> usize {
    let span = i32::from(ceiling - METER_FLOOR_DB);
    meter_db(level, trim).map_or(0, |db| {
        ((i32::from(db - METER_FLOOR_DB) * 100) / span).clamp(0, 100) as usize
    })
}

/// Green, then orange 18 dB below the ceiling and red 6 dB below it, like the web prototype.
fn meter_color(row_db: i16, ceiling: i16, accent: Color) -> Color {
    if row_db > ceiling - 6 {
        Color::Rgb(255, 81, 72)
    } else if row_db > ceiling - 18 {
        Color::Rgb(255, 176, 46)
    } else {
        accent
    }
}

const VERTICAL_METER_GLYPHS: [char; 9] = ['·', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
fn meter_fill_eighths(position: usize, track_height: usize, row_from_bottom: usize) -> u8 {
    let total = position * track_height * 8 / 100;
    total.saturating_sub(row_from_bottom * 8).min(8) as u8
}

fn volume_arc_progress(trim: Option<u8>) -> Option<f64> {
    trim.map(|value| 1.0 - f64::from(value) / 100.0)
}

fn draw_carousel_heading(
    frame: &mut Frame<'_>,
    area: Rect,
    locale: Locale,
    colors: Palette,
    has_meter: bool,
) {
    let mut heading = |area, label: &'static str| {
        frame.render_widget(
            Paragraph::new(label)
                .alignment(Alignment::Center)
                .style(Style::default().fg(colors.text).bg(colors.selected_tab)),
            area,
        );
    };
    if has_meter {
        let [output, meter] = Layout::default()
            .direction(LayoutDirection::Horizontal)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .areas(area);
        heading(output, tr(locale, "VOLUME"));
        heading(meter, "VU");
    } else {
        heading(area, tr(locale, "VOLUME"));
    }
}

fn display_channel_label(source: OutputSource) -> &'static str {
    match source {
        OutputSource::Monitor => "",
        OutputSource::Headphones1 => "1",
        OutputSource::Headphones2 => "2",
        OutputSource::Line34 => "3-4",
        OutputSource::Line56 => "5-6",
        OutputSource::Line78 => "7-8",
        OutputSource::Line910 => "9-10",
        OutputSource::Line12 => "1-2",
    }
}

fn draw_switch(
    frame: &mut Frame<'_>,
    area: Rect,
    kind: SwitchKind,
    state: SwitchValue,
    locale: Locale,
    colors: Palette,
) {
    let (title, value, detail, color) = match (kind, state) {
        (SwitchKind::Mute, SwitchValue::On) => (
            tr(locale, "MUET"),
            tr(locale, "OUI"),
            tr(locale, "MUET"),
            colors.red,
        ),
        (SwitchKind::Mute, SwitchValue::Off) => (
            tr(locale, "MUET"),
            tr(locale, "NON"),
            tr(locale, "SON ACTIF"),
            colors.green,
        ),
        (SwitchKind::Mute, SwitchValue::Unknown) => (
            tr(locale, "MUET"),
            "?",
            tr(locale, "ÉTAT INCONNU"),
            colors.amber,
        ),
        (SwitchKind::Mono, SwitchValue::On) => (
            tr(locale, "MONO"),
            tr(locale, "OUI"),
            tr(locale, "MONO"),
            colors.amber,
        ),
        (SwitchKind::Mono, SwitchValue::Off) => (
            tr(locale, "MONO"),
            tr(locale, "NON"),
            tr(locale, "STÉRÉO"),
            colors.accent,
        ),
        (SwitchKind::Mono, SwitchValue::Unknown) => (
            tr(locale, "MONO"),
            "?",
            tr(locale, "ÉTAT INCONNU"),
            colors.amber,
        ),
        (SwitchKind::Mono, SwitchValue::Unavailable) => (
            tr(locale, "MONO"),
            tr(locale, "N/D"),
            tr(locale, "NON DISPONIBLE"),
            colors.muted_text,
        ),
        (SwitchKind::Mute, SwitchValue::Unavailable) => (
            tr(locale, "MUET"),
            tr(locale, "N/D"),
            tr(locale, "UNKNOWN ID"),
            colors.amber,
        ),
    };

    let block = panel_block(title, colors);
    if area.height < 5 {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                value,
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            )))
            .alignment(Alignment::Center)
            .block(block),
            area,
        );
        return;
    }

    let inner = block.inner(area);
    frame.render_widget(block, area);
    let status_height = inner.height.min(2);
    let status_area = Rect::new(
        inner.x,
        inner.y + inner.height.saturating_sub(status_height) / 2,
        inner.width,
        status_height,
    );
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(Span::styled(
                value,
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::styled(
                detail,
                Style::default()
                    .fg(colors.muted_text)
                    .add_modifier(Modifier::BOLD),
            )),
        ])
        .alignment(Alignment::Center),
        status_area,
    );
}

fn available_controls(source: OutputSource, locale: Locale) -> Vec<&'static str> {
    let mut controls = Vec::new();
    if source.has_mute_mapping() {
        controls.push(match locale {
            Locale::Fr => "[M] Muet",
            Locale::Es => "[M] Silencio",
            Locale::De => "[M] Stumm",
            Locale::En => "[M] Mute",
        });
    }
    if source.supports_mono() {
        controls.push("[O] Mono");
    }
    controls.push(match locale {
        Locale::Fr => "[Espace] Sorties",
        Locale::Es => "[Espacio] Salidas",
        Locale::De => "[Leertaste] Ausgänge",
        Locale::En => "[Space] Outputs",
    });
    controls.push(match locale {
        Locale::Fr => "[T] Thèmes",
        Locale::Es => "[T] Temas",
        Locale::De => "[T] Themen",
        Locale::En => "[T] Themes",
    });
    controls
}

fn command_legend(width: u16, source: OutputSource, locale: Locale) -> Vec<Line<'static>> {
    let (output, volume, shifted, quit) = match locale {
        Locale::Fr => ("Sortie", "Volume", "Maj", "Quitter"),
        Locale::Es => ("Salida", "Volumen", "Mayús", "Salir"),
        Locale::De => ("Ausgang", "Lautstärke", "Umschalt", "Beenden"),
        Locale::En => ("Output", "Volume", "Shift", "Quit"),
    };
    let mut items = vec![
        format!("[←/→] {output}"),
        format!("[↑/↓] {volume}"),
        format!("[{shifted}+↑/↓] ±3 dB"),
    ];
    items.extend(
        available_controls(source, locale)
            .into_iter()
            .map(str::to_owned),
    );
    if !source.is_line() {
        let full = match locale {
            Locale::Fr => "VU plein",
            Locale::Es => "VU lleno",
            Locale::De => "VU voll",
            Locale::En => "VU full",
        };
        items.push(format!("[-/+] {full} à {} dB", meter_ceiling()).replace(
            " à",
            match locale {
                Locale::Fr => " à",
                Locale::Es => " en",
                Locale::De => " bei",
                Locale::En => " at",
            },
        ));
    }
    items.push(format!("[Q] {quit}"));

    let max_width = usize::from(width.saturating_sub(2));
    let mut lines = Vec::new();
    let mut line = String::new();
    for item in items {
        let addition = if line.is_empty() {
            item.clone()
        } else {
            format!("{line}  ·  {item}")
        };
        if addition.chars().count() > max_width && !line.is_empty() {
            lines.push(Line::from(std::mem::take(&mut line)));
            line = item;
        } else {
            line = addition;
        }
    }
    if !line.is_empty() {
        lines.push(Line::from(line));
    }
    lines
}

fn highlight_shortcuts(text: &str, colors: Palette) -> Line<'static> {
    let mut spans = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('[') {
        let Some(end) = rest[start..].find(']') else {
            break;
        };
        spans.push(Span::raw(rest[..start].to_owned()));
        spans.push(Span::styled(
            rest[start..start + end + 1].to_owned(),
            Style::default()
                .fg(colors.accent)
                .add_modifier(Modifier::BOLD),
        ));
        rest = &rest[start + end + 1..];
    }
    spans.push(Span::raw(rest.to_owned()));
    Line::from(spans)
}

fn draw_footer(
    frame: &mut Frame<'_>,
    area: Rect,
    source: OutputSource,
    notice: Option<&str>,
    locale: Locale,
    colors: Palette,
) {
    let color = if notice.is_some() {
        colors.amber
    } else {
        colors.muted_text
    };
    let paragraph = match notice {
        Some(text) => Paragraph::new(highlight_shortcuts(text, colors)),
        None => Paragraph::new(
            command_legend(area.width, source, locale)
                .into_iter()
                .map(|line| highlight_shortcuts(&line.to_string(), colors))
                .collect::<Vec<_>>(),
        ),
    };
    frame.render_widget(
        paragraph
            .style(Style::default().fg(color))
            .alignment(Alignment::Center)
            .block(panel_block(tr(locale, "COMMANDES"), colors)),
        area,
    );
}

fn draw_too_small(
    frame: &mut Frame<'_>,
    area: Rect,
    source: OutputSource,
    state: &OutputState,
    notice: Option<&str>,
    locale: Locale,
    colors: Palette,
) {
    let db = state.trim.map(|trim| -i16::from(trim));

    let db_label = format_db_label(db);
    let help_or_notice = match notice {
        Some(message) => Line::from(Span::styled(
            message,
            Style::default()
                .fg(colors.amber)
                .add_modifier(Modifier::BOLD),
        )),
        None => highlight_shortcuts(
            &format!(
                "{} [↑↓] {} {} [Q]",
                match locale {
                    Locale::Fr => "[←→] panneau",
                    Locale::Es => "[←→] panel",
                    Locale::De => "[←→] Ausgang",
                    Locale::En => "[←→] output",
                },
                match locale {
                    Locale::Fr => "vol",
                    Locale::Es => "vol",
                    Locale::De => "Lautst.",
                    Locale::En => "vol",
                },
                available_controls(source, locale).join(" "),
            ),
            colors,
        )
        .style(Style::default().fg(colors.muted_text)),
    };
    let mut lines = vec![Line::from(vec![
        Span::styled(source.label(), Style::default().fg(colors.text)),
        Span::raw("  "),
        Span::styled(
            db_label,
            Style::default()
                .fg(colors.green)
                .add_modifier(Modifier::BOLD),
        ),
    ])];
    if source.has_mute_mapping() {
        let mute = switch_label(state.muted, locale);
        lines.push(Line::from(format!("{} {mute}", tr(locale, "MUET"))));
    }
    if source.supports_mono() {
        let mono = switch_label(state.mono, locale);
        lines.push(Line::from(format!("{} {mono}", tr(locale, "MONO"))));
    }
    lines.push(help_or_notice);
    frame.render_widget(
        Paragraph::new(lines)
            .alignment(Alignment::Center)
            .block(panel_block("828 REMOTE", colors)),
        area,
    );
}

fn switch_label(state: Option<bool>, locale: Locale) -> &'static str {
    match state {
        Some(true) => tr(locale, "OUI"),
        Some(false) => tr(locale, "NON"),
        None => "?",
    }
}

fn display_block(locale: Locale, colors: Palette) -> Block<'static> {
    Block::default()
        .title(tr(locale, "ÉCRAN 828"))
        .title_alignment(Alignment::Center)
        .borders(Borders::ALL)
        .border_type(BorderType::Plain)
        .border_style(Style::default().fg(colors.display_border))
        .style(Style::default().bg(colors.display_background))
}

fn panel_block(title: &'static str, colors: Palette) -> Block<'static> {
    Block::default()
        .title(title)
        .title_alignment(Alignment::Center)
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(colors.border))
        .style(Style::default().bg(colors.panel))
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;

    fn rendered_buffer(
        width: u16,
        height: u16,
        source: OutputSource,
        state: OutputState,
    ) -> ratatui::buffer::Buffer {
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).expect("test terminal should initialize");
        terminal
            .draw(|frame| draw(frame, source, &state, None, Locale::Fr, Theme::default()))
            .expect("test frame should render");
        terminal.backend().buffer().clone()
    }

    fn rendered_text(width: u16, height: u16, source: OutputSource, state: OutputState) -> String {
        rendered_buffer(width, height, source, state)
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }

    #[test]
    fn localized_ui_translates_controls_and_preserves_cuemix_source_names() {
        for (locale, mute_label) in [
            (Locale::En, "MUTE"),
            (Locale::Fr, "MUET"),
            (Locale::Es, "SILENCIO"),
            (Locale::De, "STUMM"),
        ] {
            let backend = TestBackend::new(100, 30);
            let mut terminal = Terminal::new(backend).unwrap();
            terminal
                .draw(|frame| {
                    draw(
                        frame,
                        OutputSource::Headphones1,
                        &OutputState::default(),
                        None,
                        locale,
                        Theme::default(),
                    )
                })
                .unwrap();
            let text = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|cell| cell.symbol())
                .collect::<String>();
            assert!(
                text.contains(mute_label),
                "missing {mute_label} for {locale:?}"
            );
            assert!(text.contains("PHONES #1"));
            assert!(!text.contains("MONITOR"));
            assert!(text.contains("VU"));
            assert!(
                !text.to_lowercase().contains("o mono"),
                "unsupported mono command shown for {locale:?}"
            );
        }
    }

    #[test]
    fn panel_picker_shows_checkboxes_and_keeps_all_sources_available_for_selection() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                draw_source_picker(
                    frame,
                    OutputSource::Line910,
                    [false, true, true, false, true, false, true, true],
                    Locale::Fr,
                    Theme::default(),
                )
            })
            .unwrap();
        let text = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        assert!(text.contains("[ ] MONITORING"));
        assert!(text.contains("[x] PHONES #1"));
        assert!(text.contains("[x] PHONES #2"));
        assert!(text.contains("[ ] MAIN OUT 1-2"));
        assert!(text.contains("[x] LINE OUT 3-4"));
        assert!(text.contains("[ ] LINE OUT 5-6"));
        assert!(text.contains("[x] LINE OUT 7-8"));
        assert!(text.contains("▶ [x] LINE OUT 9-10"));
        let labels = [
            "MONITORING",
            "PHONES #1",
            "PHONES #2",
            "MAIN OUT 1-2",
            "LINE OUT 3-4",
            "LINE OUT 5-6",
            "LINE OUT 7-8",
            "LINE OUT 9-10",
        ];
        assert!(
            labels
                .windows(2)
                .all(|pair| text.find(pair[0]) < text.find(pair[1]))
        );
        assert!(text.contains("Espace"));
    }

    #[test]
    fn theme_picker_lists_presets_and_documents_preview_controls() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        let preview = Theme::Gruvbox;
        terminal
            .draw(|frame| {
                draw(
                    frame,
                    OutputSource::Monitor,
                    &OutputState::default(),
                    None,
                    Locale::Fr,
                    preview,
                );
                draw_theme_picker(frame, preview, Locale::Fr);
            })
            .unwrap();
        let text = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        for name in [
            "MOTU Midnight",
            "Dracula",
            "Nord",
            "Gruvbox Dark",
            "Tokyo Night",
        ] {
            assert!(text.contains(name), "missing theme: {name}");
        }
        assert!(text.contains("THÈMES DE COULEUR"));
        assert!(text.contains("Entrée valide"));
    }

    #[test]
    fn command_legend_fits_the_footer_at_responsive_widths() {
        for locale in [Locale::En, Locale::Fr, Locale::Es, Locale::De] {
            for source in OutputSource::ALL {
                for width in [34, 43, 56, 65, 86, 100] {
                    let lines = command_legend(width, source, locale);
                    assert!(!lines.is_empty());
                    for line in lines {
                        let line_width = line
                            .spans
                            .iter()
                            .map(|span| span.content.chars().count())
                            .sum::<usize>();
                        assert!(
                            line_width <= usize::from(width - 2),
                            "legend too wide: locale={locale:?}, source={source:?}, width={width}, got={line_width}"
                        );
                    }
                }
            }
        }
        assert_eq!(
            command_legend(34, OutputSource::Monitor, Locale::Fr).len(),
            6
        );
    }

    #[test]
    fn medium_width_layout_shows_the_complete_command_legend() {
        let text = rendered_text(65, 24, OutputSource::Monitor, OutputState::default());
        for width in [34, 43, 65, 100] {
            let text = rendered_text(width, 24, OutputSource::Monitor, OutputState::default());
            assert!(
                text.contains("[Espace] Sorties"),
                "missing space shortcut at width {width}: {text}"
            );
        }
        for control in [
            "[←/→] Sortie",
            "[↑/↓] Volume",
            "[Maj+↑/↓] ±3 dB",
            "[M] Muet",
            "[O] Mono",
            "[Espace] Sorties",
            "[Q] Quitter",
        ] {
            assert!(text.contains(control), "missing legend item: {control}");
        }
        let headphones_text =
            rendered_text(65, 24, OutputSource::Headphones1, OutputState::default());
        assert!(headphones_text.contains("[M] Muet"));
        assert!(!headphones_text.contains("o N/D"));
        let headphones2_text =
            rendered_text(65, 24, OutputSource::Headphones2, OutputState::default());
        assert!(headphones2_text.contains("[M] Muet"));
        assert!(!headphones2_text.contains("o N/D"));
    }

    #[test]
    fn tall_terminal_uses_a_centered_compact_app_panel() {
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).expect("test terminal should initialize");
        let state = OutputState {
            trim: Some(59),
            muted: Some(false),
            mono: Some(true),
            ..OutputState::default()
        };
        terminal
            .draw(|frame| {
                draw(
                    frame,
                    OutputSource::Monitor,
                    &state,
                    None,
                    Locale::Fr,
                    Theme::default(),
                )
            })
            .expect("test frame should render");

        let buffer = terminal.backend().buffer();
        let row_with = |needle: &str| {
            buffer
                .content()
                .chunks(100)
                .position(|row| {
                    row.iter()
                        .map(|cell| cell.symbol())
                        .collect::<String>()
                        .contains(needle)
                })
                .expect("expected text should be visible")
        };
        assert_eq!(row_with("828 REMOTE"), 6);
        assert_eq!(row_with("ÉCRAN 828"), 9);
        assert_eq!(row_with("COMMANDES"), 20);
    }

    #[test]
    fn wide_monitor_layout_shows_db_and_both_switches() {
        let state = OutputState {
            trim: Some(59),
            muted: Some(true),
            mono: Some(false),
            ..OutputState::default()
        };
        let text = rendered_text(100, 30, OutputSource::Monitor, state);
        assert!(text.contains("-59 dB"));
        assert!(text.contains("MUET"));
        assert!(text.contains("OUI"));
        assert!(text.contains("STÉRÉO"));
        assert!(text.contains("ÉCRAN 828"));
        assert!(!text.contains("CASQUES"));
        assert!(text.contains("MONITORING"));
        assert!(text.contains("VU"));
        assert!(!text.contains("1-2"));
    }

    #[test]
    fn meter_estimates_the_output_level_from_the_volume() {
        assert_eq!(meter_db(u8::MAX, Some(20)), None);
        assert_eq!(meter_db(47, None), None);
        // 12 raw steps are 6 dB, and the output volume subtracts its attenuation.
        assert_eq!(
            meter_db(59, Some(20)),
            Some(meter_db(47, Some(20)).unwrap() - 6)
        );
        assert_eq!(
            meter_db(47, Some(26)),
            Some(meter_db(47, Some(20)).unwrap() - 6)
        );
        assert_eq!(meter_db(0, Some(0)), Some(0));
    }

    #[test]
    fn meter_scale_and_colors_follow_the_ceiling() {
        assert_eq!(meter_position(0, Some(0), 0), 100);
        assert_eq!(meter_position(u8::MAX, Some(0), 0), 0);
        assert!(meter_position(47, Some(20), -20) > meter_position(47, Some(20), 0));
        let accent = Color::Cyan;
        assert_eq!(meter_color(-30, 0, accent), accent);
        assert_eq!(meter_color(-12, 0, accent), Color::Rgb(255, 176, 46));
        assert_eq!(meter_color(-3, 0, accent), Color::Rgb(255, 81, 72));
        assert_eq!(meter_color(-24, -20, accent), Color::Rgb(255, 81, 72));
        assert_eq!(shifted_ceiling(-39, -5), -40);
        assert_eq!(shifted_ceiling(-1, 5), 0);
    }

    #[test]
    fn carousel_page_shows_a_vertical_stereo_meter_beside_the_volume_gauge() {
        let state = OutputState {
            meter: Some([40, 60]),
            trim: Some(10),
            ..OutputState::default()
        };
        let buffer = rendered_buffer(100, 30, OutputSource::Monitor, state);
        let rows = buffer.content().chunks(100).collect::<Vec<_>>();
        let text = rows
            .iter()
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(text.contains("VU"));
        assert!(text.contains("  dB  L"));
        assert!(!text.contains("ENTRÉE"));
        assert!(!text.contains("SORTIE"));
        for label in ["0", "-12", "-24", "-48"] {
            assert!(text.contains(label), "missing dB tick {label}");
        }
        let blocks_per_row = rows
            .iter()
            .map(|row| row.iter().filter(|cell| cell.symbol() == "█").count())
            .collect::<Vec<_>>();
        assert!(blocks_per_row.iter().sum::<usize>() > 4);
        assert!(blocks_per_row.iter().all(|count| *count <= 4));

        let silent = OutputState {
            meter: Some([u8::MAX; 2]),
            ..OutputState::default()
        };
        let silent_buffer = rendered_buffer(100, 30, OutputSource::Monitor, silent);
        assert!(
            silent_buffer
                .content()
                .iter()
                .all(|cell| cell.symbol() != "█")
        );
    }

    #[test]
    fn vertical_meter_remains_visible_in_the_shorter_panel_layout() {
        let text = rendered_text(
            70,
            24,
            OutputSource::Monitor,
            OutputState {
                meter: Some([64, 128]),
                trim: Some(20),
                ..OutputState::default()
            },
        );
        assert!(text.contains("VU"));
        assert!(text.contains("  dB  L"));
    }

    #[test]
    fn front_panel_display_uses_the_cyan_arc_db_gauge() {
        let state = |trim| OutputState {
            trim: Some(trim),
            muted: Some(false),
            mono: None,
            ..OutputState::default()
        };
        let loud = rendered_text(100, 30, OutputSource::Monitor, state(0));
        let quiet = rendered_text(100, 30, OutputSource::Headphones1, state(100));
        let unknown = rendered_text(100, 30, OutputSource::Monitor, OutputState::default());

        for label in ["ÉCRAN 828", "VU", "MONITORING", "0 dB"] {
            assert!(
                loud.contains(label),
                "missing front-display element: {label}"
            );
        }
        assert!(!quiet.contains("-100 dB"));
        assert_eq!(quiet.matches("PHONES #1").count(), 1);
        assert_eq!(quiet.matches("-∞ dB").count(), 1);
        assert!(unknown.contains("— dB"));
        assert_eq!(volume_arc_progress(Some(0)), Some(1.0));
        assert_eq!(volume_arc_progress(Some(100)), Some(0.0));
        assert_eq!(volume_arc_progress(None), None);
        assert!(!quiet.contains("MONO"));
        assert!(quiet.contains("1"));
        let cyan = Theme::default().palette().accent;
        let full_arc = rendered_buffer(100, 30, OutputSource::Monitor, state(0));
        let empty_arc = rendered_buffer(100, 30, OutputSource::Monitor, state(100));
        let cyan_cells = |buffer: &ratatui::buffer::Buffer| {
            buffer
                .content()
                .iter()
                .filter(|cell| cell.fg == cyan)
                .count()
        };
        assert!(cyan_cells(&full_arc) > cyan_cells(&empty_arc));
    }

    #[test]
    fn line_pairs_show_mute_only_when_a_mapping_is_known() {
        let state = OutputState {
            trim: Some(32),
            meter: Some([64, 128]),
            ..OutputState::default()
        };
        for source in [
            OutputSource::Line34,
            OutputSource::Line56,
            OutputSource::Line78,
            OutputSource::Line910,
            OutputSource::Line12,
        ] {
            for (width, height) in [(100, 30), (56, 20), (30, 8)] {
                let text = rendered_text(width, height, source, state);
                assert!(text.contains(source.label()));
                assert!(text.contains("-32 dB"));
                let upper = text.to_uppercase();
                assert_eq!(upper.contains("MUET"), source.has_mute_mapping(), "{text}");
                for label in ["MONO", "VU"] {
                    assert!(!upper.contains(label), "{label} shown at {width}x{height}");
                }
            }
        }
    }

    #[test]
    fn headphones_panel_hides_unsupported_mono_control() {
        let state = OutputState {
            trim: Some(32),
            muted: Some(false),
            mono: None,
            ..OutputState::default()
        };
        let text = rendered_text(56, 20, OutputSource::Headphones1, state);
        assert!(text.contains("PHONES #1"));
        assert!(text.contains("-32 dB"));
        assert!(!text.contains('~'));
        assert!(text.contains("VU"));
        assert!(text.contains("  dB  L"));
        assert!(text.contains("MUET"));
        assert!(text.contains("NON"));
        assert!(!text.contains("MONO"));
        assert!(!text.contains("N/D"));
    }

    #[test]
    fn headphones_two_panel_hides_unsupported_mono_control() {
        let state = OutputState {
            trim: Some(28),
            muted: Some(true),
            mono: None,
            ..OutputState::default()
        };
        let text = rendered_text(56, 20, OutputSource::Headphones2, state);
        assert!(text.contains("PHONES #2"));
        assert!(text.contains("-28 dB"));
        assert!(!text.contains('~'));
        assert!(text.contains("MUET"));
        assert!(text.contains("OUI"));
        assert!(!text.contains("MONO"));
        assert!(!text.contains("N/D"));
        assert!(text.contains("2"));
    }

    #[test]
    fn unknown_headphones_trim_shows_pending_state() {
        let text = rendered_text(56, 20, OutputSource::Headphones1, OutputState::default());
        assert!(text.contains("— dB"));
        assert!(text.contains("PHONES #1"));
        assert!(!text.contains("CASQUES"));
        assert!(text.contains("1"));
        assert!(text.contains("MUET"));
        assert!(text.contains("?"));
    }

    #[test]
    fn unknown_headphones_two_state_is_shown_without_guessing() {
        let text = rendered_text(56, 20, OutputSource::Headphones2, OutputState::default());
        assert!(text.contains("PHONES #2"));
        assert!(text.contains("— dB"));
        assert!(text.contains("MUET"));
        assert!(text.contains("?"));
        assert!(!text.contains("MONO"));
        assert!(!text.contains("N/D"));
    }

    #[test]
    fn short_terminal_uses_the_compact_vertical_layout() {
        let state = OutputState {
            trim: Some(20),
            muted: Some(false),
            mono: Some(true),
            ..OutputState::default()
        };
        let text = rendered_text(90, 16, OutputSource::Monitor, state);
        assert!(text.contains("MONITOR"));
        assert!(text.contains("-20 dB"), "rendered output: {text:?}");
        assert!(text.contains("MUET"));
    }

    #[test]
    fn very_small_terminal_uses_a_compact_readout() {
        let state = OutputState::default();
        let text = rendered_text(30, 8, OutputSource::Headphones1, state);
        assert!(text.contains("PHONES #1"));
        assert!(text.contains("— dB"));
        assert!(text.contains("MUET ?"));
        assert!(!text.contains("MONO"));
    }
}
