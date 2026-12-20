# TYT Studio (Rust + Tauri v2)

TYT ve AYT deneme takip, branş analizi, hata defteri, puan simülasyonu ve Gemini tarzı AI koç masaüstü uygulaması.

## Arkadaşlar İçin İndirme

1. Bu deponun sağ tarafındaki **Releases** sayfasına gidin.
2. En son sürümdeki `TYT Studio_x.x.x_x64-setup.exe` dosyasını indirip kurun.
3. Yeni bir güncelleme yayınlandığında uygulama açılışta **otomatik bildirim** gösterir ve tek tıkla günceller (verileriniz ve API anahtarınız korunur).

## İlk Kurulum (Geliştirici — Bir Kez Yapılır)

1. GitHub'da **Public** yeni bir depo oluşturun: `https://github.com/rradaa/YKS-Studio`.
2. `src-tauri/tauri.conf.json` dosyasındaki güncelleyici adresi hazırdır:
   ```json
   "endpoints": [
     "https://github.com/rradaa/YKS-Studio/releases/latest/download/latest.json"
   ]
   ```
3. GitHub deponuzda **Settings → Secrets and variables → Actions → New repository secret** bölümüne girin ve şu secret'ı ekleyin:
   - **Name:** `TAURI_SIGNING_PRIVATE_KEY`
   - **Value:** Bilgisayarınızdaki `%USERPROFILE%\.tauri\tyt-studio.key` dosyasının içeriği
4. İlk kez GitHub'a yükleyin:
   ```powershell
   git init
   git add .
   git commit -m "TYT Studio v1.0.0"
   git branch -M main
   git remote add origin https://github.com/rradaa/YKS-Studio.git
   git push -u origin main
   ```

## Yeni Güncelleme Yayınlama

1. `src-tauri/tauri.conf.json` ve `src-tauri/Cargo.toml` içindeki sürümü artırın (ör. `1.0.0` → `1.0.1`).
2. Değişiklikleri commit edip tag atarak pushlayın:
   ```powershell
   git add .
   git commit -m "v1.0.1 güncellemesi"
   git tag v1.0.1
   git push origin main --tags
   ```
3. GitHub Actions otomatik olarak Windows kurulum dosyasını + `latest.json` güncelleme manifestini derleyip **Releases** sayfasına yükler. Arkadaşınız uygulamayı açtığında güncelleme bildirimi otomatik görünür!
