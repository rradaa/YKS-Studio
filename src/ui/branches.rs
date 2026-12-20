use crate::app::YksStudioApp;
use crate::models::{
    branch_subjects_for, calc_net, fmt_net, parse_quick_branch, subject_label_by_id,
    topics_for, BranchRecord, MistakeEntry, ERROR_TYPES,
};
use crate::ui::theme::{
    card_frame, stat_card, ACCENT, AMBER, BORDER, GREEN, MUTED, ROSE, SURFACE, TEXT,
};
use egui::{Color32, CornerRadius, RichText, Stroke, Ui};
use egui_plot::{Line, Plot, PlotPoints};

pub fn render_branches_tab(app: &mut YksStudioApp, ui: &mut Ui) {
    ui.label(RichText::new("BRANŞ DENEMELERİ").size(10.5).strong().color(MUTED));
    ui.label(RichText::new("Ders bazlı net ve süre takibi").size(24.0).strong().color(TEXT));
    ui.add_space(10.0);

    // 4 Özet Kart
    let total = app.data.branches.len();
    let max_net = app
        .data
        .branches
        .iter()
        .map(|b| b.net)
        .fold(f64::NEG_INFINITY, f64::max);
    let avg_net = if total > 0 {
        app.data.branches.iter().map(|b| b.net).sum::<f64>() / total as f64
    } else {
        0.0
    };
    let last = app.data.branches.iter().max_by(|a, b| a.date.cmp(&b.date));

    ui.columns(4, |cols| {
        stat_card(&mut cols[0], "Toplam branş", &total.to_string(), "kayıtlı çalışma", TEXT);
        stat_card(
            &mut cols[1],
            "En yüksek net",
            &if total > 0 { fmt_net(max_net) } else { "—".into() },
            "kişisel rekor",
            ACCENT,
        );
        stat_card(
            &mut cols[2],
            "Ortalama net",
            &if total > 0 { fmt_net(avg_net) } else { "—".into() },
            "tüm branşlar",
            GREEN,
        );
        stat_card(
            &mut cols[3],
            "Son net",
            &last.map(|b| fmt_net(b.net)).unwrap_or_else(|| "—".into()),
            last.map(|b| subject_label_by_id(&b.subject)).unwrap_or("henüz kayıt yok"),
            AMBER,
        );
    });

    ui.add_space(12.0);

    // 2 Sütun: Sol = Kayıt Formu (Hızlı Girişli), Sağ = Grafik + Geçmiş
    ui.columns(2, |cols| {
        // SOL: Branş Formu
        card_frame().show(&mut cols[0], |ui| {
            ui.horizontal(|ui| {
                let title = if app.branch_form.editing_id.is_some() {
                    "Branş denemesini düzenle"
                } else {
                    "Branş denemesi ekle"
                };
                ui.label(RichText::new(title).size(16.0).strong().color(TEXT));
                if app.branch_form.editing_id.is_some() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("İptal").clicked() {
                            app.reset_branch_form();
                        }
                    });
                }
            });

            ui.add_space(8.0);

            // Hızlı Giriş Kutusu ("32 4" veya "32 4 45")
            egui::Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(99, 102, 241, 22))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(129, 140, 248, 95)))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Hızlı Giriş").size(11.5).strong().color(ACCENT));
                        ui.label(
                            RichText::new("Örn: 32 4 veya 32 4 45 (Doğru Yanlış Süre)")
                                .size(10.5)
                                .color(MUTED),
                        );
                    });
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut app.branch_form.quick_input)
                            .hint_text("32 4  veya  32 4 45")
                            .desired_width(f32::INFINITY),
                    );
                    if resp.changed() {
                        if let Some((c, w, dur)) = parse_quick_branch(&app.branch_form.quick_input) {
                            app.branch_form.correct = c;
                            app.branch_form.wrong = w;
                            if let Some(d) = dur {
                                app.branch_form.duration = d;
                            }
                        }
                    }
                });

            ui.add_space(8.0);

            ui.label(RichText::new("Deneme adı / yayıncı").size(11.0).color(MUTED));
            ui.add(
                egui::TextEdit::singleline(&mut app.branch_form.name)
                    .hint_text("Örn. 3D AYT Matematik")
                    .desired_width(f32::INFINITY),
            );

            ui.add_space(6.0);

            egui::Grid::new("branch_form_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label(RichText::new("Oturum").size(11.5).color(MUTED));
                    egui::ComboBox::from_id_salt("branch_exam_type")
                        .selected_text(app.branch_form.exam_type.to_uppercase())
                        .show_ui(ui, |ui| {
                            if ui.selectable_value(&mut app.branch_form.exam_type, "tyt".into(), "TYT").changed() {
                                let first = branch_subjects_for("tyt")[0];
                                app.branch_form.subject = first.id.to_string();
                                app.branch_form.questions = first.max_questions;
                            }
                            if ui.selectable_value(&mut app.branch_form.exam_type, "ayt".into(), "AYT").changed() {
                                let first = branch_subjects_for("ayt")[0];
                                app.branch_form.subject = first.id.to_string();
                                app.branch_form.questions = first.max_questions;
                            }
                        });
                    ui.end_row();

                    ui.label(RichText::new("Branş").size(11.5).color(MUTED));
                    let subjects = branch_subjects_for(&app.branch_form.exam_type);
                    let cur_label = subjects
                        .iter()
                        .find(|s| s.id == app.branch_form.subject)
                        .map(|s| s.label)
                        .unwrap_or("Branş seç");
                    egui::ComboBox::from_id_salt("branch_subject")
                        .selected_text(cur_label)
                        .show_ui(ui, |ui| {
                            for s in subjects {
                                if ui
                                    .selectable_value(&mut app.branch_form.subject, s.id.to_string(), s.label)
                                    .changed()
                                {
                                    app.branch_form.questions = s.max_questions;
                                }
                            }
                        });
                    ui.end_row();

                    ui.label(RichText::new("Tarih (YYYY-AA-GG)").size(11.5).color(MUTED));
                    ui.text_edit_singleline(&mut app.branch_form.date);
                    ui.end_row();

                    ui.label(RichText::new("Soru sayısı").size(11.5).color(MUTED));
                    ui.add(egui::DragValue::new(&mut app.branch_form.questions).range(1..=100));
                    ui.end_row();

                    ui.label(RichText::new("Süre (dk)").size(11.5).color(MUTED));
                    ui.add(egui::DragValue::new(&mut app.branch_form.duration).range(0..=300));
                    ui.end_row();

                    ui.label(RichText::new("Doğru / Yanlış").size(11.5).color(MUTED));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut app.branch_form.correct).prefix("D: ").range(0..=100));
                        ui.add(egui::DragValue::new(&mut app.branch_form.wrong).prefix("Y: ").range(0..=100));
                        let net = calc_net(app.branch_form.correct, app.branch_form.wrong);
                        let over = app.branch_form.correct + app.branch_form.wrong > app.branch_form.questions;
                        ui.label(
                            RichText::new(format!("→ {} net", fmt_net(net)))
                                .strong()
                                .color(if over { ROSE } else { GREEN }),
                        );
                    });
                    ui.end_row();
                });

            ui.add_space(8.0);

            // İsteğe bağlı hata kaydı
            ui.horizontal(|ui| {
                ui.label(RichText::new("Hata kayıtları (isteğe bağlı)").size(11.5).strong().color(MUTED));
                if ui.small_button("+ Hata ekle").clicked() {
                    let default_topic = topics_for(&app.branch_form.subject)
                        .first()
                        .copied()
                        .unwrap_or("Diğer");
                    app.branch_form.mistakes.push(MistakeEntry {
                        subject: app.branch_form.subject.clone(),
                        topic: default_topic.to_string(),
                        error_type: ERROR_TYPES[0].to_string(),
                        count: 1,
                    });
                }
            });

            let mut remove_idx = None;
            let topic_list = topics_for(&app.branch_form.subject);
            for (idx, m) in app.branch_form.mistakes.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt(format!("bm_topic_{idx}"))
                        .selected_text(&m.topic)
                        .width(140.0)
                        .show_ui(ui, |ui| {
                            for t in topic_list {
                                ui.selectable_value(&mut m.topic, (*t).to_string(), *t);
                            }
                        });
                    egui::ComboBox::from_id_salt(format!("bm_type_{idx}"))
                        .selected_text(&m.error_type)
                        .width(110.0)
                        .show_ui(ui, |ui| {
                            for et in ERROR_TYPES {
                                ui.selectable_value(&mut m.error_type, (*et).to_string(), *et);
                            }
                        });
                    ui.add(egui::DragValue::new(&mut m.count).range(1..=80));
                    if ui.small_button("×").clicked() {
                        remove_idx = Some(idx);
                    }
                });
            }
            if let Some(i) = remove_idx {
                app.branch_form.mistakes.remove(i);
            }

            ui.add_space(10.0);
            let save_btn = egui::Button::new(
                RichText::new("Branş Denemesini Kaydet")
                    .size(13.0)
                    .strong()
                    .color(Color32::BLACK),
            )
            .fill(TEXT)
            .min_size(egui::vec2(ui.available_width(), 34.0))
            .corner_radius(CornerRadius::same(10));

            if ui.add(save_btn).clicked() {
                app.save_branch_form();
            }
        });

        // SAĞ: Grafik + Branş Geçmişi
        cols[1].vertical(|ui| {
            card_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Branş Net Grafiği").size(14.5).strong().color(TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        for (k, lbl) in [("ayt", "AYT"), ("tyt", "TYT"), ("all", "Tümü")] {
                            let active = app.branch_filter == k;
                            if ui
                                .selectable_label(active, RichText::new(lbl).size(11.5))
                                .clicked()
                            {
                                app.branch_filter = k.to_string();
                            }
                        }
                    });
                });
                let mut rows: Vec<&BranchRecord> = app
                    .data
                    .branches
                    .iter()
                    .filter(|b| app.branch_filter == "all" || b.exam_type == app.branch_filter)
                    .collect();
                rows.sort_by(|a, b| a.date.cmp(&b.date));

                if rows.is_empty() {
                    ui.add_space(16.0);
                    ui.label(RichText::new("Bu filtrede branş kaydı yok.").color(MUTED));
                    ui.add_space(16.0);
                } else {
                    let pts: PlotPoints = rows
                        .iter()
                        .enumerate()
                        .map(|(i, b)| [i as f64 + 1.0, b.net])
                        .collect();
                    let line = Line::new(pts).color(GREEN).width(2.5_f32).name("Branş Net");
                    Plot::new("branch_growth_plot")
                        .height(170.0)
                        .allow_drag(false)
                        .allow_zoom(false)
                        .show(ui, |plot_ui| {
                            plot_ui.line(line);
                        });
                }
            });

            ui.add_space(10.0);

            let mut to_edit: Option<BranchRecord> = None;
            let mut to_delete: Option<String> = None;

            card_frame().show(ui, |ui| {
                ui.label(RichText::new("Branş Geçmişi").size(14.5).strong().color(TEXT));
                ui.add_space(6.0);
                let mut list = app.data.branches.clone();
                list.sort_by(|a, b| b.date.cmp(&a.date));

                if list.is_empty() {
                    ui.label(RichText::new("Henüz branş denemesi eklenmemiş.").color(MUTED));
                } else {
                    for (idx, b) in list.iter().enumerate() {
                        if idx > 0 {
                            ui.separator();
                        }
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&b.name).strong().color(TEXT));
                                    egui::Frame::NONE
                                        .fill(SURFACE)
                                        .stroke(Stroke::new(1.0_f32, BORDER))
                                        .corner_radius(CornerRadius::same(5))
                                        .inner_margin(egui::Margin::symmetric(5, 1))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} · {}",
                                                    b.exam_type.to_uppercase(),
                                                    subject_label_by_id(&b.subject)
                                                ))
                                                .size(10.0)
                                                .color(ACCENT),
                                            );
                                        });
                                });
                                let blank = b.questions.saturating_sub(b.correct + b.wrong);
                                ui.label(
                                    RichText::new(format!(
                                        "{}D · {}Y · {}B · {} dk · {}",
                                        b.correct, b.wrong, blank, b.duration, b.date
                                    ))
                                    .size(11.0)
                                    .color(MUTED),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button(RichText::new("Sil").size(11.0).color(ROSE)).clicked() {
                                    to_delete = Some(b.id.clone());
                                }
                                if ui.button(RichText::new("Düzenle").size(11.0).color(MUTED)).clicked() {
                                    to_edit = Some(b.clone());
                                }
                                ui.label(
                                    RichText::new(format!("{} net", fmt_net(b.net)))
                                        .size(15.0)
                                        .strong()
                                        .color(TEXT),
                                );
                            });
                        });
                    }
                }
            });

            if let Some(b) = to_edit {
                app.edit_branch(b);
            }
            if let Some(id) = to_delete {
                app.delete_branch(&id);
            }
        });
    });
}
