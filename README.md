# YKS Studio

%100 Saf Rust (`eframe` / `egui`) ile yazılmış, sıfır WebView/HTML bağımlılıklı TYT & AYT deneme takip, branş analizi, hata defteri, puan simülasyonu ve ücretsiz Gemini AI koç masaüstü uygulaması.

## İndirme ve Kullanım

1. [Releases](https://github.com/rradaa/YKS-Studio/releases) sayfasından son sürümdeki **`YKS-Studio.exe`** dosyasını indirip doğrudan çalıştırın (kurulum gerektirmez).
2. Yeni sürüm yayınlandığında uygulama açılışta otomatik kontrol eder ve üst barda **"Güncelle ve Yeniden Başlat"** bildirimi gösterir; verileriniz ve API anahtarınız korunur.

## Özellikler

- **%100 Native Rust + GPU Arayüzü:** Anında açılış, düşük RAM, tek çalıştırılabilir dosya.
- **Hızlı Net Girişi (`30 2 20 2`):** Genel deneme eklerken `30 2 20 2` yazdığınızda sırasıyla Türkçe `30D 2Y`, Sosyal `20D 2Y` olarak otomatik dolar; branşta `32 4` veya `32 4 45` (D Y Süre) desteklenir.
- **Deneme, Branş & Hata Defteri:** Etkileşimli grafikler (`egui_plot`), tekrar eden zayıf konu haritası, YKS 2027 geri sayımı ve JSON yedekleme/yükleme.
- **Ücretsiz AI Stüdyosu:** Yalnızca ücretsiz Google AI Studio (Gemini Flash / Flash-Lite) modelleri, Windows DPAPI ile şifreli anahtar saklama ve aynı sohbet penceresinde dakikada 1 ücretsiz görsel oluşturma (Flux).
- **Klavye Kısayolları:** `Ctrl+N` yeni deneme, `Esc` modal kapat, `Alt+1..4` sekmeler arası geçiş.

## Kaynaktan Derleme

```powershell
cargo test
cargo build --release
```

## Yeni Sürüm Yayınlama

1. `Cargo.toml` içindeki `version` değerini artırın (ör. `1.1.0` → `1.1.1`).
2. Commit + tag pushlayın:
   ```powershell
   git add .
   git commit -m "v1.1.1"
   git tag v1.1.1
   git push origin main --tags
   ```
GitHub Actions otomatik olarak `YKS-Studio.exe` ve `latest.json` dosyalarını Releases sayfasına yükler.
