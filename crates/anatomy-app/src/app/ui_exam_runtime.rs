//! Left-side panel shown while an exam session is running: question prompt,
//! timers, feedback, results and the wrong-answer review list.

use super::App;
use crate::exam::{Phase, QResult, Question};
use crate::exam_grader;
use crate::icons::Icon;
use crate::store::ExamKind;
use crate::theme::{self, tr};
use crate::tree;
use anatomy_core::Lang;
use anatomy_grader::GradeVerdict;
use eframe::egui::{self, Align, Color32, Key, Layout, RichText, ScrollArea, Stroke, TextEdit, Vec2};

#[derive(Clone, Copy, PartialEq, Eq)]
enum RtAct {
    None,
    Submit,
    Next,
    Review,
    Exit,
}

fn fmt_time(secs: f32) -> String {
    let s = secs.max(0.0).ceil() as u32;
    format!("{:02}:{:02}", s / 60, s % 60)
}

fn status_line(ui: &mut egui::Ui, label: &str, value: &str, color: Color32) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(
            RichText::new(label)
                .size(theme::FONT_META)
                .color(theme::TEXT_DIM),
        );
        ui.label(
            RichText::new(value)
                .size(theme::FONT_META)
                .strong()
                .family(theme::semibold_family())
                .color(color),
        );
    });
}

impl App {
    pub fn ui_exam_panel(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        let Some(data) = self.data.as_ref() else {
            return;
        };
        let anatomy = data.anatomy();
        let selected = self.scene.selected;
        let Some(runtime) = self.exam.as_mut() else {
            return;
        };
        let s = &runtime.session;
        let draft = &mut runtime.draft;
        let selected_choice = &mut runtime.selected_choice;
        let phase = s.phase;
        let total = s.total_questions();
        let index = s.index;
        let mut act = RtAct::None;

        ui.vertical(|ui| {
            // ---- header -------------------------------------------------
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr(lang, "Exam", "Kiểm tra"))
                        .size(theme::FONT_TITLE)
                        .strong().family(theme::semibold_family())
                        .color(theme::ACCENT),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if phase == Phase::Finished {
                        let pct = if total > 0 {
                            s.correct_count() as f32 / total as f32 * 100.0
                        } else {
                            0.0
                        };
                        ui.label(
                            RichText::new(format!("{:.0}%", pct))
                                .size(theme::FONT_TITLE)
                                .strong().family(theme::semibold_family())
                                .color(theme::ACCENT_SOFT),
                        );
                    } else {
                        ui.label(
                            RichText::new(format!(
                                "{}: {} / {}",
                                tr(lang, "Correct", "Đúng"),
                                s.correct_count(),
                                s.results.len()
                            ))
                            .size(theme::FONT_META)
                            .color(theme::TEXT_DIM),
                        );
                    }
                });
            });

            // ---- global timer -------------------------------------------
            if phase != Phase::Finished {
                if let Some(rem) = s.total_remaining {
                    let started = s.started_total_seconds.unwrap_or(1.0).max(1.0);
                    let frac = (rem / started).clamp(0.0, 1.0);
                    let color = if frac < 0.15 {
                        theme::ERR_COLOR
                    } else if frac < 0.35 {
                        theme::ACCENT
                    } else {
                        theme::INFO_COLOR
                    };
                    ui.add_space(2.0);
                    ui.add(
                        egui::ProgressBar::new(frac)
                            .desired_width(ui.available_width())
                            .fill(color)
                            .text(format!(
                                "{}  {}",
                                tr(lang, "Time left", "Còn lại"),
                                fmt_time(rem)
                            )),
                    );
                }
                if s.config.timer_mode == crate::store::TimerMode::PerQuestion {
                    let total_q = s.config.per_question_seconds.max(1) as f32;
                    let rem = s.q_remaining.max(0.0);
                    let frac = (rem / total_q).clamp(0.0, 1.0);
                    let color = if frac < 0.25 {
                        theme::ERR_COLOR
                    } else {
                        theme::ACCENT
                    };
                    if phase == Phase::Answering {
                        ui.add_space(2.0);
                        ui.add(
                            egui::ProgressBar::new(frac)
                                .desired_width(ui.available_width())
                                .fill(color)
                                .text(format!(
                                    "{}  {}",
                                    tr(lang, "Time left", "Còn lại"),
                                    fmt_time(rem)
                                )),
                        );
                    }
                }
            }

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);

            match phase {
                Phase::Answering => {
                    let Some(question) = s.current() else {
                        return;
                    };
                    ui.label(
                        RichText::new(format!(
                            "{} {} / {}",
                            tr(lang, "Question", "Câu"),
                            index + 1,
                            total
                        ))
                        .size(theme::FONT_META)
                        .strong().family(theme::semibold_family())
                        .color(theme::TEXT_DIM),
                    );
                    ui.add_space(4.0);

                    let ready;
                    let kind = s.config.kind;
                    match question {
                        Question::Structure { target, options } => match kind {
                            ExamKind::Locate => {
                                let name = anatomy.structure_name(*target, lang);
                                ui.label(
                                    RichText::new(tr(lang, "Find and select:", "Tìm và chọn:"))
                                        .size(theme::FONT_BODY)
                                        .color(theme::TEXT_DIM),
                                );
                                ui.add_space(2.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(name)
                                            .size(theme::FONT_DISPLAY)
                                            .strong().family(theme::semibold_family())
                                            .color(theme::ACCENT_SOFT),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(6.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(tr(
                                            lang,
                                            "Click the matching structure in the 3D viewport, then submit. Double-click is disabled during the exam.",
                                            "Nhấp cấu trúc tương ứng trong khung 3D rồi nộp. Nhấp đúp bị tắt trong khi thi.",
                                        ))
                                        .size(theme::FONT_META)
                                        .color(theme::TEXT_DIM),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(8.0);
                                theme::card_frame()
                                    .inner_margin(egui::Margin::same(10))
                                    .show(ui, |ui| {
                                        match selected {
                                            Some(_) => {
                                                ui.label(
                                                    RichText::new(tr(
                                                        lang,
                                                        "Structure selected — ready to submit",
                                                        "Đã chọn cấu trúc — sẵn sàng nộp",
                                                    ))
                                                    .size(theme::FONT_META)
                                                    .strong().family(theme::semibold_family())
                                                    .color(theme::ACCENT_SOFT),
                                                );
                                            }
                                            None => {
                                                ui.label(
                                                    RichText::new(tr(
                                                        lang,
                                                        "Nothing selected yet — click a structure in the viewport.",
                                                        "Chưa chọn gì — hãy nhấp một cấu trúc trong khung 3D.",
                                                    ))
                                                    .size(theme::FONT_META)
                                                    .color(theme::TEXT_DIM),
                                                );
                                            }
                                        }
                                    });
                                ready = selected.is_some();
                            }
                            ExamKind::Writing => {
                                ui.label(
                                    RichText::new(tr(
                                        lang,
                                        "Name the highlighted structure:",
                                        "Đặt tên cấu trúc đang được tô sáng:",
                                    ))
                                    .size(theme::FONT_BODY)
                                    .color(theme::TEXT_DIM),
                                );
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(tr(
                                            lang,
                                            "The target glows in the 3D viewport. Use Knife (K) to hide blocking structures, then type its name in English or Vietnamese.",
                                            "Cấu trúc cần tìm phát sáng trong khung 3D. Dùng Dao mổ (K) để ẩn các cấu trúc che khuất, rồi nhập tên bằng tiếng Anh hoặc tiếng Việt.",
                                        ))
                                        .size(theme::FONT_META)
                                        .color(theme::TEXT_DIM),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(8.0);
                                let resp = ui.add(
                                    TextEdit::singleline(draft)
                                        .hint_text(tr(
                                            lang,
                                            "Type the structure name (English or Vietnamese)…",
                                            "Nhập tên cấu trúc (tiếng Anh hoặc tiếng Việt)…",
                                        ))
                                        .desired_width(f32::INFINITY),
                                );
                                crate::android_ime::note_focus(ui.ctx(), &resp, draft);
                                ready = !draft.trim().is_empty();
                                if ready
                                    && resp.lost_focus()
                                    && ui.input(|i| i.key_pressed(Key::Enter))
                                {
                                    act = RtAct::Submit;
                                }
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(if s.config.strict_writing {
                                        tr(
                                            lang,
                                            "Strict grading: only an exact answer counts.",
                                            "Chấm nghiêm ngặt: chỉ đáp án chính xác mới tính đúng.",
                                        )
                                    } else {
                                        tr(
                                            lang,
                                            "Standard grading: minor warnings are accepted and count as correct.",
                                            "Chấm tiêu chuẩn: lỗi nhỏ được chấp nhận kèm cảnh báo và vẫn tính đúng.",
                                        )
                                    })
                                    .size(theme::FONT_MICRO)
                                    .color(theme::TEXT_DIM),
                                );
                            }
                            ExamKind::MultipleChoice => {
                                ui.label(
                                    RichText::new(tr(
                                        lang,
                                        "Choose the highlighted structure:",
                                        "Chọn cấu trúc đang được tô sáng:",
                                    ))
                                    .size(theme::FONT_BODY)
                                    .color(theme::TEXT_DIM),
                                );
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(tr(
                                            lang,
                                            "The target glows in the 3D viewport. Use Knife (K) to hide blocking structures, then pick the correct name out of five choices.",
                                            "Cấu trúc cần tìm phát sáng trong khung 3D. Dùng Dao mổ (K) để ẩn các cấu trúc che khuất, rồi chọn tên đúng trong năm lựa chọn.",
                                        ))
                                        .size(theme::FONT_META)
                                        .color(theme::TEXT_DIM),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(8.0);
                                for &opt in options {
                                    let on = *selected_choice == Some(opt);
                                    let name = anatomy.structure_name(opt, lang);
                                    let btn = egui::Button::new(
                                        RichText::new(name).size(theme::FONT_BODY),
                                    )
                                    .selected(on)
                                    .min_size(Vec2::new(ui.available_width(), 34.0));
                                    if ui.add(btn).clicked() {
                                        *selected_choice = Some(opt);
                                    }
                                }
                                ready = selected_choice.is_some();
                            }
                        },
                        Question::Landmark { name, .. } => {
                            ui.label(
                                RichText::new(tr(lang, "Place a dot on:", "Đặt điểm lên:"))
                                    .size(theme::FONT_BODY)
                                    .color(theme::TEXT_DIM),
                            );
                            ui.add_space(2.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(name.clone())
                                        .size(theme::FONT_DISPLAY)
                                        .strong().family(theme::semibold_family())
                                        .color(theme::ACCENT_SOFT),
                                )
                                .wrap(),
                            );
                            ui.add_space(6.0);
                            let tol_cm = anatomy.body_height_m * s.config.penalty_ratio * 100.0;
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!(
                                        "{} {:.0} cm ({:.1}% {}) {} {}",
                                        tr(
                                            lang,
                                            "Click the surface at this landmark. Any dot within",
                                            "Nhấp lên bề mặt tại điểm mốc này. Điểm đặt trong phạm vi"
                                        ),
                                        tol_cm,
                                        s.config.penalty_ratio * 100.0,
                                        tr(lang, "of body height", "chiều cao cơ thể"),
                                        tr(lang, "counts as correct.", "được tính là đúng."),
                                        tr(
                                            lang,
                                            "Click again to move the dot.",
                                            "Nhấp lại để di chuyển điểm."
                                        ),
                                    ))
                                    .size(theme::FONT_META)
                                    .color(theme::TEXT_DIM),
                                )
                                .wrap(),
                            );
                            ui.add_space(8.0);
                            theme::card_frame()
                                .inner_margin(egui::Margin::same(10))
                                .show(ui, |ui| {
                                    if s.chosen_point.is_some() {
                                        status_line(
                                            ui,
                                            tr(lang, "Dot placed:", "Đã đặt điểm:"),
                                            tr(lang, "ready to submit", "sẵn sàng nộp"),
                                            theme::OK_COLOR,
                                        );
                                    } else {
                                        ui.label(
                                            RichText::new(tr(
                                                lang,
                                                "No dot placed yet — click the surface in the viewport.",
                                                "Chưa đặt điểm — hãy nhấp lên bề mặt trong khung 3D.",
                                            ))
                                            .size(theme::FONT_META)
                                            .color(theme::TEXT_DIM),
                                        );
                                    }
                                });
                            ready = s.chosen_point.is_some();
                        }
                    }

                    ui.add_space(12.0);
                    let btn = theme::primary_button(
                        RichText::new(format!(
                            "{}  (Enter)",
                            tr(lang, "Submit answer", "Nộp câu trả lời")
                        ))
                        .strong().family(theme::semibold_family())
                        .size(theme::FONT_BODY)
                        .color(theme::ON_ACCENT),
                    );
                    if ui
                        .add_enabled(ready, btn)
                        .on_hover_text(tr(
                            lang,
                            "Submit the current selection / dot and see the result.",
                            "Nộp lựa chọn / điểm hiện tại và xem kết quả.",
                        ))
                        .clicked()
                    {
                        act = RtAct::Submit;
                    }
                    ui.add_space(8.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(tr(
                                lang,
                                "Use the Systems list below to show / hide a whole system. Knife (K): while answering you may hide a blocking structure (Ctrl+Z undo, Ctrl+Y / Ctrl+Shift+Z redo). On the next question, visible systems reset while hidden systems stay untouched.",
                                "Dùng danh sách Hệ cơ quan bên dưới để hiện / ẩn cả hệ. Dao mổ (K): khi trả lời, bạn có thể ẩn cấu trúc che khuất (Ctrl+Z hoàn tác, Ctrl+Y / Ctrl+Shift+Z làm lại). Ở câu tiếp theo, hệ đang hiện được đặt lại còn hệ đang ẩn giữ nguyên.",
                            ))
                            .size(theme::FONT_MICRO)
                            .color(theme::TEXT_DIM),
                        )
                        .wrap(),
                    );
                    let _ = ready;
                }
                Phase::Feedback => {
                    let Some(res) = s.results.last() else {
                        return;
                    };
                    let is_last = index + 1 >= total;
                    let accepted_warning = res
                        .grade
                        .as_ref()
                        .is_some_and(|g| g.verdict == GradeVerdict::AcceptedWithWarning);
                    let (title, color) = if res.correct && accepted_warning {
                        (
                            tr(lang, "Accepted with warning", "Chấp nhận kèm cảnh báo"),
                            theme::FOCUS_COLOR,
                        )
                    } else if res.correct {
                        (tr(lang, "Correct", "Chính xác"), theme::OK_COLOR)
                    } else if res.timed_out {
                        (tr(lang, "Time's up", "Hết giờ"), theme::ERR_COLOR)
                    } else {
                        (tr(lang, "Incorrect", "Chưa đúng"), theme::ERR_COLOR)
                    };
                    theme::card_frame()
                        .stroke(Stroke::new(theme::BORDER_W, color))
                        .inner_margin(egui::Margin::same(14))
                        .show(ui, |ui| {
                            ui.label(RichText::new(title).size(theme::FONT_DISPLAY).strong().family(theme::semibold_family()).color(color));
                            ui.add_space(6.0);
                            ui.add(egui::Label::new(feedback_detail(anatomy, lang, s.config.penalty_ratio, res)).wrap());
                        });

                    ui.add_space(12.0);
                    let label = if is_last {
                        tr(lang, "See results", "Xem kết quả")
                    } else {
                        tr(lang, "Next question", "Câu tiếp theo")
                    };
                    let btn = theme::primary_button(
                        RichText::new(format!("{label}  (Enter)"))
                            .strong().family(theme::semibold_family())
                            .size(theme::FONT_BODY)
                            .color(theme::ON_ACCENT),
                    );
                    if ui.add(btn).clicked() {
                        act = RtAct::Next;
                    }
                    if !res.correct && matches!(res.question, Question::Structure { .. }) {
                        ui.add_space(6.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(tr(
                                    lang,
                                    "The correct structure is highlighted in the 3D view.",
                                    "Cấu trúc đúng đang được tô sáng trong khung 3D.",
                                ))
                                .size(theme::FONT_MICRO)
                                .color(theme::TEXT_DIM),
                            )
                            .wrap(),
                        );
                    }
                    ui.add_space(6.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(tr(
                                lang,
                                "Knife (K) is available now: click structures to hide them and inspect the highlighted answer. Use the Systems list to hide whole systems. Ctrl+Z undo · Ctrl+Y / Ctrl+Shift+Z redo. On the next question, visible systems reset while hidden systems stay untouched.",
                                "Dao mổ (K) đã dùng được: nhấp cấu trúc để ẩn và xem cấu trúc đúng được tô sáng. Dùng danh sách Hệ cơ quan để ẩn cả hệ. Ctrl+Z hoàn tác · Ctrl+Y / Ctrl+Shift+Z làm lại. Ở câu tiếp theo, hệ đang hiện được đặt lại còn hệ đang ẩn giữ nguyên.",
                            ))
                            .size(theme::FONT_MICRO)
                            .color(theme::TEXT_DIM),
                        )
                        .wrap(),
                    );
                }
                Phase::Finished => {
                    let correct = s.correct_count();
                    let pct = if total > 0 {
                        correct as f32 / total as f32 * 100.0
                    } else {
                        0.0
                    };
                    theme::card_frame()
                        .inner_margin(egui::Margin::same(14))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(tr(lang, "Exam finished", "Đã hoàn thành bài kiểm tra"))
                                    .size(theme::FONT_BODY)
                                    .color(theme::TEXT_DIM),
                            );
                            ui.label(
                                RichText::new(format!("{:.0}%", pct))
                                    .size(theme::FONT_HERO)
                                    .strong().family(theme::semibold_family())
                                    .color(if pct >= 80.0 {
                                        theme::OK_COLOR
                                    } else if pct >= 50.0 {
                                        theme::ACCENT
                                    } else {
                                        theme::ERR_COLOR
                                    }),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{} {} / {}",
                                    tr(lang, "Correct answers:", "Số câu đúng:"),
                                    correct,
                                    total
                                ))
                                .size(theme::FONT_BODY)
                                .color(theme::TEXT),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{} {}",
                                    tr(lang, "Time spent:", "Thời gian làm bài:"),
                                    fmt_time(s.elapsed)
                                ))
                                .size(theme::FONT_META)
                                .color(theme::TEXT_DIM),
                            );
                        });

                    let wrong: Vec<&QResult> = s.results.iter().filter(|r| !r.correct).collect();
                    ui.add_space(10.0);
                    if wrong.is_empty() {
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Perfect! There are no wrong answers to review.",
                                "Tuyệt vời! Không có câu sai nào để ôn lại.",
                            ))
                            .size(theme::FONT_BODY)
                            .color(theme::OK_COLOR),
                        );
                    } else {
                        ui.label(
                            RichText::new(format!(
                                "{} ({})",
                                tr(lang, "Wrong answers", "Các câu sai"),
                                wrong.len()
                            ))
                            .size(theme::FONT_BODY)
                            .strong().family(theme::semibold_family())
                            .color(theme::TEXT),
                        );
                        ui.add_space(2.0);
                        let avail = ui.available_height();
                        ScrollArea::vertical()
                            .id_salt("wrong_list")
                            .max_height((avail - 64.0).max(120.0))
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 6.0;
                                for (k, res) in wrong.iter().enumerate() {
                                    wrong_card(ui, lang, anatomy, s.config.penalty_ratio, k + 1, res);
                                }
                            });
                    }

                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        if !wrong.is_empty() {
                            let label = if lang == Lang::Vi {
                                format!("Ôn lại {} câu sai", wrong.len())
                            } else {
                                format!("Review {} wrong question(s)", wrong.len())
                            };
                            let btn = theme::primary_button(
                                RichText::new(label)
                                    .strong().family(theme::semibold_family())
                                    .color(theme::ON_ACCENT),
                            );
                            if ui
                                .add(btn)
                                .on_hover_text(tr(
                                    lang,
                                    "Start a new exam session containing only these wrong questions.",
                                    "Bắt đầu phiên thi mới chỉ gồm các câu sai này.",
                                ))
                                .clicked()
                            {
                                act = RtAct::Review;
                            }
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(tr(lang, "Back to study", "Quay lại học"))
                                        .color(theme::TEXT),
                                )
                                .min_size(Vec2::new(0.0, 32.0)),
                            )
                            .clicked()
                        {
                            act = RtAct::Exit;
                        }
                    });
                }
            }

            if matches!(phase, Phase::Answering | Phase::Feedback) {
                ui.add_space(10.0);
                if cfg!(target_os = "android") {
                    ui.add(
                        egui::Label::new(
                            RichText::new(tr(
                                lang,
                                "Touch controls: tap a tool above, tap structures to hide them, and use the Undo / Redo buttons in the 3D view corner. Submit / Next buttons are on this panel.",
                                "Điều khiển cảm ứng: chạm công cụ ở trên, chạm cấu trúc để ẩn, dùng nút Hoàn tác / Làm lại ở góc khung 3D. Nút Nộp câu trả lời / Câu tiếp theo nằm trên bảng này.",
                            ))
                            .size(theme::FONT_MICRO)
                            .color(theme::TEXT_DIM),
                        )
                        .wrap(),
                    );
                    ui.add_space(6.0);
                }
                exam_systems_panel(
                    ui,
                    lang,
                    anatomy,
                    &mut self.scene,
                    &mut self.exam_systems_open,
                );
            }
        });

        match act {
            RtAct::None => {}
            RtAct::Submit => self.submit_answer(false),
            RtAct::Next => self.advance_question(),
            RtAct::Review => self.review_wrong(),
            RtAct::Exit => self.exit_exam(),
        }
    }
}

/// Compact exam-only list of whole systems with eye toggles. Deliberately
/// exposes no per-structure controls.
fn exam_systems_panel(
    ui: &mut egui::Ui,
    lang: Lang,
    anatomy: &anatomy_core::Anatomy,
    scene: &mut anatomy_core::SceneState,
    open: &mut bool,
) {
    let vis_counts = tree::visibility_counts(anatomy, scene);
    let systems: Vec<(u32, String, usize, usize)> = anatomy
        .roots
        .iter()
        .filter_map(|&root| {
            anatomy.nodes.get(root as usize)?;
            let (vis, total) = vis_counts.get(root as usize).copied().unwrap_or((0, 0));
            Some((root, anatomy.node_name(root, lang), vis, total))
        })
        .collect();
    let hidden_count = systems
        .iter()
        .filter(|(_, _, vis, total)| *total > 0 && *vis == 0)
        .count();
    let label = if hidden_count > 0 {
        format!(
            "{} · {} {}",
            tr(lang, "Systems", "Hệ cơ quan"),
            hidden_count,
            tr(lang, "hidden", "đang ẩn")
        )
    } else {
        tr(lang, "Systems", "Hệ cơ quan").to_owned()
    };
    if theme::ghost_button(ui, Some(Icon::Eye), &label, *open, true)
        .on_hover_text(tr(
            lang,
            "Show / hide whole systems (not individual structures)",
            "Hiện / ẩn cả hệ cơ quan (không ẩn từng cấu trúc)",
        ))
        .clicked()
    {
        *open = !*open;
    }
    if !*open || systems.is_empty() {
        return;
    }
    ui.add_space(2.0);
    let mut toggle: Option<(u32, bool)> = None;
    let max_h = ui.available_height().clamp(96.0, 220.0);
    ScrollArea::vertical()
        .id_salt("exam_systems")
        .max_height(max_h)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for (root, name, vis, total) in &systems {
                let fully_visible = *total > 0 && *vis == *total;
                let state_icon = if *total == 0 || *vis == 0 {
                    Icon::EyeOff
                } else if fully_visible {
                    Icon::Eye
                } else {
                    Icon::CircleHalf
                };
                let gc = if *total == 0 || *vis == 0 {
                    theme::TEXT_FAINT
                } else if fully_visible {
                    theme::TEXT_DIM
                } else {
                    theme::INFO_COLOR
                };
                ui.horizontal(|ui| {
                    if theme::icon_button(ui, state_icon, 24.0, gc, false, true)
                        .on_hover_text(tr(
                            lang,
                            "Click to show / hide this system",
                            "Nhấp để hiện / ẩn hệ này",
                        ))
                        .clicked()
                    {
                        toggle = Some((*root, *vis != *total));
                    }
                    let name_w = (ui.available_width() - 54.0).max(40.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(name_w, 20.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(name)
                                        .size(theme::FONT_META)
                                        .color(theme::TEXT),
                                )
                                .truncate(),
                            );
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{vis}/{total}"))
                                .size(theme::FONT_MICRO)
                                .family(egui::FontFamily::Monospace)
                                .color(gc),
                        );
                    });
                });
            }
        });
    if let Some((root, vis)) = toggle {
        scene.set_node_visible(anatomy, root, vis);
    }
}

/// One-line-ish description used in the feedback card.
fn feedback_detail(
    anatomy: &anatomy_core::Anatomy,
    lang: Lang,
    penalty_ratio: f32,
    res: &QResult,
) -> RichText {
    let text = match &res.question {
        Question::Structure { target, .. } => {
            let target_name = anatomy.structure_name(*target, lang);
            let mut lines = vec![format!(
                "{} {}",
                tr(lang, "The structure is:", "Cấu trúc đúng là:"),
                target_name
            )];
            if let Some(grade) = &res.grade {
                match res.typed.as_deref().map(str::trim) {
                    Some(t) if !t.is_empty() => lines.push(format!(
                        "{} \"{}\"",
                        tr(lang, "Your answer:", "Bạn đã viết:"),
                        t
                    )),
                    _ => lines.push(
                        tr(
                            lang,
                            "You did not type an answer.",
                            "Bạn chưa nhập câu trả lời.",
                        )
                        .to_owned(),
                    ),
                }
                let suggestion_names: Vec<String> = grade
                    .suggestions
                    .iter()
                    .filter_map(|slug| {
                        anatomy
                            .structures
                            .iter()
                            .find(|s| s.slug == *slug)
                            .map(|s| anatomy.structure_name(s.id, lang))
                    })
                    .collect();
                lines.push(exam_grader::grade_detail(
                    grade,
                    lang,
                    &suggestion_names,
                ));
            } else if !res.correct {
                match res.chosen {
                    Some(c) => lines.push(format!(
                        "{} {}",
                        tr(lang, "You chose:", "Bạn đã chọn:"),
                        anatomy.structure_name(c, lang)
                    )),
                    None => lines.push(
                        tr(
                            lang,
                            "You did not select any structure.",
                            "Bạn chưa chọn cấu trúc nào.",
                        )
                        .to_owned(),
                    ),
                }
            }
            lines.join("\n")
        }
        Question::Landmark { name, .. } => {
            let mut lines = vec![format!("{} {}", tr(lang, "Landmark:", "Điểm mốc:"), name)];
            let bh = anatomy.body_height_m;
            match res.ratio {
                Some(r) => {
                    lines.push(format!(
                        "{} {:.1} cm ({:.1}% {}); {} {:.1}% (≈ {:.1} cm)",
                        tr(lang, "Your dot is", "Điểm của bạn cách"),
                        r * bh * 100.0,
                        r * 100.0,
                        tr(lang, "of body height", "chiều cao cơ thể"),
                        tr(lang, "allowed:", "cho phép:"),
                        penalty_ratio * 100.0,
                        penalty_ratio * bh * 100.0
                    ));
                }
                None => lines.push(
                    tr(
                        lang,
                        "No dot was placed on the model.",
                        "Bạn chưa đặt điểm nào lên mô hình.",
                    )
                    .to_owned(),
                ),
            }
            lines.join("\n")
        }
    };
    RichText::new(text)
        .size(theme::FONT_BODY)
        .color(theme::TEXT)
}

/// Compact wrong-answer card: question → chosen → answer.
fn wrong_card(
    ui: &mut egui::Ui,
    lang: Lang,
    anatomy: &anatomy_core::Anatomy,
    penalty_ratio: f32,
    n: usize,
    res: &QResult,
) {
    theme::card_frame()
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.label(
                    RichText::new(format!("#{n}"))
                        .size(theme::FONT_META)
                        .strong()
                        .family(theme::semibold_family())
                        .color(theme::ERR_COLOR),
                );
                let q = match &res.question {
                    Question::Structure { target, options } => {
                        let verb = if res.grade.is_some() {
                            tr(lang, "Name:", "Ghi tên:")
                        } else if !options.is_empty() {
                            tr(lang, "Identify:", "Nhận diện:")
                        } else {
                            tr(lang, "Find:", "Tìm:")
                        };
                        format!("{} {}", verb, anatomy.structure_name(*target, lang))
                    }
                    Question::Landmark { name, .. } => {
                        format!("{} {name}", tr(lang, "Place dot:", "Đặt điểm:"))
                    }
                };
                ui.label(
                    RichText::new(q)
                        .size(theme::FONT_META)
                        .strong()
                        .family(theme::semibold_family())
                        .color(theme::TEXT),
                );
            });
            ui.add_space(3.0);
            let (chosen_txt, answer_txt) = match &res.question {
                Question::Structure { target, .. } => {
                    let name = anatomy.structure_name(*target, lang);
                    let chosen = if res.grade.is_some() {
                        match res.typed.as_deref().map(str::trim) {
                            Some(t) if !t.is_empty() => format!("\"{t}\""),
                            _ => tr(lang, "— nothing —", "— không nhập —").to_owned(),
                        }
                    } else {
                        match res.chosen {
                            Some(c) => anatomy.structure_name(c, lang),
                            None => tr(lang, "— nothing —", "— không chọn —").to_owned(),
                        }
                    };
                    (chosen, name)
                }
                Question::Landmark { .. } => {
                    let bh = anatomy.body_height_m;
                    let chosen = match res.ratio {
                        Some(r) => format!("{:.1} cm ({:.1}%)", r * bh * 100.0, r * 100.0),
                        None => tr(lang, "— no dot —", "— không có điểm —").to_owned(),
                    };
                    (
                        chosen,
                        format!(
                            "{} ({:.1}%)",
                            tr(lang, "marked spot", "điểm mốc trên mô hình"),
                            penalty_ratio * 100.0
                        ),
                    )
                }
            };
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let your_label = if res.grade.is_some() {
                    tr(lang, "You wrote", "Bạn viết")
                } else {
                    tr(lang, "Your answer", "Bạn chọn")
                };
                ui.label(
                    RichText::new(format!("{your_label}:"))
                        .size(theme::FONT_MICRO)
                        .color(theme::TEXT_DIM),
                );
                ui.label(
                    RichText::new(chosen_txt)
                        .size(theme::FONT_META)
                        .color(theme::ERR_COLOR),
                );
                ui.label(
                    RichText::new("→")
                        .size(theme::FONT_MICRO)
                        .color(theme::TEXT_DIM),
                );
                ui.label(
                    RichText::new(format!("{}:", tr(lang, "Correct", "Đúng")))
                        .size(theme::FONT_MICRO)
                        .color(theme::TEXT_DIM),
                );
                ui.label(
                    RichText::new(answer_txt)
                        .size(theme::FONT_META)
                        .color(theme::OK_COLOR),
                );
            });
            if let Some(grade) = &res.grade {
                ui.label(
                    RichText::new(exam_grader::reason_text(lang, grade.reason, grade.verdict))
                        .size(theme::FONT_MICRO)
                        .color(theme::ERR_COLOR),
                );
            }
            if res.timed_out {
                ui.label(
                    RichText::new(tr(lang, "(timed out)", "(hết giờ)"))
                        .size(theme::FONT_MICRO)
                        .color(theme::ACCENT),
                );
            }
        });
}
