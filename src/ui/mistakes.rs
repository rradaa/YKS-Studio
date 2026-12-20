use crate::app::YksStudioApp;
use crate::models::subject_label_by_id;
use crate::ui::theme::{card_frame, BORDER, MUTED, ROSE, SURFACE, TEXT};
use egui::{Color32, CornerRadius, RichText, Stroke, Ui};
use std::collections::HashMap;

struct FlatMistake {
    exam_name: String,
    date: String,
    label: String,
    subject: String,
    topic: String,
    error_type: String,
    count: u32,
}

pub fn render_mistakes_tab(app: &mut YksStudioApp, ui: &mut Ui) {
    ui.label(RichText::new("HATA DEFTERİ").size(10.5).strong().color(MUTED));
    ui.label(RichText::new("Eksik konu haritası").size(24.0).strong().color(TEXT));
    ui.add_space(10.0);

    let mut entries: Vec<FlatMistake> = Vec::new();
    for e in &app.data.exams {
        for m in &e.mistakes {
            entries.push(FlatMistake {
                exam_name: e.name.clone(),
                date: e.date.clone(),
                label: e.exam_label(),
                subject: m.subject.clone(),
                topic: m.topic.clone(),
                error_type: m.error_type.clone(),
                count: m.count.max(1),
            });
        }
    }
    for b in &app.data.branches {
        for m in &b.mistakes {
            entries.push(FlatMistake {
                exam_name: b.name.clone(),
                date: b.date.clone(),
                label: format!("{} Branş", b.exam_type.to_uppercase()),
                subject: if m.subject.is_empty() { b.subject.clone() } else { m.subject.clone() },
                topic: m.topic.clone(),
                error_type: m.error_type.clone(),
                count: m.count.max(1),
            });
        }
    }

    let mut counts: HashMap<(String, String), u32> = HashMap::new();
    for m in &entries {
        *counts.entry((m.subject.clone(), m.topic.clone())).or_insert(0) += m.count;
    }
    let mut top: Vec<((String, String), u32)> = counts.into_iter().collect();
    top.sort_by_key(|a| std::cmp::Reverse(a.1));
    top.truncate(10);

    entries.sort_by(|a, b| b.date.cmp(&a.date));

    ui.columns(2, |cols| {
        card_frame().show(&mut cols[0], |ui| {
            ui.label(RichText::new("EN SIK TEKRAR EDEN EKSİKLER").size(10.5).strong().color(ROSE));
            ui.label(RichText::new("Öncelikli konular").size(17.0).strong().color(TEXT));
            ui.add_space(8.0);
            if top.is_empty() {
                ui.label(
                    RichText::new("Henüz işaretli hata yok. Deneme veya branş eklerken '+ Konu ekle' ile kaydet.")
                        .color(MUTED),
                );
            } else {
                for (idx, ((sid, topic), cnt)) in top.iter().enumerate() {
                    egui::Frame::NONE
                        .fill(SURFACE)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(format!("#{}", idx + 1)).strong().color(ROSE));
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(topic).strong().color(TEXT));
                                    ui.label(RichText::new(subject_label_by_id(sid)).size(11.0).color(MUTED));
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new(format!("{cnt} soru")).strong().color(TEXT));
                                });
                            });
                        });
                    ui.add_space(4.0);
                }
            }
        });

        card_frame().show(&mut cols[1], |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Son Hata Kayıtları").size(17.0).strong().color(TEXT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("+ Deneme Ekle").clicked() {
                        app.open_exam_modal(None);
                    }
                });
            });
            ui.add_space(8.0);
            if entries.is_empty() {
                ui.label(RichText::new("Hata günlüğün boş.").color(MUTED));
            } else {
                for m in entries.iter().take(15) {
                    egui::Frame::NONE
                        .fill(SURFACE)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(format!("{} · {}", m.topic, m.error_type))
                                            .strong()
                                            .color(TEXT),
                                    );
                                    ui.label(
                                        RichText::new(format!("{} · {} · {}", m.label, m.exam_name, m.date))
                                            .size(11.0)
                                            .color(MUTED),
                                    );
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    egui::Frame::NONE
                                        .fill(Color32::from_rgba_unmultiplied(244, 63, 94, 30))
                                        .corner_radius(CornerRadius::same(6))
                                        .inner_margin(egui::Margin::symmetric(7, 3))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(format!("{} soru", m.count))
                                                    .size(11.0)
                                                    .strong()
                                                    .color(ROSE),
                                            );
                                        });
                                });
                            });
                        });
                    ui.add_space(4.0);
                }
            }
        });
    });
}
