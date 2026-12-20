use crate::app::{AiSubTab, ChatUiItem, YksStudioApp};
use crate::gemini::flux_cooldown_remaining_secs;
use crate::models::{calculate_forecast, field_name, fmt_net};
use crate::ui::theme::{
    card_frame, ACCENT, AMBER, BORDER, CARD, GREEN, MUTED, ROSE, SURFACE, TEXT,
};
use egui::{Color32, CornerRadius, RichText, Stroke, Ui};

pub fn render_ai_studio_tab(app: &mut YksStudioApp, ui: &mut Ui) {
    // Üst Başlık ve 3'lü Mod Şeridi
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("YKS STUDIO · AI").size(10.5).strong().color(MUTED));
            ui.label(RichText::new("AI Stüdyosu").size(22.0).strong().color(TEXT));
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // API Anahtarı durum rozeti
            let dot_color = if app.api_configured { GREEN } else { AMBER };
            let key_label = if app.api_configured {
                "● API Bağlı"
            } else {
                "● API Anahtarı Ekle"
            };
            if ui
                .add(
                    egui::Button::new(RichText::new(key_label).size(11.5).strong().color(dot_color))
                        .fill(SURFACE)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .corner_radius(CornerRadius::same(18)),
                )
                .clicked()
            {
                app.show_key_modal = true;
                app.key_test_msg = None;
            }

            ui.add_space(6.0);

            for (tab, label) in [
                (AiSubTab::Forecast, "Puan & Hedef"),
                (AiSubTab::Report, "Kapsamlı Rapor"),
                (AiSubTab::Chat, "Sohbet & Görsel"),
            ] {
                let active = app.ai_sub_tab == tab;
                let btn = egui::Button::new(
                    RichText::new(label)
                        .size(12.0)
                        .strong()
                        .color(if active { Color32::BLACK } else { MUTED }),
                )
                .fill(if active { TEXT } else { SURFACE })
                .corner_radius(CornerRadius::same(18));
                if ui.add(btn).clicked() {
                    app.ai_sub_tab = tab;
                }
            }
        });
    });

    ui.separator();
    ui.add_space(8.0);

    match app.ai_sub_tab {
        AiSubTab::Chat => render_chat_view(app, ui),
        AiSubTab::Report => render_report_view(app, ui),
        AiSubTab::Forecast => render_forecast_view(app, ui),
    }
}

fn render_chat_view(app: &mut YksStudioApp, ui: &mut Ui) {
    let available_h = ui.available_height();
    let prompt_bar_h = 128.0;
    let stream_h = (available_h - prompt_bar_h).max(200.0);

    let max_w = ui.available_width().min(860.0);
    let side_pad = ((ui.available_width() - max_w) * 0.5).max(0.0);

    let mut trigger_prompt: Option<(String, bool)> = None;
    let mut open_lightbox: Option<usize> = None;
    let mut save_image_idx: Option<usize> = None;

    // 1. Sohbet Akışı
    egui::ScrollArea::vertical()
        .id_salt("ai_chat_scroll")
        .max_height(stream_h)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(side_pad);
                ui.vertical(|ui| {
                    ui.set_width(max_w);

                    if app.chat_items.is_empty() {
                        ui.add_space(28.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new("YKS USTASI · ÜCRETSİZ GEMINI STÜDYO")
                                    .size(10.5)
                                    .strong()
                                    .color(MUTED),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("Merhaba, bugün ne yapalım?")
                                    .size(30.0)
                                    .strong()
                                    .color(ACCENT),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(
                                    "Denemelerini analiz ettir, konu sor veya model seçiciden Flux seçip ücretsiz görsel oluştur.",
                                )
                                .size(13.0)
                                .color(MUTED),
                            );
                        });
                        ui.add_space(24.0);

                        // 4 Hızlı Başlangıç Kartı (2x2)
                        let starters: &[(&str, &str, &str, bool)] = &[
                            (
                                "Son Deneme Analizi",
                                "Son deneme netlerimi ve en hızlı puan getirecek dersi yorumla",
                                "Son denememi analiz et, en hızlı net artışı nereden gelir?",
                                false,
                            ),
                            (
                                "7 Günlük Çalışma Planı",
                                "Kayıtlı denemelerime göre bu hafta için program hazırla",
                                "Bu hafta için netlerime göre 7 günlük çalışma planı yap",
                                false,
                            ),
                            (
                                "Hata Haritamı Yorumla",
                                "Tekrar eden yanlışlarımı ve nasıl kapatacağımı söyle",
                                "En çok hata yaptığım konular neler? Nasıl kapatırım?",
                                false,
                            ),
                            (
                                "Ücretsiz Görsel Oluştur (Flux)",
                                "Dakikada 1 ücretsiz görsel — çalışma masası posteri çiz",
                                "Minimalist gece çalışma masası, sıcak masa lambası, matematik defteri ve kahve, sinematik ışık",
                                true,
                            ),
                        ];

                        ui.columns(2, |cols| {
                            for (i, (title, desc, prompt, is_img)) in starters.iter().enumerate() {
                                let col = &mut cols[i % 2];
                                let resp = egui::Frame::NONE
                                    .fill(CARD)
                                    .stroke(Stroke::new(1.0_f32, BORDER))
                                    .corner_radius(CornerRadius::same(14))
                                    .inner_margin(egui::Margin::same(14))
                                    .show(col, |ui| {
                                        ui.set_min_width(ui.available_width());
                                        ui.label(
                                            RichText::new(*title)
                                                .size(13.0)
                                                .strong()
                                                .color(if *is_img { Color32::from_rgb(192, 132, 252) } else { TEXT }),
                                        );
                                        ui.add_space(3.0);
                                        ui.label(RichText::new(*desc).size(11.5).color(MUTED));
                                    });
                                let clickable = col.interact(
                                    resp.response.rect,
                                    col.id().with(("starter", i)),
                                    egui::Sense::click(),
                                );
                                if clickable.clicked() {
                                    trigger_prompt = Some(((*prompt).to_string(), *is_img));
                                }
                                col.add_space(8.0);
                            }
                        });
                    } else {
                        for (idx, item) in app.chat_items.iter().enumerate() {
                            match item {
                                ChatUiItem::User(text) => {
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                                        egui::Frame::NONE
                                            .fill(Color32::from_rgb(39, 39, 46))
                                            .stroke(Stroke::new(1.0_f32, BORDER))
                                            .corner_radius(CornerRadius::same(18))
                                            .inner_margin(egui::Margin::symmetric(14, 10))
                                            .show(ui, |ui| {
                                                ui.set_max_width(max_w * 0.74);
                                                ui.label(RichText::new(text).size(13.5).color(TEXT));
                                            });
                                    });
                                }
                                ChatUiItem::Assistant { text, model, is_error } => {
                                    ui.horizontal_top(|ui| {
                                        egui::Frame::NONE
                                            .fill(Color32::from_rgba_unmultiplied(99, 102, 241, 40))
                                            .stroke(Stroke::new(1.0_f32, ACCENT))
                                            .corner_radius(CornerRadius::same(14))
                                            .inner_margin(egui::Margin::symmetric(8, 5))
                                            .show(ui, |ui| {
                                                ui.label(RichText::new("Y").size(12.0).strong().color(TEXT));
                                            });
                                        ui.add_space(6.0);
                                        ui.vertical(|ui| {
                                            ui.set_max_width(max_w * 0.85);
                                            ui.label(
                                                RichText::new(text)
                                                    .size(13.5)
                                                    .color(if *is_error { ROSE } else { TEXT }),
                                            );
                                            if !model.is_empty() {
                                                ui.add_space(3.0);
                                                ui.label(RichText::new(model).size(10.0).color(MUTED));
                                            }
                                        });
                                    });
                                }
                                ChatUiItem::Image { texture, prompt, model, .. } => {
                                    ui.horizontal_top(|ui| {
                                        egui::Frame::NONE
                                            .fill(Color32::from_rgba_unmultiplied(168, 85, 247, 45))
                                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(192, 132, 252)))
                                            .corner_radius(CornerRadius::same(14))
                                            .inner_margin(egui::Margin::symmetric(8, 5))
                                            .show(ui, |ui| {
                                                ui.label(RichText::new("Y").size(12.0).strong().color(TEXT));
                                            });
                                        ui.add_space(6.0);
                                        egui::Frame::NONE
                                            .fill(CARD)
                                            .stroke(Stroke::new(1.0_f32, BORDER))
                                            .corner_radius(CornerRadius::same(16))
                                            .inner_margin(egui::Margin::same(10))
                                            .show(ui, |ui| {
                                                let img_resp = ui.add(
                                                    egui::Image::new(texture)
                                                        .max_width(360.0)
                                                        .corner_radius(CornerRadius::same(12))
                                                        .sense(egui::Sense::click()),
                                                );
                                                if img_resp.clicked() {
                                                    open_lightbox = Some(idx);
                                                }
                                                ui.add_space(6.0);
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new(format!("{model} · \"{}\"", truncate_str(prompt, 40)))
                                                            .size(11.0)
                                                            .color(MUTED),
                                                    );
                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                        if ui.small_button("Kaydet").clicked() {
                                                            save_image_idx = Some(idx);
                                                        }
                                                    });
                                                });
                                            });
                                    });
                                }
                            }
                            ui.add_space(12.0);
                        }

                        if app.ai_busy {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                let msg = if app.selected_model == "free-flux" {
                                    "Ücretsiz Flux ile görsel oluşturuluyor..."
                                } else {
                                    "YKS Ustası yanıtlıyor..."
                                };
                                ui.label(RichText::new(msg).size(12.5).color(MUTED));
                            });
                        }
                    }
                });
            });
        });

    if let Some(idx) = open_lightbox {
        if let Some(ChatUiItem::Image { texture, bytes, prompt, .. }) = app.chat_items.get(idx) {
            app.lightbox = Some((texture.clone(), bytes.clone(), prompt.clone()));
        }
    }
    if let Some(idx) = save_image_idx {
        if let Some(ChatUiItem::Image { bytes, .. }) = app.chat_items.get(idx) {
            let data = bytes.clone();
            app.save_image_bytes(&data);
        }
    }

    ui.add_space(6.0);

    // 2. Gemini Tarzı Sabit Alt Prompt Bar
    let is_img_mode = app.selected_model == "free-flux";
    let flux_wait = flux_cooldown_remaining_secs();
    if flux_wait > 0 {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
    }

    ui.horizontal(|ui| {
        ui.add_space(side_pad);
        egui::Frame::NONE
            .fill(CARD)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(CornerRadius::same(22))
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(max_w - 28.0);

                let hint = if is_img_mode {
                    if flux_wait > 0 {
                        format!("Ücretsiz Flux bekleme süresi: {flux_wait} sn kaldı...")
                    } else {
                        "Ne çizmemi istersin? Örn: Minimalist gece çalışma masası, sinematik ışık...".to_string()
                    }
                } else {
                    "YKS Ustası'na bir şey sor... (Enter = gönder, Shift+Enter = alt satır)".to_string()
                };

                let text_edit = egui::TextEdit::multiline(&mut app.chat_input)
                    .hint_text(hint)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .frame(false);
                let resp = ui.add(text_edit);

                let enter_send = resp.has_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
                if enter_send {
                    // TextEdit'in eklediği son satır sonunu temizle
                    let cleaned = app.chat_input.trim().to_string();
                    app.chat_input.clear();
                    if !cleaned.is_empty() {
                        trigger_prompt = Some((cleaned, is_img_mode));
                    }
                }

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

                ui.horizontal(|ui| {
                    // Ücretsiz Model Seçici
                    let selected_label = app
                        .available_models
                        .iter()
                        .find(|m| m.id == app.selected_model)
                        .map(|m| format!("{} · {}", m.label, m.badge))
                        .unwrap_or_else(|| app.selected_model.clone());

                    egui::ComboBox::from_id_salt("ai_model_picker")
                        .selected_text(RichText::new(selected_label).size(11.5))
                        .width(250.0)
                        .show_ui(ui, |ui| {
                            for m in &app.available_models {
                                let txt = format!("{} ({})", m.label, m.badge);
                                ui.selectable_value(&mut app.selected_model, m.id.clone(), txt);
                            }
                        });

                    if ui
                        .small_button("Yenile")
                        .on_hover_text("API'den aktif ücretsiz modelleri yenile")
                        .clicked()
                    {
                        app.refresh_free_models(false);
                    }

                    if ui.small_button("+ Yeni Sohbet").clicked() {
                        app.chat_items.clear();
                        app.chat_history.clear();
                        app.notify("Yeni sohbet başlatıldı.");
                    }

                    if is_img_mode && flux_wait > 0 {
                        ui.label(
                            RichText::new(format!("Bekleme: {flux_wait} sn"))
                                .size(11.5)
                                .strong()
                                .color(AMBER),
                        );
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let blocked = app.ai_busy || (is_img_mode && flux_wait > 0);
                        let btn_text = if is_img_mode {
                            if flux_wait > 0 {
                                format!("Bekle ({flux_wait}s)")
                            } else {
                                "Görsel Oluştur".to_string()
                            }
                        } else {
                            "Gönder".to_string()
                        };
                        let send_btn = egui::Button::new(
                            RichText::new(btn_text)
                                .size(12.0)
                                .strong()
                                .color(if is_img_mode { Color32::WHITE } else { Color32::BLACK }),
                        )
                        .fill(if is_img_mode {
                            Color32::from_rgb(124, 58, 237)
                        } else {
                            TEXT
                        })
                        .corner_radius(CornerRadius::same(18));

                        if ui.add_enabled(!blocked, send_btn).clicked() {
                            let cleaned = app.chat_input.trim().to_string();
                            app.chat_input.clear();
                            if !cleaned.is_empty() {
                                trigger_prompt = Some((cleaned, is_img_mode));
                            }
                        }
                    });
                });
            });
    });

    if let Some((prompt, as_image)) = trigger_prompt {
        if as_image {
            app.selected_model = "free-flux".to_string();
            app.send_flux_image(prompt);
        } else {
            if app.selected_model == "free-flux" {
                app.selected_model = app
                    .available_models
                    .iter()
                    .find(|m| m.kind == "chat")
                    .map(|m| m.id.clone())
                    .unwrap_or_else(|| "gemini-3.5-flash-lite".to_string());
            }
            app.send_chat_message(prompt);
        }
    }
}

fn render_report_view(app: &mut YksStudioApp, ui: &mut Ui) {
    let max_w = ui.available_width().min(860.0);
    let side_pad = ((ui.available_width() - max_w) * 0.5).max(0.0);

    ui.horizontal(|ui| {
        ui.add_space(side_pad);
        ui.vertical(|ui| {
            ui.set_width(max_w);
            card_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("DERİN ANALİZ").size(10.5).strong().color(ACCENT));
                        ui.label(RichText::new("YKS Ustası Kapsamlı Raporu").size(19.0).strong().color(TEXT));
                        ui.label(
                            RichText::new("Tüm TYT, AYT, branş ve hata kayıtlarından 6 bölümlük aksiyon planı üretir.")
                                .size(12.0)
                                .color(MUTED),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let btn = egui::Button::new(
                            RichText::new(if app.report_busy {
                                "Analiz Ediliyor..."
                            } else {
                                "Kapsamlı Rapor Üret"
                            })
                            .size(12.5)
                            .strong()
                            .color(Color32::BLACK),
                        )
                        .fill(TEXT)
                        .corner_radius(CornerRadius::same(12));
                        if ui.add_enabled(!app.report_busy, btn).clicked() {
                            app.request_full_report();
                        }
                    });
                });

                if app.report_busy {
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("Denemelerin ve hata haritan inceleniyor...").color(MUTED));
                    });
                }

                if let Some(ref report) = app.report_text.clone() {
                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Model: {}", app.report_model))
                                .size(11.0)
                                .color(MUTED),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Raporu Kopyala").clicked() {
                                ui.ctx().copy_text(report.clone());
                                app.notify("Rapor panoya kopyalandı.");
                            }
                        });
                    });
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
                        for line in report.lines() {
                            let trimmed = line.trim();
                            if trimmed.starts_with("##") {
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new(trimmed.trim_start_matches('#').trim())
                                        .size(15.5)
                                        .strong()
                                        .color(ACCENT),
                                );
                            } else if !trimmed.is_empty() {
                                ui.label(RichText::new(trimmed.replace("**", "")).size(13.0).color(TEXT));
                            }
                        }
                    });
                }
            });
        });
    });
}

fn render_forecast_view(app: &mut YksStudioApp, ui: &mut Ui) {
    let max_w = ui.available_width().min(860.0);
    let side_pad = ((ui.available_width() - max_w) * 0.5).max(0.0);

    ui.horizontal(|ui| {
        ui.add_space(side_pad);
        ui.vertical(|ui| {
            ui.set_width(max_w);
            card_frame().show(ui, |ui| {
                ui.label(RichText::new("HEDEF GÖRÜNÜMÜ").size(10.5).strong().color(ACCENT));
                ui.label(RichText::new("Puan ve Sıralama Simülasyonu").size(19.0).strong().color(TEXT));
                ui.add_space(10.0);

                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Alan:").color(MUTED));
                    egui::ComboBox::from_id_salt("forecast_field_cb")
                        .selected_text(field_name(&app.forecast_field))
                        .show_ui(ui, |ui| {
                            for f in ["say", "ea", "soz", "dil"] {
                                ui.selectable_value(&mut app.forecast_field, f.to_string(), field_name(f));
                            }
                        });

                    ui.add_space(10.0);
                    ui.label(RichText::new("Diploma:").color(MUTED));
                    ui.add(egui::DragValue::new(&mut app.diploma).range(50.0..=100.0).speed(0.5));

                    ui.add_space(10.0);
                    ui.label(RichText::new("Hedef sıra:").color(MUTED));
                    ui.add(egui::DragValue::new(&mut app.target_rank).range(1..=2_000_000).speed(500));

                    ui.add_space(10.0);
                    ui.checkbox(&mut app.half_obp, "OBP yarıya düşecek");
                });

                ui.add_space(12.0);

                if let Some(res) = calculate_forecast(
                    &app.data.exams,
                    &app.forecast_field,
                    app.diploma,
                    app.target_rank,
                    app.half_obp,
                ) {
                    ui.columns(4, |cols| {
                        crate::ui::theme::stat_card(
                            &mut cols[0],
                            &format!("Son {} TYT ort.", res.tyt_count),
                            &format!("{} net", fmt_net(res.tyt_avg_net)),
                            "ortalama",
                            TEXT,
                        );
                        crate::ui::theme::stat_card(
                            &mut cols[1],
                            &format!("Son {} AYT ort.", res.ayt_count),
                            &format!("{} net", fmt_net(res.ayt_avg_net)),
                            field_name(&app.forecast_field),
                            TEXT,
                        );
                        crate::ui::theme::stat_card(
                            &mut cols[2],
                            "Tahmini Puan",
                            &fmt_net(res.estimated_score),
                            "OBP dahil",
                            ACCENT,
                        );
                        crate::ui::theme::stat_card(
                            &mut cols[3],
                            "Sıralama Bandı",
                            &format!("{} - {}", res.low_rank, res.high_rank),
                            &format!("merkez ~{}", res.center_rank),
                            GREEN,
                        );
                    });

                    ui.add_space(12.0);
                    let gap_text = if res.center_rank <= app.target_rank {
                        "Hedef bandındasın".to_string()
                    } else {
                        format!("Hedefe yaklaşık {} sıra kaldı", res.center_rank - app.target_rank)
                    };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Hedefe yaklaşım").strong().color(TEXT));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(gap_text).color(ACCENT));
                        });
                    });
                    ui.add(egui::ProgressBar::new(res.progress_ratio).desired_height(8.0));
                } else {
                    ui.label(
                        RichText::new("Simülasyon için en az bir TYT veya AYT denemesi kaydet.")
                            .color(MUTED),
                    );
                }
            });
        });
    });
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars {
        out.push('…');
    }
    out
}
