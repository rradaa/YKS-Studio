use crate::app::{DateRange, YksStudioApp};
use crate::models::{fmt_net, subjects_for, ExamRecord};
use crate::ui::theme::{card_frame, stat_card, ACCENT, AMBER, BORDER, GREEN, MUTED, ROSE, SURFACE, TEXT};
use chrono::Local;
use egui::{Color32, CornerRadius, RichText, Stroke, Ui};
use egui_plot::{Line, Plot, PlotPoints};

pub fn render_exams_tab(app: &mut YksStudioApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("DENEMELERİM").size(10.5).strong().color(MUTED));
            ui.label(RichText::new("Gelişimini takip et").size(24.0).strong().color(TEXT));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for (r, label) in [
                (DateRange::All, "Tümü"),
                (DateRange::Days30, "30 gün"),
                (DateRange::Days7, "7 gün"),
            ] {
                let active = app.date_range == r;
                let btn = egui::Button::new(
                    RichText::new(label)
                        .size(12.0)
                        .strong()
                        .color(if active { Color32::BLACK } else { MUTED }),
                )
                .fill(if active { TEXT } else { SURFACE })
                .corner_radius(CornerRadius::same(9));
                if ui.add(btn).clicked() {
                    app.date_range = r;
                }
            }
        });
    });

    ui.add_space(10.0);

    // 4 Özet Kart
    let total_count = app.data.exams.len();
    let max_net = app
        .data
        .exams
        .iter()
        .map(|e| e.total)
        .fold(f64::NEG_INFINITY, f64::max);
    let avg_net = if total_count > 0 {
        app.data.exams.iter().map(|e| e.total).sum::<f64>() / total_count as f64
    } else {
        0.0
    };
    let last_exam = app
        .data
        .exams
        .iter()
        .max_by(|a, b| a.date.cmp(&b.date));

    ui.columns(4, |cols| {
        stat_card(&mut cols[0], "Toplam deneme", &total_count.to_string(), "kayıtlı çalışma", TEXT);
        stat_card(
            &mut cols[1],
            "En yüksek net",
            &if total_count > 0 { fmt_net(max_net) } else { "—".into() },
            "kişisel rekor",
            ACCENT,
        );
        stat_card(
            &mut cols[2],
            "Son deneme",
            &last_exam.map(|e| fmt_net(e.total)).unwrap_or_else(|| "—".into()),
            last_exam.map(|e| e.name.as_str()).unwrap_or("henüz kayıt yok"),
            GREEN,
        );
        stat_card(
            &mut cols[3],
            "Genel ortalama",
            &if total_count > 0 { fmt_net(avg_net) } else { "—".into() },
            "tüm denemeler",
            AMBER,
        );
    });

    ui.add_space(12.0);

    // Filtrelenmiş denemeler (grafikler için)
    let mut filtered: Vec<&ExamRecord> = app.data.exams.iter().collect();
    if let Some(days) = match app.date_range {
        DateRange::Days7 => Some(7),
        DateRange::Days30 => Some(30),
        DateRange::All => None,
    } {
        let cutoff = (Local::now() - chrono::Duration::days(days))
            .format("%Y-%m-%d")
            .to_string();
        filtered.retain(|e| e.date >= cutoff);
    }
    filtered.sort_by(|a, b| a.date.cmp(&b.date));

    let tyt_list: Vec<&ExamRecord> = filtered.iter().copied().filter(|e| e.exam_type != "ayt").collect();
    let ayt_list: Vec<&ExamRecord> = filtered.iter().copied().filter(|e| e.exam_type == "ayt").collect();

    // TYT ve AYT Grafikleri yan yana
    ui.columns(2, |cols| {
        card_frame().show(&mut cols[0], |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("TYT Net Gelişimi").size(14.5).strong().color(TEXT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(format!("{} deneme", tyt_list.len())).size(11.0).color(ACCENT));
                });
            });
            ui.add_space(6.0);
            if tyt_list.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.label(RichText::new("Grafik için TYT denemesi ekle.").color(MUTED));
                });
            } else {
                let pts: PlotPoints = tyt_list
                    .iter()
                    .enumerate()
                    .map(|(i, e)| [i as f64 + 1.0, e.total])
                    .collect();
                let line = Line::new(pts).color(ACCENT).width(2.5_f32).name("TYT Net");
                Plot::new("tyt_growth_plot")
                    .height(210.0)
                    .allow_drag(false)
                    .allow_zoom(false)
                    .show_axes(true)
                    .show(ui, |plot_ui| {
                        plot_ui.line(line);
                    });
            }
        });

        card_frame().show(&mut cols[1], |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("AYT Net Gelişimi").size(14.5).strong().color(TEXT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{} deneme", ayt_list.len()))
                            .size(11.0)
                            .color(Color32::from_rgb(167, 139, 250)),
                    );
                });
            });
            ui.add_space(6.0);
            if ayt_list.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.label(RichText::new("Grafik için AYT denemesi ekle.").color(MUTED));
                });
            } else {
                let pts: PlotPoints = ayt_list
                    .iter()
                    .enumerate()
                    .map(|(i, e)| [i as f64 + 1.0, e.total])
                    .collect();
                let line = Line::new(pts)
                    .color(Color32::from_rgb(167, 139, 250))
                    .width(2.5_f32)
                    .name("AYT Net");
                Plot::new("ayt_growth_plot")
                    .height(210.0)
                    .allow_drag(false)
                    .allow_zoom(false)
                    .show_axes(true)
                    .show(ui, |plot_ui| {
                        plot_ui.line(line);
                    });
            }
        });
    });

    ui.add_space(14.0);

    // Deneme Geçmişi Başlık + Arama
    ui.horizontal(|ui| {
        ui.label(RichText::new("Deneme Geçmişi").size(17.0).strong().color(TEXT));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.exam_search)
                    .hint_text("Deneme ara...")
                    .desired_width(220.0),
            );
        });
    });

    ui.add_space(6.0);

    let query = app.exam_search.trim().to_lowercase();
    let mut history: Vec<ExamRecord> = app
        .data
        .exams
        .iter()
        .filter(|e| query.is_empty() || e.name.to_lowercase().contains(&query))
        .cloned()
        .collect();
    history.sort_by(|a, b| b.date.cmp(&a.date));

    let mut to_edit: Option<ExamRecord> = None;
    let mut to_delete: Option<String> = None;

    card_frame().show(ui, |ui| {
        if history.is_empty() {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("Henüz deneme kaydı yok").size(15.0).strong().color(TEXT));
                ui.label(
                    RichText::new("Üstteki '+ Yeni Deneme' butonuna basarak veya Ctrl+N ile hızlıca ekle.")
                        .size(12.0)
                        .color(MUTED),
                );
            });
            ui.add_space(20.0);
        } else {
            for (idx, exam) in history.iter().enumerate() {
                if idx > 0 {
                    ui.separator();
                }
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&exam.name).size(14.0).strong().color(TEXT));
                            egui::Frame::NONE
                                .fill(Color32::from_rgba_unmultiplied(99, 102, 241, 35))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(6, 2))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(exam.exam_label()).size(10.0).strong().color(ACCENT));
                                });
                        });
                        ui.horizontal_wrapped(|ui| {
                            for sub in subjects_for(&exam.exam_type, &exam.field) {
                                let sc = exam.get_score(sub.id);
                                egui::Frame::NONE
                                    .fill(SURFACE)
                                    .stroke(Stroke::new(1.0_f32, BORDER))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(egui::Margin::symmetric(6, 2))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(format!("{} {}", sub.short_label, fmt_net(sc.net)))
                                                .size(10.5)
                                                .color(MUTED),
                                        );
                                    });
                            }
                        });
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(RichText::new("Sil").size(11.5).color(ROSE))
                            .clicked()
                        {
                            to_delete = Some(exam.id.clone());
                        }
                        if ui
                            .button(RichText::new("Düzenle").size(11.5).color(MUTED))
                            .clicked()
                        {
                            to_edit = Some(exam.clone());
                        }
                        ui.add_space(8.0);
                        ui.label(RichText::new(format!("{} net", fmt_net(exam.total))).size(16.0).strong().color(TEXT));
                        ui.add_space(10.0);
                        ui.label(RichText::new(format!("{} dk", exam.duration)).size(11.5).color(MUTED));
                        ui.add_space(8.0);
                        ui.label(RichText::new(&exam.date).size(11.5).color(MUTED));
                    });
                });
            }
        }
    });

    if let Some(exam) = to_edit {
        app.open_exam_modal(Some(exam));
    }
    if let Some(id) = to_delete {
        app.delete_exam(&id);
    }
}
