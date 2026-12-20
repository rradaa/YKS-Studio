use chrono::{Local, NaiveDateTime, TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubjectDef {
    pub id: &'static str,
    pub label: &'static str,
    pub short_label: &'static str,
    pub max_questions: u32,
}

pub const TYT_SUBJECTS: &[SubjectDef] = &[
    SubjectDef { id: "turkce", label: "Türkçe", short_label: "Türkçe", max_questions: 40 },
    SubjectDef { id: "sosyal", label: "Sosyal Bilimler", short_label: "Sosyal", max_questions: 20 },
    SubjectDef { id: "matematik", label: "Temel Matematik", short_label: "Matematik", max_questions: 40 },
    SubjectDef { id: "fen", label: "Fen Bilimleri", short_label: "Fen", max_questions: 20 },
];

pub const AYT_SAY: &[SubjectDef] = &[
    SubjectDef { id: "aytMat", label: "AYT Matematik", short_label: "AYT Mat", max_questions: 40 },
    SubjectDef { id: "fizik", label: "Fizik", short_label: "Fizik", max_questions: 14 },
    SubjectDef { id: "kimya", label: "Kimya", short_label: "Kimya", max_questions: 13 },
    SubjectDef { id: "biyoloji", label: "Biyoloji", short_label: "Biyoloji", max_questions: 13 },
];

pub const AYT_EA: &[SubjectDef] = &[
    SubjectDef { id: "aytMat", label: "AYT Matematik", short_label: "AYT Mat", max_questions: 40 },
    SubjectDef { id: "edebiyat", label: "Türk Dili ve Edebiyatı", short_label: "Edebiyat", max_questions: 24 },
    SubjectDef { id: "tarih1", label: "Tarih-1", short_label: "Tarih-1", max_questions: 10 },
    SubjectDef { id: "cografya1", label: "Coğrafya-1", short_label: "Coğrafya-1", max_questions: 6 },
];

pub const AYT_SOZ: &[SubjectDef] = &[
    SubjectDef { id: "edebiyat", label: "Türk Dili ve Edebiyatı", short_label: "Edebiyat", max_questions: 24 },
    SubjectDef { id: "tarih1", label: "Tarih-1", short_label: "Tarih-1", max_questions: 10 },
    SubjectDef { id: "cografya1", label: "Coğrafya-1", short_label: "Coğrafya-1", max_questions: 6 },
    SubjectDef { id: "tarih2", label: "Tarih-2", short_label: "Tarih-2", max_questions: 11 },
    SubjectDef { id: "cografya2", label: "Coğrafya-2", short_label: "Coğrafya-2", max_questions: 11 },
    SubjectDef { id: "felsefe", label: "Felsefe Grubu", short_label: "Felsefe", max_questions: 12 },
    SubjectDef { id: "din", label: "Din Kültürü", short_label: "Din", max_questions: 6 },
];

pub const AYT_DIL: &[SubjectDef] = &[
    SubjectDef { id: "ydt", label: "YDT (İngilizce)", short_label: "YDT", max_questions: 80 },
];

pub const BRANCH_TYT: &[SubjectDef] = &[
    SubjectDef { id: "turkce", label: "Türkçe (40 Soru)", short_label: "Türkçe", max_questions: 40 },
    SubjectDef { id: "matematik", label: "Temel Matematik (40 Soru)", short_label: "Matematik", max_questions: 40 },
    SubjectDef { id: "geometri", label: "Geometri (10 Soru)", short_label: "Geometri", max_questions: 10 },
    SubjectDef { id: "sosyal", label: "Sosyal Bilimler (20 Soru)", short_label: "Sosyal", max_questions: 20 },
    SubjectDef { id: "tarih", label: "Tarih (5 Soru)", short_label: "Tarih", max_questions: 5 },
    SubjectDef { id: "cografya", label: "Coğrafya (5 Soru)", short_label: "Coğrafya", max_questions: 5 },
    SubjectDef { id: "felsefe", label: "Felsefe (5 Soru)", short_label: "Felsefe", max_questions: 5 },
    SubjectDef { id: "din", label: "Din Kültürü (5 Soru)", short_label: "Din", max_questions: 5 },
    SubjectDef { id: "fen", label: "Fen Bilimleri (20 Soru)", short_label: "Fen", max_questions: 20 },
    SubjectDef { id: "fizik", label: "Fizik (TYT - 7 Soru)", short_label: "TYT Fizik", max_questions: 7 },
    SubjectDef { id: "kimya", label: "Kimya (TYT - 7 Soru)", short_label: "TYT Kimya", max_questions: 7 },
    SubjectDef { id: "biyoloji", label: "Biyoloji (TYT - 6 Soru)", short_label: "TYT Biyoloji", max_questions: 6 },
];

pub const BRANCH_AYT: &[SubjectDef] = &[
    SubjectDef { id: "aytMat", label: "AYT Matematik (40 Soru)", short_label: "AYT Mat", max_questions: 40 },
    SubjectDef { id: "fizik", label: "Fizik (AYT - 14 Soru)", short_label: "AYT Fizik", max_questions: 14 },
    SubjectDef { id: "kimya", label: "Kimya (AYT - 13 Soru)", short_label: "AYT Kimya", max_questions: 13 },
    SubjectDef { id: "biyoloji", label: "Biyoloji (AYT - 13 Soru)", short_label: "AYT Biyoloji", max_questions: 13 },
    SubjectDef { id: "edebiyat", label: "Edebiyat (24 Soru)", short_label: "Edebiyat", max_questions: 24 },
    SubjectDef { id: "tarih1", label: "Tarih-1 (10 Soru)", short_label: "Tarih-1", max_questions: 10 },
    SubjectDef { id: "cografya1", label: "Coğrafya-1 (6 Soru)", short_label: "Coğrafya-1", max_questions: 6 },
    SubjectDef { id: "tarih2", label: "Tarih-2 (11 Soru)", short_label: "Tarih-2", max_questions: 11 },
    SubjectDef { id: "cografya2", label: "Coğrafya-2 (11 Soru)", short_label: "Coğrafya-2", max_questions: 11 },
    SubjectDef { id: "felsefeGrubu", label: "Felsefe Grubu (12 Soru)", short_label: "Felsefe Gr.", max_questions: 12 },
    SubjectDef { id: "dinAyt", label: "Din Kültürü (AYT - 6 Soru)", short_label: "AYT Din", max_questions: 6 },
    SubjectDef { id: "ydt", label: "YDT / Yabancı Dil (80 Soru)", short_label: "YDT", max_questions: 80 },
];

pub const ERROR_TYPES: &[&str] = &[
    "Bilgi eksiği",
    "Konu eksiği",
    "İşlem hatası",
    "Dikkat hatası",
    "Süre yönetimi",
    "Yanlış yorumlama",
    "Boş bıraktım",
];

pub fn subjects_for(exam_type: &str, field: &str) -> &'static [SubjectDef] {
    if exam_type == "ayt" {
        match field {
            "ea" => AYT_EA,
            "soz" => AYT_SOZ,
            "dil" => AYT_DIL,
            _ => AYT_SAY,
        }
    } else {
        TYT_SUBJECTS
    }
}

pub fn branch_subjects_for(exam_type: &str) -> &'static [SubjectDef] {
    if exam_type == "ayt" {
        BRANCH_AYT
    } else {
        BRANCH_TYT
    }
}

pub fn field_name(field: &str) -> &'static str {
    match field {
        "ea" => "Eşit Ağırlık (EA)",
        "soz" => "Sözel (SÖZ)",
        "dil" => "Yabancı Dil (DİL)",
        _ => "Sayısal (SAY)",
    }
}

pub fn subject_label_by_id(id: &str) -> &str {
    for list in [TYT_SUBJECTS, AYT_SAY, AYT_EA, AYT_SOZ, AYT_DIL, BRANCH_TYT, BRANCH_AYT] {
        if let Some(s) = list.iter().find(|s| s.id == id) {
            return s.short_label;
        }
    }
    id
}

pub fn topics_for(subject_id: &str) -> &'static [&'static str] {
    match subject_id {
        "turkce" => &[
            "Paragrafta Anlam", "Sözcükte Anlam", "Cümlede Anlam", "Yazım Kuralları",
            "Noktalama İşaretleri", "Ses Bilgisi", "Sözcükte Yapı", "Fiil / Fiilimsi",
            "Cümlenin Ögeleri", "Cümle Türleri", "Sözel Mantık", "Anlatım Bozukluğu",
        ],
        "matematik" => &[
            "Temel Kavramlar", "Sayı Basamakları", "Bölme - Bölünebilme", "EBOB - EKOK",
            "Rasyonel Sayılar", "Basit Eşitsizlikler", "Mutlak Değer", "Üslü İfadeler",
            "Köklü İfadeler", "Çarpanlara Ayırma", "Oran - Orantı", "Problemler",
            "Kümeler", "Fonksiyonlar", "Polinomlar", "Permütasyon - Kombinasyon", "Olasılık",
        ],
        "geometri" => &[
            "Üçgende Açılar", "Özel Üçgenler", "Eşlik ve Benzerlik", "Üçgende Alan",
            "Çokgenler & Dörtgenler", "Çember ve Daire", "Analitik Geometri", "Katı Cisimler",
        ],
        "sosyal" => &["Tarih", "Coğrafya", "Felsefe", "Din Kültürü"],
        "fen" => &["Fizik", "Kimya", "Biyoloji"],
        "fizik" => &[
            "Madde ve Özellikleri", "Kaldırma Kuvveti & Basınç", "Isı ve Sıcaklık",
            "Hareket & Newton Yasaları", "İş, Güç, Enerji", "Elektrik ve Manyetizma",
            "Dalgalar", "Optik", "Çembersel Hareket", "Modern Fizik",
        ],
        "kimya" => &[
            "Atom ve Periyodik Sistem", "Kimyasal Türler", "Mol Kavramı", "Karışımlar",
            "Asitler, Bazlar, Tuzlar", "Gazlar", "Kimyasal Denge", "Elektrokimya", "Organik Kimya",
        ],
        "biyoloji" => &[
            "Hücre ve Organeller", "Hücre Bölünmeleri", "Kalıtım", "Ekosistem",
            "Sistemler", "Nükleik Asitler & Protein Sentezi", "Fotosentez & Solunum",
        ],
        "aytMat" => &[
            "Fonksiyon Uygulamaları", "İkinci Dereceden Denklemler", "Parabol", "Eşitsizlikler",
            "Trigonometri", "Logaritma", "Diziler", "Limit ve Süreklilik",
            "Türev", "İntegral", "Analitik Geometri", "Olasılık & Binom",
        ],
        "edebiyat" => &[
            "Şiir Bilgisi", "Edebi Sanatlar", "Halk Edebiyatı", "Divan Edebiyatı",
            "Tanzimat", "Servetifünun", "Milli Edebiyat", "Cumhuriyet Dönemi",
        ],
        "tarih" | "tarih1" | "tarih2" => &[
            "İlk Çağ & Türk Tarihi", "İslam Tarihi", "Osmanlı Tarihi",
            "Milli Mücadele", "Atatürk İlke ve İnkılapları", "Çağdaş Dünya Tarihi",
        ],
        "cografya" | "cografya1" | "cografya2" => &[
            "Harita & İklim", "İç ve Dış Kuvvetler", "Nüfus ve Yerleşme",
            "Türkiye Ekonomisi", "Bölgeler ve Küresel Ticaret", "Doğal Afetler",
        ],
        "felsefe" | "felsefeGrubu" => &["Ontoloji", "Epistemoloji", "Etik", "Mantık", "Psikoloji", "Sosyoloji"],
        "din" | "dinAyt" => &["İnanç & İbadet", "Ahlak", "İslam Düşüncesi", "Dinler Tarihi"],
        "ydt" => &["Kelime Bilgisi", "Gramer", "Cloze Test", "Çeviri", "Paragraf", "Diyalog"],
        _ => &["Genel Tekrar", "Diğer"],
    }
}

pub fn calc_net(correct: u32, wrong: u32) -> f64 {
    let raw = correct as f64 - (wrong as f64 / 4.0);
    (raw * 100.0).round() / 100.0
}

pub fn today_iso() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

pub fn fmt_net(v: f64) -> String {
    if (v - v.round()).abs() < 0.005 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v:.2}").trim_end_matches('0').trim_end_matches('.').replace('.', ",")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SubjectScore {
    #[serde(default)]
    pub correct: u32,
    #[serde(default)]
    pub wrong: u32,
    #[serde(default)]
    pub net: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MistakeEntry {
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub topic: String,
    #[serde(rename = "type", default)]
    pub error_type: String,
    #[serde(default = "default_one")]
    pub count: u32,
}

fn default_one() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExamRecord {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub duration: u32,
    #[serde(default = "default_tyt")]
    pub exam_type: String,
    #[serde(default = "default_say")]
    pub field: String,
    #[serde(default)]
    pub total: f64,
    #[serde(default)]
    pub mistakes: Vec<MistakeEntry>,
    /// Eski ve yeni tüm ders skorlarını (`turkce`, `aytMat` vb.) düz JSON alanları olarak saklar
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

fn default_tyt() -> String {
    "tyt".to_string()
}

fn default_say() -> String {
    "say".to_string()
}

impl ExamRecord {
    pub fn get_score(&self, subject_id: &str) -> SubjectScore {
        self.extra
            .get(subject_id)
            .and_then(|v| serde_json::from_value::<SubjectScore>(v.clone()).ok())
            .unwrap_or_default()
    }

    pub fn set_score(&mut self, subject_id: &str, score: SubjectScore) {
        if let Ok(val) = serde_json::to_value(score) {
            self.extra.insert(subject_id.to_string(), val);
        }
    }

    pub fn exam_label(&self) -> String {
        if self.exam_type == "ayt" {
            format!("AYT · {}", field_name(&self.field))
        } else {
            "TYT".to_string()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BranchRecord {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_tyt")]
    pub exam_type: String,
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub date: String,
    #[serde(default = "default_forty")]
    pub questions: u32,
    #[serde(default)]
    pub duration: u32,
    #[serde(default)]
    pub correct: u32,
    #[serde(default)]
    pub wrong: u32,
    #[serde(default)]
    pub net: f64,
    #[serde(default)]
    pub mistakes: Vec<MistakeEntry>,
}

fn default_forty() -> u32 {
    40
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StudioData {
    #[serde(default)]
    pub exams: Vec<ExamRecord>,
    #[serde(default)]
    pub branches: Vec<BranchRecord>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QuickParsedSubject {
    pub id: &'static str,
    pub short_label: &'static str,
    pub max_questions: u32,
    pub correct: u32,
    pub wrong: u32,
    pub net: f64,
    pub over_limit: bool,
}

fn extract_u32_tokens(input: &str) -> Vec<u32> {
    let mut nums = Vec::new();
    let mut cur = String::new();
    for ch in input.chars() {
        if ch.is_ascii_digit() {
            cur.push(ch);
        } else if !cur.is_empty() {
            if let Ok(n) = cur.parse::<u32>() {
                nums.push(n);
            }
            cur.clear();
        }
    }
    if !cur.is_empty() {
        if let Ok(n) = cur.parse::<u32>() {
            nums.push(n);
        }
    }
    nums
}

/// "30 2 20 2" gibi girdiyi aktif sınav derslerine sırasıyla (D, Y) çiftleri olarak ayrıştırır.
pub fn parse_quick_exam(input: &str, exam_type: &str, field: &str) -> Vec<QuickParsedSubject> {
    let nums = extract_u32_tokens(input);
    if nums.is_empty() {
        return Vec::new();
    }
    let catalog = subjects_for(exam_type, field);
    let mut out = Vec::new();
    for (idx, sub) in catalog.iter().enumerate() {
        let d_idx = idx * 2;
        if d_idx >= nums.len() {
            break;
        }
        let correct = nums[d_idx];
        let wrong = nums.get(d_idx + 1).copied().unwrap_or(0);
        let net = calc_net(correct, wrong);
        out.push(QuickParsedSubject {
            id: sub.id,
            short_label: sub.short_label,
            max_questions: sub.max_questions,
            correct,
            wrong,
            net,
            over_limit: correct + wrong > sub.max_questions,
        });
    }
    out
}

/// "32 4" -> (32, 4, None), "32 4 45" -> (32, 4, Some(45))
pub fn parse_quick_branch(input: &str) -> Option<(u32, u32, Option<u32>)> {
    let nums = extract_u32_tokens(input);
    if nums.is_empty() {
        return None;
    }
    let correct = nums[0];
    let wrong = nums.get(1).copied().unwrap_or(0);
    let duration = nums.get(2).copied();
    Some((correct, wrong, duration))
}

#[derive(Debug, Clone)]
pub struct ForecastResult {
    pub tyt_count: usize,
    pub ayt_count: usize,
    pub tyt_avg_net: f64,
    pub ayt_avg_net: f64,
    pub estimated_score: f64,
    pub center_rank: u64,
    pub low_rank: u64,
    pub high_rank: u64,
    pub progress_ratio: f32,
}

pub fn calculate_forecast(
    exams: &[ExamRecord],
    field: &str,
    diploma: f64,
    target_rank: u64,
    half_obp: bool,
) -> Option<ForecastResult> {
    let mut tyt: Vec<&ExamRecord> = exams.iter().filter(|e| e.exam_type != "ayt").collect();
    tyt.sort_by(|a, b| b.date.cmp(&a.date));
    tyt.truncate(5);

    let mut ayt: Vec<&ExamRecord> = exams
        .iter()
        .filter(|e| e.exam_type == "ayt" && e.field == field)
        .collect();
    ayt.sort_by(|a, b| b.date.cmp(&a.date));
    ayt.truncate(5);

    if tyt.is_empty() && ayt.is_empty() {
        return None;
    }

    let avg_of = |list: &[&ExamRecord], id: &str| -> f64 {
        if list.is_empty() {
            return 0.0;
        }
        list.iter().map(|e| e.get_score(id).net).sum::<f64>() / list.len() as f64
    };

    let t_tur = avg_of(&tyt, "turkce");
    let t_mat = avg_of(&tyt, "matematik");
    let t_sos = avg_of(&tyt, "sosyal");
    let t_fen = avg_of(&tyt, "fen");
    let tyt_avg_net = t_tur + t_mat + t_sos + t_fen;
    let tyt_points = t_tur * 1.32 + t_mat * 1.32 + t_sos * 1.36 + t_fen * 1.36;

    let weights: &[(&str, f64)] = match field {
        "ea" => &[("aytMat", 3.0), ("edebiyat", 3.0), ("tarih1", 2.8), ("cografya1", 20.0 / 6.0)],
        "soz" => &[
            ("edebiyat", 3.0), ("tarih1", 2.8), ("cografya1", 20.0 / 6.0),
            ("tarih2", 32.0 / 11.0), ("cografya2", 32.0 / 11.0), ("felsefe", 32.0 / 12.0), ("din", 4.0),
        ],
        "dil" => &[("ydt", 3.0)],
        _ => &[("aytMat", 3.0), ("fizik", 40.0 / 14.0), ("kimya", 40.0 / 13.0), ("biyoloji", 40.0 / 13.0)],
    };

    let mut ayt_avg_net = 0.0;
    let mut ayt_points = 0.0;
    for (id, coef) in weights {
        let n = avg_of(&ayt, id);
        ayt_avg_net += n;
        ayt_points += n * coef;
    }

    let grade = diploma.clamp(50.0, 100.0);
    let obp = grade * 5.0 * if half_obp { 0.06 } else { 0.12 };
    let estimated_score = 100.0 + tyt_points + ayt_points + obp;

    let population: f64 = match field {
        "ea" => 1_421_290.0,
        "soz" => 1_085_698.0,
        "dil" => 132_826.0,
        _ => 1_135_718.0,
    };
    let z = (estimated_score - 300.0) / 68.0;
    let tail = 1.0 / (1.0 + (1.702 * z).exp());
    let center_rank = (tail * population).round().max(1.0) as u64;
    let low_rank = ((center_rank as f64) * 0.62).round().max(1.0) as u64;
    let high_rank = ((center_rank as f64) * 1.55).round().min(population) as u64;
    let target = target_rank.max(1) as f64;
    let progress_ratio = ((target / center_rank as f64) as f32).clamp(0.03, 1.0);

    Some(ForecastResult {
        tyt_count: tyt.len(),
        ayt_count: ayt.len(),
        tyt_avg_net,
        ayt_avg_net,
        estimated_score,
        center_rank,
        low_rank,
        high_rank,
        progress_ratio,
    })
}

pub fn yks_2027_countdown() -> (i64, i64, i64, i64) {
    let target_naive = NaiveDateTime::parse_from_str("2027-06-19 10:15:00", "%Y-%m-%d %H:%M:%S")
        .expect("valid YKS date");
    let target = Local
        .from_local_datetime(&target_naive)
        .single()
        .unwrap_or_else(Local::now);
    let secs = (target - Local::now()).num_seconds().max(0);
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3_600;
    let mins = (secs % 3_600) / 60;
    let rem_secs = secs % 60;
    (days, hours, mins, rem_secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_exam_parser_30_2_20_2() {
        let parsed = parse_quick_exam("30 2 20 2", "tyt", "say");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].id, "turkce");
        assert_eq!(parsed[0].correct, 30);
        assert_eq!(parsed[0].wrong, 2);
        assert_eq!(parsed[0].net, 29.5);
        assert!(!parsed[0].over_limit);

        assert_eq!(parsed[1].id, "sosyal");
        assert_eq!(parsed[1].correct, 20);
        assert_eq!(parsed[1].wrong, 2);
        assert!(parsed[1].over_limit); // Sosyal max 20, 20+2=22 aşar
    }

    #[test]
    fn quick_branch_parser_works() {
        assert_eq!(parse_quick_branch("32 4"), Some((32, 4, None)));
        assert_eq!(parse_quick_branch("32 4 45"), Some((32, 4, Some(45))));
        assert_eq!(parse_quick_branch(""), None);
    }

    #[test]
    fn calc_net_formula() {
        assert_eq!(calc_net(30, 2), 29.5);
        assert_eq!(calc_net(40, 0), 40.0);
        assert_eq!(calc_net(10, 3), 9.25);
    }
}
