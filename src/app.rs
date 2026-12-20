use crate::dpapi;
use crate::gemini::{
    self, default_free_models, AiTextResponse, ChatHistoryEntry, GeneratedImage, ModelInfo,
};
use crate::models::{
    branch_subjects_for, calc_net, parse_quick_exam, subjects_for, today_iso, yks_2027_countdown,
    BranchRecord, ExamRecord, MistakeEntry, StudioData, SubjectScore,
};
use crate::storage;
use crate::ui::theme::{ACCENT, BORDER, CARD, GREEN, MUTED, SURFACE, TEXT};
use crate::updater::{self, UpdateInfo, UpdateProgress, CURRENT_VERSION};
use egui::{Color32, ColorImage, CornerRadius, RichText, Stroke, TextureHandle, TextureOptions};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainTab {
    Exams,
    Branches,
    Mistakes,
    AiStudio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiSubTab {
    Chat,
    Report,
    Forecast,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateRange {
    Days7,
    Days30,
    All,
}

pub enum ChatUiItem {
    User(String),
    Assistant {
        text: String,
        model: String,
        is_error: bool,
    },
    Image {
        texture: TextureHandle,
        bytes: Vec<u8>,
        prompt: String,
        model: String,
    },
}

pub struct ExamModalState {
    pub editing_id: Option<String>,
    pub name: String,
    pub exam_type: String,
    pub field: String,
    pub date: String,
    pub duration: u32,
    pub quick_input: String,
    pub scores: BTreeMap<String, (u32, u32)>,
    pub mistakes: Vec<MistakeEntry>,
}

impl ExamModalState {
    pub fn sync_scores_from_quick(&mut self) {
        let parsed = parse_quick_exam(&self.quick_input, &self.exam_type, &self.field);
        for p in parsed {
            self.scores.insert(p.id.to_string(), (p.correct, p.wrong));
        }
    }
}

pub struct BranchFormState {
    pub editing_id: Option<String>,
    pub quick_input: String,
    pub name: String,
    pub exam_type: String,
    pub subject: String,
    pub date: String,
    pub questions: u32,
    pub duration: u32,
    pub correct: u32,
    pub wrong: u32,
    pub mistakes: Vec<MistakeEntry>,
}

impl Default for BranchFormState {
    fn default() -> Self {
        Self {
            editing_id: None,
            quick_input: String::new(),
            name: String::new(),
            exam_type: "tyt".to_string(),
            subject: "turkce".to_string(),
            date: today_iso(),
            questions: 40,
            duration: 40,
            correct: 0,
            wrong: 0,
            mistakes: Vec::new(),
        }
    }
}

enum AsyncMsg {
    ChatResult(Result<AiTextResponse, String>),
    ReportResult(Result<AiTextResponse, String>),
    ImageResult(Result<GeneratedImage, String>),
    ModelsResult(Result<Vec<ModelInfo>, String>, bool),
    KeyTestResult(Result<usize, String>),
    UpdateCheck(Result<Option<UpdateInfo>, String>, bool),
    UpdateProgress(UpdateProgress),
}

pub struct YksStudioApp {
    rt: tokio::runtime::Runtime,
    tx: Sender<AsyncMsg>,
    rx: Receiver<AsyncMsg>,
    pub app_data_dir: PathBuf,
    pub data: StudioData,
    pub logo_tex: Option<TextureHandle>,

    pub active_tab: MainTab,
    pub ai_sub_tab: AiSubTab,
    pub date_range: DateRange,
    pub exam_search: String,
    pub branch_filter: String,

    pub exam_modal: Option<ExamModalState>,
    pub branch_form: BranchFormState,

    // AI Stüdyosu
    pub api_configured: bool,
    pub show_key_modal: bool,
    pub api_key_input: String,
    pub key_test_busy: bool,
    pub key_test_msg: Option<(bool, String)>,
    pub available_models: Vec<ModelInfo>,
    pub selected_model: String,
    pub chat_input: String,
    pub chat_items: Vec<ChatUiItem>,
    pub chat_history: Vec<ChatHistoryEntry>,
    pub ai_busy: bool,
    pub report_busy: bool,
    pub report_text: Option<String>,
    pub report_model: String,
    pub lightbox: Option<(TextureHandle, Vec<u8>, String)>,

    // Puan & Hedef
    pub forecast_field: String,
    pub diploma: f64,
    pub target_rank: u64,
    pub half_obp: bool,

    // Güncelleme & Toast
    pub available_update: Option<UpdateInfo>,
    pub update_downloading: Option<f32>,
    pub toast: Option<(String, Instant)>,
}

impl YksStudioApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::ui::theme::setup_theme_and_fonts(&cc.egui_ctx);

        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        let (tx, rx) = mpsc::channel();

        let app_data_dir = storage::default_app_data_dir();
        let data = storage::load_data(&app_data_dir).unwrap_or_default();
        let api_configured = dpapi::read_stored_key(&app_data_dir).is_some();

        // Gömülü YKS Studio logosunu GPU dokusuna yükle
        let logo_tex = load_texture_from_bytes(
            &cc.egui_ctx,
            "yks_studio_logo",
            include_bytes!("../assets/logo.png"),
        );

        let mut app = Self {
            rt,
            tx,
            rx,
            app_data_dir,
            data,
            logo_tex,
            active_tab: MainTab::Exams,
            ai_sub_tab: AiSubTab::Chat,
            date_range: DateRange::All,
            exam_search: String::new(),
            branch_filter: "all".to_string(),
            exam_modal: None,
            branch_form: BranchFormState::default(),
            api_configured,
            show_key_modal: false,
            api_key_input: String::new(),
            key_test_busy: false,
            key_test_msg: None,
            available_models: default_free_models(),
            selected_model: "gemini-3.5-flash-lite".to_string(),
            chat_input: String::new(),
            chat_items: Vec::new(),
            chat_history: Vec::new(),
            ai_busy: false,
            report_busy: false,
            report_text: None,
            report_model: String::new(),
            lightbox: None,
            forecast_field: "say".to_string(),
            diploma: 85.0,
            target_rank: 100_000,
            half_obp: false,
            available_update: None,
            update_downloading: None,
            toast: None,
        };

        // Açılışta arka planda ücretsiz model listesi ve sürüm kontrolü
        if app.api_configured {
            app.refresh_free_models(true);
        }
        app.check_updates(true);

        app
    }

    pub fn notify(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn persist_data(&mut self) {
        if let Err(err) = storage::save_data(&self.app_data_dir, &self.data) {
            self.notify(err);
        }
    }

    pub fn open_exam_modal(&mut self, item: Option<ExamRecord>) {
        if let Some(e) = item {
            let mut scores = BTreeMap::new();
            for sub in subjects_for(&e.exam_type, &e.field) {
                let sc = e.get_score(sub.id);
                scores.insert(sub.id.to_string(), (sc.correct, sc.wrong));
            }
            self.exam_modal = Some(ExamModalState {
                editing_id: Some(e.id),
                name: e.name,
                exam_type: e.exam_type,
                field: e.field,
                date: e.date,
                duration: e.duration,
                quick_input: String::new(),
                scores,
                mistakes: e.mistakes,
            });
        } else {
            self.exam_modal = Some(ExamModalState {
                editing_id: None,
                name: String::new(),
                exam_type: "tyt".to_string(),
                field: "say".to_string(),
                date: today_iso(),
                duration: 165,
                quick_input: String::new(),
                scores: BTreeMap::new(),
                mistakes: Vec::new(),
            });
        }
    }

    pub fn commit_exam_modal(&mut self) {
        let Some(modal) = self.exam_modal.take() else {
            return;
        };
        let name = modal.name.trim().to_string();
        if name.is_empty() {
            self.exam_modal = Some(modal);
            self.notify("Deneme adı boş olamaz.");
            return;
        }

        let catalog = subjects_for(&modal.exam_type, &modal.field);
        let mut total = 0.0;
        let mut record = ExamRecord {
            id: modal
                .editing_id
                .clone()
                .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
            name,
            date: if modal.date.trim().is_empty() {
                today_iso()
            } else {
                modal.date.trim().to_string()
            },
            duration: modal.duration,
            exam_type: modal.exam_type.clone(),
            field: modal.field.clone(),
            total: 0.0,
            mistakes: modal.mistakes.clone(),
            extra: BTreeMap::new(),
        };

        for sub in catalog {
            let (c, w) = modal.scores.get(sub.id).copied().unwrap_or((0, 0));
            if c + w > sub.max_questions {
                self.exam_modal = Some(modal);
                self.notify(format!(
                    "{}: doğru + yanlış {} soruyu aşamaz.",
                    sub.label, sub.max_questions
                ));
                return;
            }
            let net = calc_net(c, w);
            total += net;
            record.set_score(
                sub.id,
                SubjectScore {
                    correct: c,
                    wrong: w,
                    net,
                },
            );
        }
        record.total = (total * 100.0).round() / 100.0;

        if let Some(pos) = self.data.exams.iter().position(|x| x.id == record.id) {
            self.data.exams[pos] = record;
            self.notify("Deneme güncellendi.");
        } else {
            self.data.exams.push(record);
            self.notify("Deneme kaydedildi.");
        }
        self.persist_data();
    }

    pub fn delete_exam(&mut self, id: &str) {
        self.data.exams.retain(|e| e.id != id);
        self.persist_data();
        self.notify("Deneme silindi.");
    }

    pub fn reset_branch_form(&mut self) {
        self.branch_form = BranchFormState::default();
    }

    pub fn edit_branch(&mut self, b: BranchRecord) {
        self.branch_form = BranchFormState {
            editing_id: Some(b.id),
            quick_input: String::new(),
            name: b.name,
            exam_type: b.exam_type,
            subject: b.subject,
            date: b.date,
            questions: b.questions,
            duration: b.duration,
            correct: b.correct,
            wrong: b.wrong,
            mistakes: b.mistakes,
        };
    }

    pub fn save_branch_form(&mut self) {
        let name = self.branch_form.name.trim().to_string();
        if name.is_empty() {
            self.notify("Branş denemesi adı boş olamaz.");
            return;
        }
        if self.branch_form.correct + self.branch_form.wrong > self.branch_form.questions {
            self.notify("Doğru + yanlış toplam soru sayısını aşamaz.");
            return;
        }
        let rec = BranchRecord {
            id: self
                .branch_form
                .editing_id
                .clone()
                .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
            name,
            exam_type: self.branch_form.exam_type.clone(),
            subject: self.branch_form.subject.clone(),
            date: if self.branch_form.date.trim().is_empty() {
                today_iso()
            } else {
                self.branch_form.date.trim().to_string()
            },
            questions: self.branch_form.questions,
            duration: self.branch_form.duration,
            correct: self.branch_form.correct,
            wrong: self.branch_form.wrong,
            net: calc_net(self.branch_form.correct, self.branch_form.wrong),
            mistakes: self.branch_form.mistakes.clone(),
        };
        if let Some(pos) = self.data.branches.iter().position(|x| x.id == rec.id) {
            self.data.branches[pos] = rec;
            self.notify("Branş denemesi güncellendi.");
        } else {
            self.data.branches.push(rec);
            self.notify("Branş denemesi kaydedildi.");
        }
        self.persist_data();
        let prev_type = self.branch_form.exam_type.clone();
        self.reset_branch_form();
        self.branch_form.exam_type = prev_type;
        if let Some(first) = branch_subjects_for(&self.branch_form.exam_type).first() {
            self.branch_form.subject = first.id.to_string();
            self.branch_form.questions = first.max_questions;
        }
    }

    pub fn delete_branch(&mut self, id: &str) {
        self.data.branches.retain(|b| b.id != id);
        self.persist_data();
        self.notify("Branş denemesi silindi.");
    }

    pub fn export_backup(&mut self) {
        let default_name = format!("yks-studio-yedek-{}.json", today_iso());
        if let Some(path) = rfd::FileDialog::new()
            .set_title("YKS Studio Yedeğini Kaydet")
            .set_file_name(&default_name)
            .add_filter("JSON Yedek", &["json"])
            .save_file()
        {
            match storage::export_backup_file(&path, &self.data) {
                Ok(()) => self.notify("Yedek başarıyla kaydedildi."),
                Err(e) => self.notify(e),
            }
        }
    }

    pub fn import_backup(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("YKS Studio Yedeği Yükle")
            .add_filter("JSON Yedek", &["json"])
            .pick_file()
        {
            match storage::import_backup_file(&path) {
                Ok(imported) => {
                    let mut emap: HashMap<String, ExamRecord> =
                        self.data.exams.drain(..).map(|e| (e.id.clone(), e)).collect();
                    for e in imported.exams {
                        emap.insert(e.id.clone(), e);
                    }
                    self.data.exams = emap.into_values().collect();

                    let mut bmap: HashMap<String, BranchRecord> =
                        self.data.branches.drain(..).map(|b| (b.id.clone(), b)).collect();
                    for b in imported.branches {
                        bmap.insert(b.id.clone(), b);
                    }
                    self.data.branches = bmap.into_values().collect();

                    self.persist_data();
                    self.notify("Yedek verileri içe aktarıldı.");
                }
                Err(e) => self.notify(e),
            }
        }
    }

    pub fn save_image_bytes(&mut self, bytes: &[u8]) {
        let fname = format!("yks-studio-gorsel-{}.jpg", chrono::Local::now().format("%Y%m%d-%H%M%S"));
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Görseli Kaydet")
            .set_file_name(&fname)
            .add_filter("Görsel", &["jpg", "png", "webp"])
            .save_file()
        {
            match std::fs::write(&path, bytes) {
                Ok(()) => self.notify("Görsel bilgisayara kaydedildi."),
                Err(e) => self.notify(format!("Kaydedilemedi: {e}")),
            }
        }
    }

    // --- API Anahtarı & AI İşlemleri ---
    pub fn save_api_key(&mut self) {
        match dpapi::write_stored_key(&self.app_data_dir, &self.api_key_input) {
            Ok(()) => {
                self.api_configured = true;
                self.api_key_input.clear();
                self.show_key_modal = false;
                self.key_test_msg = None;
                self.notify("Gemini API anahtarı şifrelenerek kaydedildi.");
                self.refresh_free_models(true);
            }
            Err(e) => {
                self.key_test_msg = Some((false, e));
            }
        }
    }

    pub fn delete_api_key(&mut self) {
        let _ = dpapi::delete_stored_key(&self.app_data_dir);
        self.api_configured = false;
        self.api_key_input.clear();
        self.available_models = default_free_models();
        self.key_test_msg = Some((true, "Kayıtlı API anahtarı silindi.".to_string()));
    }

    pub fn test_api_key(&mut self) {
        let key = if !self.api_key_input.trim().is_empty() {
            Some(self.api_key_input.trim().to_string())
        } else {
            dpapi::read_stored_key(&self.app_data_dir)
        };
        let Some(k) = key else {
            self.key_test_msg = Some((false, "Önce AIza... anahtarını yapıştır.".to_string()));
            return;
        };
        self.key_test_busy = true;
        self.key_test_msg = None;
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = gemini::test_api_key(&k).await;
            let _ = tx.send(AsyncMsg::KeyTestResult(res));
        });
    }

    pub fn refresh_free_models(&mut self, silent: bool) {
        let Some(key) = dpapi::read_stored_key(&self.app_data_dir) else {
            self.available_models = default_free_models();
            if !silent {
                self.notify("Canlı model listesi için önce ücretsiz API anahtarı ekle.");
            }
            return;
        };
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = gemini::list_active_free_models(&key).await;
            let _ = tx.send(AsyncMsg::ModelsResult(res, silent));
        });
    }

    pub fn send_chat_message(&mut self, text: String) {
        let Some(key) = dpapi::read_stored_key(&self.app_data_dir) else {
            self.show_key_modal = true;
            self.notify("Sohbet için önce ücretsiz Gemini API anahtarını ekle.");
            return;
        };

        self.chat_items.push(ChatUiItem::User(text.clone()));
        let history = self.chat_history.clone();
        self.chat_history.push(ChatHistoryEntry {
            role: "user".to_string(),
            content: text.clone(),
        });
        self.ai_busy = true;

        let model = self.selected_model.clone();
        let exams = self.data.exams.clone();
        let branches = self.data.branches.clone();
        let field = self.forecast_field.clone();
        let target_rank = self.target_rank;
        let tx = self.tx.clone();

        self.rt.spawn(async move {
            let res = gemini::request_chat(
                &key,
                &model,
                &text,
                &history,
                &exams,
                &branches,
                &field,
                target_rank,
            )
            .await;
            let _ = tx.send(AsyncMsg::ChatResult(res));
        });
    }

    pub fn send_flux_image(&mut self, prompt: String) {
        let wait = gemini::flux_cooldown_remaining_secs();
        if wait > 0 {
            self.notify(format!(
                "Ücretsiz Flux dakikada 1 görsel üretir. {wait} saniye bekle."
            ));
            return;
        }
        self.chat_items.push(ChatUiItem::User(prompt.clone()));
        self.ai_busy = true;
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = gemini::generate_free_flux_image(&prompt).await;
            let _ = tx.send(AsyncMsg::ImageResult(res));
        });
    }

    pub fn request_full_report(&mut self) {
        let Some(key) = dpapi::read_stored_key(&self.app_data_dir) else {
            self.show_key_modal = true;
            self.notify("Rapor için önce ücretsiz Gemini API anahtarını ekle.");
            return;
        };
        self.report_busy = true;
        let model = if self.selected_model == "free-flux" {
            "gemini-3.5-flash-lite".to_string()
        } else {
            self.selected_model.clone()
        };
        let exams = self.data.exams.clone();
        let branches = self.data.branches.clone();
        let field = self.forecast_field.clone();
        let target_rank = self.target_rank;
        let tx = self.tx.clone();

        self.rt.spawn(async move {
            let res =
                gemini::request_analysis(&key, &model, &exams, &branches, &field, target_rank)
                    .await;
            let _ = tx.send(AsyncMsg::ReportResult(res));
        });
    }

    pub fn check_updates(&mut self, silent: bool) {
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let res = updater::check_for_update().await;
            let _ = tx.send(AsyncMsg::UpdateCheck(res, silent));
        });
    }

    pub fn start_update_install(&mut self) {
        let Some(info) = self.available_update.clone() else {
            return;
        };
        self.update_downloading = Some(0.0);
        let (ptx, prx) = mpsc::channel();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let forwarder = tokio::task::spawn_blocking(move || {
                while let Ok(p) = prx.recv() {
                    let _ = tx.send(AsyncMsg::UpdateProgress(p));
                }
            });
            updater::download_and_install(&info.url, ptx).await;
            let _ = forwarder.await;
        });
    }

    fn drain_async_messages(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                AsyncMsg::ChatResult(res) => {
                    self.ai_busy = false;
                    match res {
                        Ok(ans) => {
                            self.chat_history.push(ChatHistoryEntry {
                                role: "assistant".to_string(),
                                content: ans.text.clone(),
                            });
                            if self.chat_history.len() > 30 {
                                let drop_n = self.chat_history.len() - 30;
                                self.chat_history.drain(0..drop_n);
                            }
                            self.chat_items.push(ChatUiItem::Assistant {
                                text: ans.text,
                                model: ans.model,
                                is_error: false,
                            });
                        }
                        Err(err) => {
                            self.chat_items.push(ChatUiItem::Assistant {
                                text: err,
                                model: String::new(),
                                is_error: true,
                            });
                        }
                    }
                }
                AsyncMsg::ReportResult(res) => {
                    self.report_busy = false;
                    match res {
                        Ok(ans) => {
                            self.report_model = ans.model;
                            self.report_text = Some(ans.text);
                        }
                        Err(err) => self.notify(err),
                    }
                }
                AsyncMsg::ImageResult(res) => {
                    self.ai_busy = false;
                    match res {
                        Ok(img) => {
                            let tex_name = format!("flux_{}", uuid::Uuid::new_v4());
                            if let Some(tex) = load_texture_from_bytes(ctx, &tex_name, &img.bytes) {
                                self.chat_items.push(ChatUiItem::Image {
                                    texture: tex,
                                    bytes: img.bytes,
                                    prompt: img.prompt,
                                    model: img.model,
                                });
                            } else {
                                self.chat_items.push(ChatUiItem::Assistant {
                                    text: "Görsel çözümlenemedi. 1 dakika sonra tekrar dene."
                                        .to_string(),
                                    model: String::new(),
                                    is_error: true,
                                });
                            }
                        }
                        Err(err) => {
                            self.chat_items.push(ChatUiItem::Assistant {
                                text: err,
                                model: String::new(),
                                is_error: true,
                            });
                        }
                    }
                }
                AsyncMsg::ModelsResult(res, silent) => match res {
                    Ok(models) => {
                        self.available_models = models;
                        if !self.available_models.iter().any(|m| m.id == self.selected_model) {
                            self.selected_model = self
                                .available_models
                                .first()
                                .map(|m| m.id.clone())
                                .unwrap_or_else(|| "gemini-3.5-flash-lite".to_string());
                        }
                        if !silent {
                            self.notify(format!(
                                "{} aktif ücretsiz model güncellendi.",
                                self.available_models.len()
                            ));
                        }
                    }
                    Err(e) => {
                        if !silent {
                            self.notify(e);
                        }
                    }
                },
                AsyncMsg::KeyTestResult(res) => {
                    self.key_test_busy = false;
                    match res {
                        Ok(count) => {
                            self.key_test_msg = Some((
                                true,
                                format!("Bağlantı başarılı! {count} ücretsiz Gemini modeli aktif."),
                            ));
                        }
                        Err(e) => {
                            self.key_test_msg = Some((false, e));
                        }
                    }
                }
                AsyncMsg::UpdateCheck(res, silent) => match res {
                    Ok(Some(info)) => {
                        self.available_update = Some(info);
                    }
                    Ok(None) => {
                        if !silent {
                            self.notify(format!("YKS Studio güncel (v{CURRENT_VERSION})."));
                        }
                    }
                    Err(e) => {
                        if !silent {
                            self.notify(e);
                        }
                    }
                },
                AsyncMsg::UpdateProgress(p) => match p {
                    UpdateProgress::Downloading(pct) => {
                        self.update_downloading = Some(pct);
                    }
                    UpdateProgress::Done => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    UpdateProgress::Error(e) => {
                        self.update_downloading = None;
                        self.notify(e);
                    }
                },
            }
        }
    }
}

impl eframe::App for YksStudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_async_messages(ctx);

        // YKS geri sayımı için saniyede bir hafif yenileme
        ctx.request_repaint_after(Duration::from_secs(1));

        // Global klavye kısayolları
        ctx.input(|i| {
            if i.key_pressed(egui::Key::Escape) {
                if self.lightbox.is_some() {
                    self.lightbox = None;
                } else if self.show_key_modal {
                    self.show_key_modal = false;
                } else if self.exam_modal.is_some() {
                    self.exam_modal = None;
                }
            }
            if i.modifiers.ctrl && i.key_pressed(egui::Key::N) {
                self.open_exam_modal(None);
            }
            if i.modifiers.alt {
                if i.key_pressed(egui::Key::Num1) {
                    self.active_tab = MainTab::Exams;
                } else if i.key_pressed(egui::Key::Num2) {
                    self.active_tab = MainTab::Branches;
                } else if i.key_pressed(egui::Key::Num3) {
                    self.active_tab = MainTab::Mistakes;
                } else if i.key_pressed(egui::Key::Num4) {
                    self.active_tab = MainTab::AiStudio;
                }
            }
        });

        // Üst Header Bar
        egui::TopBottomPanel::top("yks_top_bar")
            .frame(
                egui::Frame::NONE
                    .fill(CARD)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(egui::Margin::symmetric(18, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    // Yeni YKS Studio Logosu + Marka
                    if let Some(ref tex) = self.logo_tex {
                        ui.add(
                            egui::Image::new(tex)
                                .fit_to_exact_size(egui::vec2(34.0, 34.0))
                                .corner_radius(CornerRadius::same(8)),
                        );
                    }
                    ui.vertical(|ui| {
                        ui.label(RichText::new("YKS Studio").size(14.5).strong().color(TEXT));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("TYT & AYT çalışma alanın").size(10.5).color(MUTED));
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(format!("v{CURRENT_VERSION}"))
                                            .size(9.5)
                                            .color(MUTED),
                                    )
                                    .fill(SURFACE)
                                    .corner_radius(CornerRadius::same(5)),
                                )
                                .on_hover_text("Güncellemeleri kontrol et")
                                .clicked()
                            {
                                self.check_updates(false);
                            }
                        });
                    });

                    ui.add_space(18.0);

                    // YKS 2027 Canlı Geri Sayım
                    let (d, h, m, s) = yks_2027_countdown();
                    egui::Frame::NONE
                        .fill(SURFACE)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .corner_radius(CornerRadius::same(18))
                        .inner_margin(egui::Margin::symmetric(12, 5))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("YKS 2027:").size(11.0).strong().color(MUTED));
                                ui.label(
                                    RichText::new(format!("{d}g · {h:02}s · {m:02}dk · {s:02}sn"))
                                        .size(11.5)
                                        .strong()
                                        .color(TEXT),
                                );
                            });
                        });

                    // Sağ Eylemler
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let add_btn = egui::Button::new(
                            RichText::new("+ Yeni Deneme")
                                .size(12.0)
                                .strong()
                                .color(Color32::BLACK),
                        )
                        .fill(TEXT)
                        .corner_radius(CornerRadius::same(10));
                        if ui.add(add_btn).on_hover_text("Ctrl+N").clicked() {
                            self.open_exam_modal(None);
                        }

                        if ui.button("Yükle").on_hover_text("JSON yedeği içe aktar").clicked() {
                            self.import_backup();
                        }
                        if ui.button("Yedekle").on_hover_text("JSON yedeği kaydet").clicked() {
                            self.export_backup();
                        }
                    });
                });
            });

        // Güncelleme Banner'ı (yeni sürüm varsa)
        if let Some(info) = self.available_update.clone() {
            egui::TopBottomPanel::top("update_banner")
                .frame(
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(24, 24, 48))
                        .stroke(Stroke::new(1.0_f32, ACCENT))
                        .inner_margin(egui::Margin::symmetric(18, 8)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Yeni sürüm hazır: YKS Studio v{}", info.version))
                                .strong()
                                .color(TEXT),
                        );
                        if !info.notes.is_empty() {
                            ui.label(RichText::new(format!("— {}", info.notes)).size(11.5).color(MUTED));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(pct) = self.update_downloading {
                                ui.add(
                                    egui::ProgressBar::new(pct)
                                        .desired_width(150.0)
                                        .text(format!("İndiriliyor %{}", (pct * 100.0) as u32)),
                                );
                            } else {
                                if ui.small_button("Sonra").clicked() {
                                    self.available_update = None;
                                }
                                let upd_btn = egui::Button::new(
                                    RichText::new("Güncelle ve Yeniden Başlat")
                                        .size(11.5)
                                        .strong()
                                        .color(Color32::BLACK),
                                )
                                .fill(GREEN)
                                .corner_radius(CornerRadius::same(8));
                                if ui.add(upd_btn).clicked() {
                                    self.start_update_install();
                                }
                            }
                        });
                    });
                });
        }

        // Alt Navigasyon Dock (4 Sekme)
        egui::TopBottomPanel::bottom("yks_bottom_dock")
            .frame(
                egui::Frame::NONE
                    .fill(CARD)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(egui::Margin::symmetric(16, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.columns(4, |cols| {
                        let items = [
                            (MainTab::Exams, "Denemeler", "Alt+1"),
                            (MainTab::Branches, "Branşlar", "Alt+2"),
                            (MainTab::Mistakes, "Hata Defteri", "Alt+3"),
                            (MainTab::AiStudio, "AI Stüdyosu", "Alt+4"),
                        ];
                        for (i, (tab, label, hint)) in items.iter().enumerate() {
                            let active = self.active_tab == *tab;
                            let btn = egui::Button::new(
                                RichText::new(*label)
                                    .size(12.5)
                                    .strong()
                                    .color(if active { Color32::BLACK } else { MUTED }),
                            )
                            .fill(if active { TEXT } else { SURFACE })
                            .min_size(egui::vec2(cols[i].available_width() - 8.0, 32.0))
                            .corner_radius(CornerRadius::same(16));
                            if cols[i].add(btn).on_hover_text(*hint).clicked() {
                                self.active_tab = *tab;
                            }
                        }
                    });
                });
            });

        // Ana İçerik
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(crate::ui::theme::BG).inner_margin(egui::Margin::same(18)))
            .show(ctx, |ui| {
                if self.active_tab == MainTab::AiStudio && self.ai_sub_tab == AiSubTab::Chat {
                    crate::ui::ai_studio::render_ai_studio_tab(self, ui);
                } else {
                    egui::ScrollArea::vertical().show(ui, |ui| match self.active_tab {
                        MainTab::Exams => crate::ui::exams::render_exams_tab(self, ui),
                        MainTab::Branches => crate::ui::branches::render_branches_tab(self, ui),
                        MainTab::Mistakes => crate::ui::mistakes::render_mistakes_tab(self, ui),
                        MainTab::AiStudio => crate::ui::ai_studio::render_ai_studio_tab(self, ui),
                    });
                }
            });

        // Modallar
        crate::ui::modals::render_modals(self, ctx);

        // Toast Bildirimi
        if let Some((ref msg, ts)) = self.toast {
            if ts.elapsed() < Duration::from_secs(3) {
                egui::Area::new(egui::Id::new("yks_toast"))
                    .anchor(egui::Align2::RIGHT_TOP, [-18.0, 66.0])
                    .show(ctx, |ui| {
                        egui::Frame::NONE
                            .fill(Color32::from_rgb(28, 28, 36))
                            .stroke(Stroke::new(1.0_f32, ACCENT))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(egui::Margin::symmetric(14, 9))
                            .show(ui, |ui| {
                                ui.label(RichText::new(msg).size(12.5).color(TEXT));
                            });
                    });
            } else {
                self.toast = None;
            }
        }
    }
}

fn load_texture_from_bytes(
    ctx: &egui::Context,
    name: &str,
    bytes: &[u8],
) -> Option<TextureHandle> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_image = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture(name, color_image, TextureOptions::LINEAR))
}
