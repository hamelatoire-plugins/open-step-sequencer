use crate::notes;
use crate::pattern::{tools, Lane, PatternData, MAX_STEPS, PATTERNS};
use crate::{Shared, StepSequencerParams};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState,
    EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;

const BACKGROUND: Color32 = Color32::from_rgb(18, 22, 28);
const PANEL: Color32 = Color32::from_rgb(27, 34, 43);
const CELL: Color32 = Color32::from_rgb(38, 46, 58);
const CELL_BEAT: Color32 = Color32::from_rgb(46, 56, 70);
const OUTSIDE: Color32 = Color32::from_rgb(22, 27, 34);
const LABEL: Color32 = Color32::from_rgb(130, 142, 158);
const TEXT: Color32 = Color32::from_gray(220);
const ACCENT: Color32 = Color32::from_rgb(72, 176, 235);
const DOWN: Color32 = Color32::from_rgb(240, 130, 70);
const PLAYHEAD: Color32 = Color32::from_rgb(250, 210, 90);
const DIM: Color32 = Color32::from_gray(80);

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1080.0, 600.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(960.0, 540.0);

/// The lanes edited as bars in the large editor.
const VALUE_LANES: [Lane; 5] = [
    Lane::Pitch,
    Lane::Velocity,
    Lane::Gate,
    Lane::Probability,
    Lane::Ratchet,
];

pub type Editor = EguiEditor<StepSequencerEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(
    editor_state: Arc<EguiEditorState>,
    params: Arc<StepSequencerParams>,
    shared: Arc<Shared>,
) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new()
            .with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        StepSequencerEditor {
            params,
            shared,
            gui: None,
            selected: Lane::Pitch,
            all_lanes: false,
            rng: tools::Rng::new(seed_from_clock()),
        },
    )
}

fn seed_from_clock() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64)
}

pub struct StepSequencerEditor {
    params: Arc<StepSequencerParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// The lane in the large editor, and the one the tools change.
    selected: Lane,
    /// The tools change every lane instead.
    all_lanes: bool,
    rng: tools::Rng,
}

impl NiceEguiApp for StepSequencerEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        let mut style = (*ctx.global_style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = BACKGROUND;
        style.visuals.selection.bg_fill = ACCENT.gamma_multiply(0.6);
        ctx.set_global_style(style);
        self.gui = Some(gui);
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        let Some(gui) = self.gui.clone() else {
            return;
        };
        let setter = &gui.param_setter();
        ui.ctx().request_repaint();
        let params = self.params.clone();
        let shared = self.shared.clone();

        ResizableWindow::new("resize")
            .min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height))
            .show(ui, |ui| {
                egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                    top_bar(ui, &params, &shared);
                    ui.add_space(6.0);
                    controls(ui, setter, &params);
                    ui.add_space(8.0);

                    let full = ui.available_rect_before_wrap();
                    ui.allocate_rect(full, Sense::hover());
                    let gap = 10.0;
                    let tools_height = 40.0;
                    let lanes_rect =
                        Rect::from_min_max(full.min, Pos2::new(full.left() + 190.0, full.bottom()));
                    let grid_rect = Rect::from_min_max(
                        Pos2::new(lanes_rect.right() + gap, full.top()),
                        Pos2::new(full.right(), full.bottom() - tools_height - gap),
                    );
                    let tools_rect = Rect::from_min_max(
                        Pos2::new(grid_rect.left(), grid_rect.bottom() + gap),
                        full.max,
                    );

                    let pattern = params.pattern_index();
                    self.lane_list(ui, lanes_rect, &params, pattern);
                    self.grid(ui, grid_rect, &params, &shared, pattern);
                    self.tools(ui, tools_rect, &params, pattern);
                });
            });
    }
}

fn set<P: Param>(setter: &ParamSetter, param: &P, value: P::Plain) {
    setter.begin_set_parameter(param);
    setter.set_parameter(param, value);
    setter.end_set_parameter(param);
}

fn top_bar(ui: &mut egui::Ui, params: &StepSequencerParams, shared: &Shared) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("OPEN STEP SEQUENCER")
                .size(17.0)
                .strong()
                .color(Color32::from_gray(225)),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let playing = shared.playing.load(Ordering::Relaxed);
            let (text, color) = if params.bypass.value() {
                ("BYPASSED", DOWN)
            } else if playing {
                ("▶ PLAYING", ACCENT)
            } else {
                ("■ STOPPED · press play in the host", LABEL)
            };
            ui.label(RichText::new(text).color(color));
            if params.transpose.value() {
                let transpose = shared.transpose.load(Ordering::Relaxed);
                ui.add_space(16.0);
                ui.label(RichText::new(format!("Keyboard transpose {transpose:+}")).color(LABEL));
            }
        });
    });
}

/// The pattern slots and the settings that apply to the whole pattern.
fn controls(ui: &mut egui::Ui, setter: &ParamSetter, params: &StepSequencerParams) {
    egui::Frame::default().fill(PANEL).corner_radius(6.0).inner_margin(10.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            label(ui, "PATTERN");
            let current = params.pattern.value();
            for slot in 1..=PATTERNS as i32 {
                let used = (0..MAX_STEPS).any(|s| params.bank.get(slot as usize - 1, Lane::On, s) != 0);
                let text = RichText::new(slot.to_string()).color(if used || slot == current { TEXT } else { DIM });
                if ui
                    .add_sized([26.0, 24.0], egui::Button::selectable(slot == current, text))
                    .on_hover_text("Switch pattern. Automate the Pattern parameter to switch during a song")
                    .clicked()
                {
                    set(setter, &params.pattern, slot);
                }
            }
            ui.add_space(14.0);
            label(ui, "RATE");
            enum_combo(ui, setter, &params.rate, "rate", 70.0);
            ui.add_space(8.0);
            label(ui, "SWING");
            float_drag(ui, setter, &params.swing, 0.5..=0.75, 0.002, "Where every second step starts: 50% is straight, 66% is a triplet shuffle");
            ui.add_space(8.0);
            label(ui, "DIRECTION");
            enum_combo(ui, setter, &params.direction, "direction", 92.0);
            ui.add_space(8.0);
            label(ui, "SEED");
            int_drag(ui, setter, &params.seed, "Chooses which steps a chance below 100% plays, and the random direction's order. The same seed plays the same way every time");
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            label(ui, "ROOT");
            let root = params.root.value();
            if ui.add_sized([22.0, 22.0], egui::Button::new("−")).on_hover_text("A semitone lower").clicked() && root > 0 {
                set(setter, &params.root, root - 1);
            }
            ui.add_sized([44.0, 22.0], egui::Label::new(RichText::new(notes::note_name(root)).size(15.0).color(ACCENT)))
                .on_hover_text("The note a step with a pitch of 0 plays, and the key of the scale");
            if ui.add_sized([22.0, 22.0], egui::Button::new("+")).on_hover_text("A semitone higher").clicked() && root < 127 {
                set(setter, &params.root, root + 1);
            }
            if ui.add_sized([34.0, 22.0], egui::Button::new("−12")).on_hover_text("An octave lower").clicked() && root >= 12 {
                set(setter, &params.root, root - 12);
            }
            if ui.add_sized([34.0, 22.0], egui::Button::new("+12")).on_hover_text("An octave higher").clicked() && root <= 115 {
                set(setter, &params.root, root + 12);
            }
            ui.add_space(8.0);
            label(ui, "SCALE");
            enum_combo(ui, setter, &params.scale, "scale", 130.0);
            ui.add_space(8.0);
            label(ui, "CHANNEL");
            int_drag(ui, setter, &params.channel, "The MIDI channel the notes go out on");
            ui.add_space(12.0);
            toggle(ui, setter, &params.transpose, "MIDI transpose", "Play a key to transpose the pattern by its distance from the root. The pattern stays transposed after you let go");
            toggle(ui, setter, &params.thru, "MIDI thru", "Incoming MIDI goes out too. Turn it off to keep the transposing keys from sounding");
        });
    });
}

fn label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(11.0).color(LABEL));
}

fn toggle(ui: &mut egui::Ui, setter: &ParamSetter, param: &BoolParam, text: &str, hover: &str) {
    let on = param.value();
    if ui
        .add(egui::Button::selectable(on, text))
        .on_hover_text(hover)
        .clicked()
    {
        set(setter, param, !on);
    }
}

fn enum_combo<T: Enum + PartialEq + Copy + 'static>(
    ui: &mut egui::Ui,
    setter: &ParamSetter,
    param: &EnumParam<T>,
    id: &str,
    width: f32,
) {
    let current = param.value();
    let names = T::variants();
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .selected_text(names[current.to_index()])
        .show_ui(ui, |ui| {
            for (index, name) in names.iter().enumerate() {
                let value = T::from_index(index);
                if ui.selectable_label(value == current, *name).clicked() && value != current {
                    set(setter, param, value);
                }
            }
        });
}

fn int_drag(ui: &mut egui::Ui, setter: &ParamSetter, param: &IntParam, hover: &str) {
    let mut value = param.value();
    let (min, max) = match param.range() {
        IntRange::Linear { min, max } => (min, max),
        IntRange::Reversed(_) => (0, 0),
    };
    let response = ui
        .add(egui::DragValue::new(&mut value).range(min..=max).speed(0.1))
        .on_hover_text(hover);
    if response.changed() {
        set(setter, param, value);
    }
}

fn float_drag(
    ui: &mut egui::Ui,
    setter: &ParamSetter,
    param: &FloatParam,
    range: std::ops::RangeInclusive<f32>,
    speed: f64,
    hover: &str,
) {
    let mut value = param.value();
    let response = ui
        .add(
            egui::DragValue::new(&mut value)
                .range(range)
                .speed(speed)
                .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                .custom_parser(|s| {
                    s.trim_end_matches('%')
                        .trim()
                        .parse::<f64>()
                        .ok()
                        .map(|v| v / 100.0)
                }),
        )
        .on_hover_text(hover);
    if response.changed() {
        set(setter, param, value);
    }
}

impl StepSequencerEditor {
    /// The lanes with their lengths. Click a lane to edit it in the large editor.
    fn lane_list(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        params: &StepSequencerParams,
        pattern: usize,
    ) {
        ui.painter().rect_filled(rect, 6.0, PANEL);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(10.0)));
        let ui = &mut child;
        let bank = &params.bank;
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 6.0);

        ui.horizontal(|ui| {
            ui.add_sized(
                [86.0, 22.0],
                egui::Label::new(RichText::new("ALL LANES").size(11.0).color(LABEL)),
            );
            let mut length = bank.length(pattern, Lane::On) as i32;
            let response = ui
                .add(
                    egui::DragValue::new(&mut length)
                        .range(1..=MAX_STEPS as i32)
                        .speed(0.1)
                        .suffix(" steps"),
                )
                .on_hover_text("Sets every lane to this many steps");
            if response.changed() {
                for lane in Lane::ALL {
                    bank.set_length(pattern, lane, length as usize);
                }
            }
        });
        ui.add_space(4.0);
        label(ui, "LANE · LENGTH");
        for lane in Lane::ALL {
            ui.horizontal(|ui| {
                let editable = VALUE_LANES.contains(&lane);
                let selected = self.selected == lane;
                let text = RichText::new(lane.name()).color(if editable || lane.is_switch() { TEXT } else { DIM });
                let response = ui.add_sized([86.0, 24.0], egui::Button::selectable(selected, text));
                if response.on_hover_text(lane_help(lane)).clicked() {
                    self.selected = lane;
                }
                let mut length = bank.length(pattern, lane) as i32;
                if ui
                    .add(egui::DragValue::new(&mut length).range(1..=MAX_STEPS as i32).speed(0.1))
                    .on_hover_text("How many steps this lane plays before it starts again. Lanes of different lengths drift apart, so the pattern takes longer to repeat")
                    .changed()
                {
                    bank.set_length(pattern, lane, length as usize);
                }
            });
        }
    }

    /// The steps row, the selected lane as bars, and the tie row, with the playheads.
    fn grid(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        params: &StepSequencerParams,
        shared: &Shared,
        pattern: usize,
    ) {
        ui.painter().rect_filled(rect, 6.0, PANEL);
        let bank = &params.bank;
        let data = bank.load(pattern);
        let columns = Lane::ALL
            .iter()
            .map(|&l| data.length(l))
            .max()
            .unwrap_or(16);
        let inner = rect.shrink(10.0);
        let label_width = 64.0;
        let cells = Rect::from_min_max(
            Pos2::new(inner.left() + label_width, inner.top()),
            inner.max,
        );
        let column_width = cells.width() / columns as f32;

        // Step numbers.
        let numbers = Rect::from_min_size(cells.min, Vec2::new(cells.width(), 16.0));
        for step in 0..columns {
            if step % 4 == 0 || column_width > 22.0 {
                ui.painter().text(
                    Pos2::new(
                        numbers.left() + column_width * (step as f32 + 0.5),
                        numbers.center().y,
                    ),
                    Align2::CENTER_CENTER,
                    (step + 1).to_string(),
                    FontId::proportional(10.0),
                    if step % 4 == 0 { LABEL } else { DIM },
                );
            }
        }

        let steps_row = Rect::from_min_max(
            Pos2::new(cells.left(), numbers.bottom() + 4.0),
            Pos2::new(cells.right(), numbers.bottom() + 44.0),
        );
        let tie_row = Rect::from_min_max(Pos2::new(cells.left(), cells.bottom() - 24.0), cells.max);
        let value_area = Rect::from_min_max(
            Pos2::new(cells.left(), steps_row.bottom() + 10.0),
            Pos2::new(cells.right(), tie_row.top() - 10.0),
        );
        let value_lane = if VALUE_LANES.contains(&self.selected) {
            self.selected
        } else {
            Lane::Pitch
        };

        let row_label = |ui: &mut egui::Ui, row: Rect, text: &str| {
            ui.painter().text(
                Pos2::new(inner.left(), row.center().y),
                Align2::LEFT_CENTER,
                text,
                FontId::proportional(12.0),
                LABEL,
            );
        };
        row_label(ui, steps_row, "Steps");
        row_label(ui, tie_row, "Tie");
        row_label(ui, value_area, value_lane.name());

        let playhead = |lane: Lane| shared.playheads[lane.index()].load(Ordering::Relaxed);
        switch_row(
            ui,
            bank,
            &data,
            pattern,
            Lane::On,
            steps_row,
            columns,
            playhead(Lane::On),
        );
        switch_row(
            ui,
            bank,
            &data,
            pattern,
            Lane::Tie,
            tie_row,
            columns,
            playhead(Lane::Tie),
        );
        value_row(
            ui,
            bank,
            &data,
            pattern,
            value_lane,
            value_area,
            columns,
            playhead(value_lane),
        );
        if value_lane == Lane::Pitch {
            // The note each step plays, under the bars, when there's room.
            if column_width > 26.0 {
                let root = params.root.value();
                let scale = params.scale.value();
                for step in 0..data.length(Lane::Pitch) {
                    let note = scale.quantize(
                        root,
                        root + crate::pattern::raw_to_pitch(data.get(Lane::Pitch, step)),
                    );
                    ui.painter().text(
                        Pos2::new(
                            value_area.left() + column_width * (step as f32 + 0.5),
                            value_area.bottom() - 2.0,
                        ),
                        Align2::CENTER_BOTTOM,
                        notes::note_name(note),
                        FontId::proportional(10.0),
                        LABEL,
                    );
                }
            }
        }
    }

    /// Randomize, clear and shift for the selected lane, or for every lane.
    fn tools(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        params: &StepSequencerParams,
        pattern: usize,
    ) {
        ui.painter().rect_filled(rect, 6.0, PANEL);
        let mut child =
            ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(10.0, 7.0))));
        let ui = &mut child;
        let bank = &params.bank;
        ui.horizontal(|ui| {
            let target = if self.all_lanes {
                "every lane".to_owned()
            } else {
                self.selected.name().to_owned()
            };
            label(ui, "TOOLS FOR");
            ui.label(RichText::new(&target).color(ACCENT));
            ui.add_space(8.0);
            let lanes: Vec<Lane> = if self.all_lanes {
                Lane::ALL.to_vec()
            } else {
                vec![self.selected]
            };
            let mut data = bank.load(pattern);
            let mut changed = false;
            if ui
                .button("🎲 Randomize")
                .on_hover_text(
                    "Fills the lane with random values that suit it, pitches in the scale",
                )
                .clicked()
            {
                for &lane in &lanes {
                    tools::randomize(&mut data, lane, params.scale.value(), &mut self.rng);
                }
                changed = true;
            }
            if ui
                .button("Clear")
                .on_hover_text("Puts every step of the lane back to its default")
                .clicked()
            {
                for &lane in &lanes {
                    tools::clear(&mut data, lane);
                }
                changed = true;
            }
            if ui
                .button("◀ Shift")
                .on_hover_text("Moves every step one earlier, the first wrapping to the end")
                .clicked()
            {
                for &lane in &lanes {
                    tools::shift(&mut data, lane, -1);
                }
                changed = true;
            }
            if ui
                .button("Shift ▶")
                .on_hover_text("Moves every step one later, the last wrapping to the start")
                .clicked()
            {
                for &lane in &lanes {
                    tools::shift(&mut data, lane, 1);
                }
                changed = true;
            }
            if changed {
                bank.store(pattern, &data);
            }
            ui.add_space(8.0);
            ui.checkbox(&mut self.all_lanes, "All lanes");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new("Click or drag across steps to draw. Right-click resets a step.")
                        .size(11.0)
                        .color(DIM),
                );
            });
        });
    }
}

fn lane_help(lane: Lane) -> &'static str {
    match lane {
        Lane::On => "Which steps play a note",
        Lane::Pitch => "Semitones above or below the root, snapped to the scale",
        Lane::Velocity => "How hard each note plays, 1 to 127",
        Lane::Gate => "How long each note lasts, as a share of its step",
        Lane::Probability => "The chance that a step plays. The Seed decides, so it plays the same way every time",
        Lane::Ratchet => "Repeats the note up to 8 times within its step",
        Lane::Tie => "Holds the note into the next step. The same note carries on; a different one slides in legato",
    }
}

fn step_at(rect: Rect, columns: usize, pos: Pos2) -> usize {
    (((pos.x - rect.left()) / rect.width() * columns as f32)
        .floor()
        .max(0.0) as usize)
        .min(columns - 1)
}

fn cell_rect(rect: Rect, columns: usize, step: usize) -> Rect {
    let width = rect.width() / columns as f32;
    Rect::from_min_size(
        Pos2::new(rect.left() + width * step as f32, rect.top()),
        Vec2::new(width, rect.height()),
    )
    .shrink2(Vec2::new(if width > 12.0 { 1.5 } else { 0.5 }, 0.0))
}

fn cell_fill(step: usize, length: usize) -> Color32 {
    if step >= length {
        OUTSIDE
    } else if step.is_multiple_of(4) {
        CELL_BEAT
    } else {
        CELL
    }
}

/// A row of on/off steps. Drag across to paint the value of the first step clicked, flipped.
#[allow(clippy::too_many_arguments)]
fn switch_row(
    ui: &mut egui::Ui,
    bank: &crate::pattern::PatternBank,
    data: &PatternData,
    pattern: usize,
    lane: Lane,
    rect: Rect,
    columns: usize,
    playhead: i32,
) {
    let length = data.length(lane);
    let id = ui.scope_id().with(("switch", lane.index()));
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let pressed = ui.input(|i| i.pointer.primary_pressed());
    if let Some(pos) = response
        .interact_pointer_pos()
        .filter(|_| response.is_pointer_button_down_on())
    {
        let step = step_at(rect, columns, pos);
        if step < length {
            if pressed {
                // The first step clicked decides whether the drag turns steps on or off.
                let target = u8::from(data.get(lane, step) == 0);
                ui.data_mut(|d| d.insert_temp(id, target));
            }
            if let Some(target) = ui.data(|d| d.get_temp::<u8>(id)) {
                bank.set(pattern, lane, step, target);
            }
        }
    } else {
        ui.data_mut(|d| d.remove::<u8>(id));
    }

    let painter = ui.painter_at(rect);
    for step in 0..columns {
        let cell = cell_rect(rect, columns, step);
        let on = step < length && data.get(lane, step) != 0;
        let fill = if on {
            if lane == Lane::Tie {
                DOWN
            } else {
                ACCENT
            }
        } else {
            cell_fill(step, length)
        };
        if lane == Lane::Tie {
            painter.rect_filled(cell, 3.0, cell_fill(step, length));
        } else {
            painter.rect_filled(cell, 3.0, fill);
        }
        if step as i32 == playhead {
            painter.rect_stroke(
                cell_rect(rect, columns, step),
                3.0,
                Stroke::new(2.0, PLAYHEAD),
                egui::StrokeKind::Inside,
            );
        }
    }
    if lane == Lane::Tie {
        // Ties on top of the cells, as bars from a step into the next, like ties in a score.
        for step in 0..length.min(columns) {
            if data.get(lane, step) != 0 {
                let cell = cell_rect(rect, columns, step);
                let bar = Rect::from_x_y_ranges(
                    cell.center().x..=cell.center().x + cell.width() + 3.0,
                    cell.center().y - 4.0..=cell.center().y + 4.0,
                );
                painter.rect_filled(bar, 4.0, DOWN);
            }
        }
    }
}

/// The selected lane as bars. Click or drag to set values; right-click resets a step.
#[allow(clippy::too_many_arguments)]
fn value_row(
    ui: &mut egui::Ui,
    bank: &crate::pattern::PatternBank,
    data: &PatternData,
    pattern: usize,
    lane: Lane,
    rect: Rect,
    columns: usize,
    playhead: i32,
) {
    let length = data.length(lane);
    let (min, max) = lane.range();
    let id = ui.scope_id().with(("values", lane.index()));
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let value_at = |y: f32| {
        let t = ((rect.bottom() - y) / rect.height()).clamp(0.0, 1.0);
        (min as f32 + t * (max - min) as f32).round() as u8
    };
    if let Some(pos) = response.interact_pointer_pos() {
        let step = step_at(rect, columns, pos);
        if step < length
            && response.is_pointer_button_down_on()
            && ui.input(|i| i.pointer.primary_down())
        {
            bank.set(pattern, lane, step, value_at(pos.y));
        }
    }
    if response.secondary_clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            let step = step_at(rect, columns, pos);
            bank.set(pattern, lane, step, lane.default_value());
        }
    }
    let hovered = response.hover_pos().map(|pos| step_at(rect, columns, pos));

    let painter = ui.painter_at(rect);
    let y_of = |raw: u8| rect.bottom() - (raw - min) as f32 / (max - min) as f32 * rect.height();
    let zero = if lane == Lane::Pitch {
        y_of(crate::pattern::pitch_to_raw(0))
    } else {
        rect.bottom()
    };
    for step in 0..columns {
        let cell = cell_rect(rect, columns, step);
        painter.rect_filled(cell, 3.0, cell_fill(step, length));
        if step >= length {
            continue;
        }
        let raw = data.get(lane, step);
        let y = y_of(raw);
        let bar = Rect::from_x_y_ranges(
            cell.x_range(),
            y.min(zero)..=y.max(zero).max(y.min(zero) + 2.0),
        );
        let color = if lane == Lane::Pitch && crate::pattern::raw_to_pitch(raw) < 0 {
            DOWN
        } else {
            ACCENT
        };
        let active =
            data.get(Lane::On, step % data.length(Lane::On).max(1)) != 0 || lane != Lane::Pitch;
        painter.rect_filled(
            bar,
            2.0,
            if active {
                color
            } else {
                color.gamma_multiply(0.45)
            },
        );
        if step as i32 == playhead {
            painter.rect_stroke(
                cell,
                3.0,
                Stroke::new(2.0, PLAYHEAD),
                egui::StrokeKind::Inside,
            );
        }
        if cell.width() > 26.0 || hovered == Some(step) {
            painter.text(
                Pos2::new(cell.center().x, rect.top() + 4.0),
                Align2::CENTER_TOP,
                lane.format(raw),
                FontId::proportional(11.0),
                if hovered == Some(step) { TEXT } else { LABEL },
            );
        }
    }
    if lane == Lane::Pitch {
        painter.line_segment(
            [Pos2::new(rect.left(), zero), Pos2::new(rect.right(), zero)],
            Stroke::new(1.0, DIM),
        );
    }
}
