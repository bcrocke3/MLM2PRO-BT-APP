//! The voice's controls: the cards of the Settings page "Voice" and the
//! speaker button of the Home bar. The switch is one setting
//! (`Voice.Enabled`), so the two always show the same state.

use super::form::{self, check_row, combo, note, restore_in, setting_row};
use super::{theme, AppShell};
use crate::state::{SharedContext, UiState};
use crate::voice::settings::{
    Stat, VoiceDistances, VoiceSettings, VoiceSpeed, VoiceWording, VOLUME_MAX,
};
use eframe::egui;

/// Where the last frame drew the speaker button (tests click it).
pub(super) const SPEAKER_BUTTON: &str = "voice_speaker_button";

const STANDARD_VOICE: &str = "The computer's standard voice";
const HOVER_ON: &str = "Voice is on: shots are read aloud. Click to turn it off.";
const HOVER_OFF: &str = "Voice is off: nothing is read aloud. Click to turn it on.";

/// A loudspeaker: with sound waves while on, crossed out while off.
pub(super) fn draw_speaker_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    color: egui::Color32,
    on: bool,
) {
    let c = rect.center();
    let u = rect.height().min(rect.width()) / 18.0;
    let stroke = egui::Stroke::new(1.6_f32, color);
    // The body: a small box with the cone opening to the right.
    painter.rect_filled(
        egui::Rect::from_min_max(
            c + egui::vec2(-7.0, -2.5) * u,
            c + egui::vec2(-4.0, 2.5) * u,
        ),
        egui::CornerRadius::ZERO,
        color,
    );
    let cone = vec![
        c + egui::vec2(-4.0, -2.5) * u,
        c + egui::vec2(0.0, -6.0) * u,
        c + egui::vec2(0.0, 6.0) * u,
        c + egui::vec2(-4.0, 2.5) * u,
    ];
    painter.add(egui::Shape::convex_polygon(cone, color, egui::Stroke::NONE));
    if on {
        for radius in [3.5_f32, 6.5] {
            let points: Vec<egui::Pos2> = (0..=8)
                .map(|i| {
                    let a = -0.9 + 1.8 * (i as f32 / 8.0);
                    c + egui::vec2(1.0 + radius * a.cos(), radius * a.sin()) * u
                })
                .collect();
            painter.add(egui::Shape::line(points, stroke));
        }
    } else {
        let a = c + egui::vec2(3.0, -3.0) * u;
        let b = c + egui::vec2(8.0, 3.0) * u;
        painter.line_segment([a, b], stroke);
        painter.line_segment([egui::pos2(a.x, b.y), egui::pos2(b.x, a.y)], stroke);
    }
}

/// Turn the voice on or off, from anywhere outside the Settings page.
pub(super) fn toggle(ctx: &SharedContext) {
    ctx.update_settings(|s| s.voice.enabled = !s.voice.enabled);
}

/// The Home bar's speaker button: filled with the accent and showing sound
/// waves while the voice is on, plain and crossed out while it is off.
pub(super) fn speaker_button(ctx: &SharedContext, ui: &mut egui::Ui, state: &UiState) {
    let on = state.settings.voice.enabled;
    let palette = theme::Palette::of(ui.ctx());
    let fill = on.then_some(palette.accent);
    let resp =
        ui.add(theme::toolbar_button("", fill).min_size(egui::vec2(30.0, theme::TOOLBAR_HEIGHT)));
    let color = if on { palette.on_accent } else { palette.text };
    let icon = egui::Rect::from_center_size(resp.rect.center(), egui::vec2(18.0, 18.0));
    draw_speaker_icon(ui.painter(), icon, color, on);
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new(SPEAKER_BUTTON), resp.rect));
    if resp
        .on_hover_text(if on { HOVER_ON } else { HOVER_OFF })
        .clicked()
    {
        toggle(ctx);
    }
}

/// The restore button of one row, in the slot the row reserved.
fn restore_slot(
    app: &mut AppShell,
    ui: &mut egui::Ui,
    state: &UiState,
    slot: egui::Rect,
    paths: &[&'static str],
) {
    restore_in(
        ui,
        slot,
        &app.ctx,
        &state.settings,
        &mut app.settings_json,
        &mut app.settings_draft,
        &mut app.undo,
        paths,
        "",
    );
}

/// The switch, the reminder, the sound check, Test voice and Reset.
pub(super) fn render_main_card(app: &mut AppShell, ui: &mut egui::Ui, state: &UiState) {
    let (_, slot) = check_row(ui, |ui| {
        if ui
            .checkbox(
                &mut app.settings_draft.voice.enabled,
                "Turn voice on (shot stats and reminders)",
            )
            .on_hover_text(
                "After each shot, once the ball has stopped, the app says the numbers \
                 you picked. The speaker button on the Home page is the same switch.",
            )
            .changed()
        {
            app.settings_dirty = true;
        }
    });
    restore_slot(app, ui, state, slot, &["/Voice/Enabled"]);

    let (_, slot) = check_row(ui, |ui| {
        if ui
            .checkbox(
                &mut app.settings_draft.voice.arm_reminder,
                "Remind me to arm",
            )
            .on_hover_text(
                "Says \"Not armed. Click ARM before you swing.\" once, when the launch \
                 monitor and the simulator are connected and the launch monitor has \
                 stayed unarmed for a while.",
            )
            .changed()
        {
            app.settings_dirty = true;
        }
    });
    restore_slot(app, ui, state, slot, &["/Voice/ArmReminder"]);

    let voice = &app.settings_draft.voice;
    if !voice.enabled {
        note(
            ui,
            "The voice is off: nothing is spoken, the reminder included. \
             The settings below keep their values.",
        );
    }
    if let Some(problem) = app.ctx.voice.problem() {
        ui.add_space(2.0);
        ui.label(egui::RichText::new(problem).color(theme::warn(ui.ctx())));
    }

    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        let enabled = app.settings_draft.voice.enabled;
        if ui
            .add_enabled(enabled, egui::Button::new("Test voice"))
            .on_hover_text("Reads a sample shot with the settings as they are now")
            .on_disabled_hover_text("Turn the voice on first")
            .clicked()
        {
            app.ctx.voice.test();
        }
        let changed = app.settings_draft.voice != VoiceSettings::default();
        if ui
            .add_enabled(changed, egui::Button::new("Reset voice settings"))
            .on_hover_text("Puts every voice setting back to its default")
            .on_disabled_hover_text("Every voice setting is at its default")
            .clicked()
        {
            let before = app.settings_draft.clone();
            app.settings_draft.voice = VoiceSettings::default();
            form::record_undo(&mut app.undo, &before, &app.settings_draft);
            app.settings_dirty = true;
        }
    });
}

/// One checkbox per stat, in the order they are read.
pub(super) fn render_stats_card(app: &mut AppShell, ui: &mut egui::Ui, state: &UiState) {
    note(
        ui,
        "Read in this order. A stat the shot does not have is skipped.",
    );
    for stat in Stat::ALL {
        let (_, slot) = check_row(ui, |ui| {
            if ui
                .checkbox(app.settings_draft.voice.stats.flag_mut(stat), stat.label())
                .changed()
            {
                app.settings_dirty = true;
            }
        });
        restore_slot(app, ui, state, slot, stat.paths());
    }
    if app.settings_draft.voice.stats.none_on() {
        ui.add_space(2.0);
        ui.label(
            egui::RichText::new("No stats are checked, so no shot stats will be read.")
                .color(theme::warn(ui.ctx())),
        );
    }
}

/// Wording, voice, volume, speed and the distance unit.
pub(super) fn render_sound_card(app: &mut AppShell, ui: &mut egui::Ui, state: &UiState) {
    let current = app.settings_draft.voice.wording.label();
    let (_, slot) = setting_row(ui, "Wording:", |ui| {
        combo(ui, "voice_wording", current, form::MENU_WIDTH, |ui| {
            for option in VoiceWording::ALL {
                if ui
                    .selectable_value(
                        &mut app.settings_draft.voice.wording,
                        option,
                        option.label(),
                    )
                    .changed()
                {
                    app.settings_dirty = true;
                }
            }
        });
    });
    restore_slot(app, ui, state, slot, &["/Voice/Wording"]);

    let voices = app.ctx.voice.voices();
    let chosen = app.settings_draft.voice.voice_name.clone();
    let missing = !chosen.is_empty() && !voices.contains(&chosen);
    let current = if chosen.is_empty() || missing {
        STANDARD_VOICE.to_string()
    } else {
        chosen.clone()
    };
    let (_, slot) = setting_row(ui, "Voice:", |ui| {
        combo(ui, "voice_name", &current, form::MENU_WIDTH, |ui| {
            let mut pick = |ui: &mut egui::Ui, value: &str, label: &str| {
                let selected = app.settings_draft.voice.voice_name == value;
                if ui.selectable_label(selected, label).clicked() && !selected {
                    app.settings_draft.voice.voice_name = value.to_string();
                    app.settings_dirty = true;
                }
            };
            pick(ui, "", STANDARD_VOICE);
            for name in &voices {
                pick(ui, name, name);
            }
        });
    });
    restore_slot(app, ui, state, slot, &["/Voice/VoiceName"]);
    if missing {
        note(
            ui,
            &format!("\"{chosen}\" is no longer on this computer, so the standard voice is used."),
        );
    }

    let (_, slot) = setting_row(ui, "Volume:", |ui| {
        let mut volume = app.settings_draft.voice.volume.min(VOLUME_MAX);
        // Right to left: the "Loud" end is added first.
        ui.label("Loud");
        if ui
            .add(egui::Slider::new(&mut volume, 0..=VOLUME_MAX).show_value(false))
            .changed()
        {
            app.settings_draft.voice.volume = volume;
            app.settings_dirty = true;
        }
        ui.label("Quiet");
    });
    restore_slot(app, ui, state, slot, &["/Voice/Volume"]);

    let current = app.settings_draft.voice.speed.label();
    let (_, slot) = setting_row(ui, "Speaking speed:", |ui| {
        combo(ui, "voice_speed", current, form::MENU_WIDTH, |ui| {
            for option in VoiceSpeed::ALL {
                if ui
                    .selectable_value(&mut app.settings_draft.voice.speed, option, option.label())
                    .changed()
                {
                    app.settings_dirty = true;
                }
            }
        });
    });
    restore_slot(app, ui, state, slot, &["/Voice/Speed"]);

    let current = app.settings_draft.voice.distances.label();
    let (_, slot) = setting_row(ui, "Distances in:", |ui| {
        combo(ui, "voice_distances", current, form::MENU_WIDTH, |ui| {
            for option in VoiceDistances::ALL {
                if ui
                    .selectable_value(
                        &mut app.settings_draft.voice.distances,
                        option,
                        option.label(),
                    )
                    .changed()
                {
                    app.settings_dirty = true;
                }
            }
        });
    });
    restore_slot(app, ui, state, slot, &["/Voice/Distances"]);
    note(
        ui,
        "Pick the unit your simulator shows, so the spoken numbers match the screen. \
         The unit itself is never said.",
    );
}
