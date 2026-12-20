use crate::app::YksStudioApp;
use crate::models::{
    calc_net, field_name, fmt_net, parse_quick_exam, subjects_for, topics_for, MistakeEntry,
    ERROR_TYPES,
};
use crate::ui::theme::{ACCENT, BORDER, GREEN, MUTED, ROSE, SURFACE, TEXT};
use egui::{Color32, CornerRadius, RichText, Stroke};

pub fn render_modals(app: &mut YksStudioApp, ctx: &egui::Context) {
    render_exam_modal(app, ctx);
    render_api_key_modal(app, ctx);
    render_image_lightbox(app, ctx);
}

fn render_exam_modal(app: &mut YksStudioApp, ctx: &egui::Context) {
    let mut open = app.exam_modal.is_some();
    if !open {
        return;
    }

    let mut save_clicked = false;
    let mut cancel_clicked = false;

    egui::Window::new(
        app.exam_modal
            .as_ref()
            .map(|m| if m.editing_id.is_some() { "Denemeyi Düzenle" } else { "Yeni Deneme Ekle" })
            .unwrap_or("Deneme"),
    )
    .open(&mut open)
    .collapsible(false)
    .resizable(true)
    .default_width(680.0)
    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
    .show(ctx, |ui| {
        let Some(modal) = app.exam_modal.as_mut() else {
            return;
        };

        egui::ScrollArea::vertical().max_height(560.0).show(ui, |ui| {
            // Temel bilgiler
            ui.label(RichText::new("Deneme adı / yayıncı").size(11.5).color(MUTED));
            ui.add(
                egui::TextEdit::singleline(&mut modal.name)
                    .hint_text("Örn. 3D TYT Türkiye Geneli")
                    .desired_width(f32::INFINITY),
            );

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Oturum:").size(11.5).color(MUTED));
                egui::ComboBox::from_id_salt("modal_exam_type")
                    .selected_text(modal.exam_type.to_uppercase())
                    .show_ui(ui, |ui| {
                        if ui.selectable_value(&mut modal.exam_type, "tyt".into(), "TYT").changed() {
                            if modal.duration == 180 || modal.duration == 0 {
                                modal.duration = 165;
                            }
                            modal.sync_scores_from_quick();
                        }
                        if ui.selectable_value(&mut modal.exam_type, "ayt".into(), "AYT").changed() {
                            if modal.duration == 165 || modal.duration == 0 {
                                modal.duration = 180;
                            }
                            modal.sync_scores_from_quick();
                        }
                    });

                if modal.exam_type == "ayt" {
                    ui.add_space(8.0);
                    ui.label(RichText::new("Alan:").size(11.5).color(MUTED));
                    egui::ComboBox::from_id_salt("modal_exam_field")
                        .selected_text(field_name(&modal.field))
                        .show_ui(ui, |ui| {
                            for f in ["say", "ea", "soz", "dil"] {
                                if ui
                                    .selectable_value(&mut modal.field, f.to_string(), field_name(f))
                                    .changed()
                                {
                                    modal.sync_scores_from_quick();
                                }
                            }
                        });
                }

                ui.add_space(8.0);
                ui.label(RichText::new("Tarih:").size(11.5).color(MUTED));
                ui.add(egui::TextEdit::singleline(&mut modal.date).desired_width(100.0));

                ui.add_space(8.0);
                ui.label(RichText::new("Süre (dk):").size(11.5).color(MUTED));
                ui.add(egui::DragValue::new(&mut modal.duration).range(1..=600));
            });

            ui.add_space(12.0);

            // Hızlı Net Girişi ("30 2 20 2")
            let catalog = subjects_for(&modal.exam_type, &modal.field);
            let order_text = catalog
                .iter()
                .map(|s| s.short_label)
                .collect::<Vec<_>>()
                .join(" · ");

            egui::Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(99, 102, 241, 22))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(129, 140, 248, 100)))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Hızlı Net Girişi (D Y çiftleri)").size(12.0).strong().color(ACCENT));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(format!("Sıra: {order_text}")).size(11.0).color(MUTED));
                        });
                    });
                    ui.add_space(4.0);
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut modal.quick_input)
                            .hint_text("Örn: 30 2 20 2 35 3 18 1  (boşlukla ayır)")
                            .desired_width(f32::INFINITY),
                    );
                    if resp.changed() {
                        modal.sync_scores_from_quick();
                    }

                    let parsed = parse_quick_exam(&modal.quick_input, &modal.exam_type, &modal.field);
                    if !parsed.is_empty() {
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            for p in parsed {
                                let fill = if p.over_limit {
                                    Color32::from_rgba_unmultiplied(244, 63, 94, 45)
                                } else {
                                    SURFACE
                                };
                                let txt_col = if p.over_limit { ROSE } else { TEXT };
                                egui::Frame::NONE
                                    .fill(fill)
                                    .stroke(Stroke::new(1.0_f32, if p.over_limit { ROSE } else { BORDER }))
                                    .corner_radius(CornerRadius::same(7))
                                    .inner_margin(egui::Margin::symmetric(7, 3))
                                    .show(ui, |ui| {
                                        let warn = if p.over_limit {
                                            format!(" (max {})", p.max_questions)
                                        } else {
                                            String::new()
                                        };
                                        ui.label(
                                            RichText::new(format!(
                                                "{}: {}D {}Y ({}){warn}",
                                                p.short_label,
                                                p.correct,
                                                p.wrong,
                                                fmt_net(p.net)
                                            ))
                                            .size(11.0)
                                            .color(txt_col),
                                        );
                                    });
                            }
                        });
                    }
                });

            ui.add_space(12.0);

            // Ders Bazlı Net Kartları (2 sütun)
            ui.columns(2, |cols| {
                for (i, sub) in catalog.iter().enumerate() {
                    let col = &mut cols[i % 2];
                    let entry = modal.scores.entry(sub.id.to_string()).or_insert((0, 0));
                    let net = calc_net(entry.0, entry.1);
                    let over = entry.0 + entry.1 > sub.max_questions;

                    egui::Frame::NONE
                        .fill(SURFACE)
                        .stroke(Stroke::new(1.0_f32, if over { ROSE } else { BORDER }))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(egui::Margin::same(10))
                        .show(col, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(sub.label).strong().color(TEXT));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!("{} net", fmt_net(net)))
                                            .strong()
                                            .color(if over { ROSE } else { ACCENT }),
                                    );
                                });
                            });
                            ui.label(RichText::new(format!("{} soru", sub.max_questions)).size(10.5).color(MUTED));
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut entry.0).prefix("Doğru: ").range(0..=sub.max_questions));
                                ui.add_space(8.0);
                                ui.add(egui::DragValue::new(&mut entry.1).prefix("Yanlış: ").range(0..=sub.max_questions));
                            });
                        });
                    col.add_space(6.0);
                }
            });

            ui.add_space(10.0);

            // Hata Satırları
            ui.horizontal(|ui| {
                ui.label(RichText::new("Yanlış / Boş Soru Konuları").size(13.0).strong().color(TEXT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("+ Konu Ekle").clicked() {
                        let first_sub = catalog[0].id;
                        let first_topic = topics_for(first_sub).first().copied().unwrap_or("Diğer");
                        modal.mistakes.push(MistakeEntry {
                            subject: first_sub.to_string(),
                            topic: first_topic.to_string(),
                            error_type: ERROR_TYPES[0].to_string(),
                            count: 1,
                        });
                    }
                });
            });

            let mut del_m = None;
            for (idx, m) in modal.mistakes.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    let cur_sub_lbl = catalog
                        .iter()
                        .find(|s| s.id == m.subject)
                        .map(|s| s.short_label)
                        .unwrap_or(&m.subject);
                    egui::ComboBox::from_id_salt(format!("em_sub_{idx}"))
                        .selected_text(cur_sub_lbl)
                        .width(105.0)
                        .show_ui(ui, |ui| {
                            for s in catalog {
                                if ui.selectable_value(&mut m.subject, s.id.to_string(), s.short_label).changed() {
                                    m.topic = topics_for(s.id).first().copied().unwrap_or("Diğer").to_string();
                                }
                            }
                        });

                    let tlist = topics_for(&m.subject);
                    egui::ComboBox::from_id_salt(format!("em_top_{idx}"))
                        .selected_text(&m.topic)
                        .width(160.0)
                        .show_ui(ui, |ui| {
                            for t in tlist {
                                ui.selectable_value(&mut m.topic, (*t).to_string(), *t);
                            }
                        });

                    egui::ComboBox::from_id_salt(format!("em_type_{idx}"))
                        .selected_text(&m.error_type)
                        .width(115.0)
                        .show_ui(ui, |ui| {
                            for et in ERROR_TYPES {
                                ui.selectable_value(&mut m.error_type, (*et).to_string(), *et);
                            }
                        });

                    ui.add(egui::DragValue::new(&mut m.count).range(1..=80));
                    if ui.small_button("×").clicked() {
                        del_m = Some(idx);
                    }
                });
            }
            if let Some(i) = del_m {
                modal.mistakes.remove(i);
            }
        });

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let save_btn = egui::Button::new(
                    RichText::new("Kaydet").size(13.0).strong().color(Color32::BLACK),
                )
                .fill(TEXT)
                .corner_radius(CornerRadius::same(10));
                if ui.add(save_btn).clicked() {
                    save_clicked = true;
                }
                if ui.button("Vazgeç").clicked() {
                    cancel_clicked = true;
                }
            });
        });
    });

    if save_clicked {
        app.commit_exam_modal();
    } else if cancel_clicked || !open {
        app.exam_modal = None;
    }
}

fn render_api_key_modal(app: &mut YksStudioApp, ctx: &egui::Context) {
    if !app.show_key_modal {
        return;
    }

    let mut open = true;
    egui::Window::new("Google Gemini API Anahtarı")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(470.0)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            // Sıfır AI slop — 3 net, kısa adım
            egui::Frame::NONE
                .fill(SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.label(RichText::new("3 Adımda Ücretsiz Anahtar Kurulumu").size(13.0).strong().color(TEXT));
                    ui.add_space(6.0);

                    ui.horizontal(|ui| {
                        ui.label(RichText::new("1.").strong().color(ACCENT));
                        ui.label(RichText::new("Google AI Studio anahtar sayfasını aç:").size(12.0).color(TEXT));
                        if ui.small_button("Sayfayı Aç ->").clicked() {
                            let _ = open::that("https://aistudio.google.com/apikey");
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("2.").strong().color(ACCENT));
                        ui.label(
                            RichText::new("Google hesabınla giriş yapıp 'Create API key' ile anahtar oluştur (kart gerekmez).")
                                .size(12.0)
                                .color(TEXT),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("3.").strong().color(ACCENT));
                        ui.label(
                            RichText::new("Oluşan AIza... anahtarını aşağıya yapıştır, Test Et ve Kaydet'e bas.")
                                .size(12.0)
                                .color(TEXT),
                        );
                    });
                });

            ui.add_space(8.0);
            ui.label(
                RichText::new("Anahtarın yalnızca bu bilgisayarda Windows DPAPI ile şifrelenerek saklanır. YKS Studio yalnızca ücretsiz Gemini Flash modellerini kullanır.")
                    .size(11.0)
                    .color(MUTED),
            );

            ui.add_space(10.0);
            ui.label(RichText::new("Gemini API Anahtarı").size(11.5).strong().color(TEXT));
            ui.add(
                egui::TextEdit::singleline(&mut app.api_key_input)
                    .password(true)
                    .hint_text("AIzaSy...")
                    .desired_width(f32::INFINITY),
            );

            if let Some((ok, ref msg)) = app.key_test_msg {
                ui.add_space(6.0);
                ui.label(RichText::new(msg).size(12.0).color(if ok { GREEN } else { ROSE }));
            }

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                if app.api_configured
                    && ui
                        .button(RichText::new("Anahtarı Sil").size(12.0).color(ROSE))
                        .clicked()
                {
                    app.delete_api_key();
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let save_btn = egui::Button::new(
                        RichText::new("Kaydet").size(12.5).strong().color(Color32::BLACK),
                    )
                    .fill(TEXT)
                    .corner_radius(CornerRadius::same(10));
                    if ui.add(save_btn).clicked() {
                        app.save_api_key();
                    }
                    if ui
                        .add_enabled(!app.key_test_busy, egui::Button::new("Test Et"))
                        .clicked()
                    {
                        app.test_api_key();
                    }
                });
            });
        });

    if !open {
        app.show_key_modal = false;
    }
}

fn render_image_lightbox(app: &mut YksStudioApp, ctx: &egui::Context) {
    let Some((tex, bytes, prompt)) = app.lightbox.clone() else {
        return;
    };

    let mut open = true;
    egui::Window::new("Görsel Önizleme")
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.add(
                egui::Image::new(&tex)
                    .max_width(720.0)
                    .max_height(560.0)
                    .corner_radius(CornerRadius::same(12)),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(&prompt).size(11.5).color(MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Kapat (Esc)").clicked() {
                        app.lightbox = None;
                    }
                    if ui.button("Bilgisayara Kaydet").clicked() {
                        app.save_image_bytes(&bytes);
                    }
                });
            });
        });

    if !open {
        app.lightbox = None;
    }
}
