# YKS Studio

YKS Studio, Windows için bir TYT ve AYT deneme takip uygulamasıdır. Genel ve branş denemelerini kaydedebilir, net değişimlerini grafiklerle izleyebilir ve hata defterinde tekrar gerektiren konuları işaretleyebilirsiniz.

[Windows x64 için son sürümü indir](https://github.com/rradaa/YKS-Studio/releases/latest) · [1.4.8 sürüm notları](https://github.com/rradaa/YKS-Studio/releases/tag/v1.4.8)

## Kurulum ve güncelleme

1. Sürüm sayfasından adı `x64-setup.exe` ile biten kurucuyu indirin. `.sig` ve `latest.json` dosyaları otomatik güncelleyici içindir.
2. Kurucuyu çalıştırın. Uygulama geçerli Windows kullanıcısı için kurulur.
3. Sonraki sürümlerde uygulamanın sunduğu güncelleme seçeneğini kullanabilirsiniz. Güncellemeden önce açık çalışmalarınızı kaydedin.

## İlk kullanım

- **Denemeler** bölümünden TYT veya AYT denemesi ekleyin. Branş denemelerinde tek bir ders seçebilirsiniz.
- **Hata defteri** üzerinden hatalarınızı konuya göre takip edin. Tekrarı tamamladığınızda kaydı kapatabilir, gerektiğinde yeniden açabilirsiniz.
- **AI Stüdyo** ile sohbet edebilir, denemeleriniz için analiz isteyebilir ve görsel oluşturabilirsiniz. Çevrimiçi özellikler internet bağlantısı ve seçtiğiniz hizmete göre API anahtarı gerektirir. Analiz için gönderdiğiniz bilgiler ilgili hizmet tarafından işlenir.
- **Fotoğraf Stüdyosu** ile görsel düzenleyebilir, ekran çizim araçlarıyla soru çözümü yapabilirsiniz.

## Veriler ve yedekleme

Denemeler, ayarlar, sohbet geçmişi ve galeri yerel kullanıcı klasöründe tutulur. Windows'ta klasörü açmak için Dosya Gezgini'nin adres çubuğuna `%APPDATA%\com.tytstudio.desktop` yazın.

JSON dışa aktarma ve içe aktarma işlemleri denemeleri, branş kayıtlarını ve hata defteri bilgilerini kapsar. Sohbet geçmişi ve galeri bu yedeğe dahil değildir. Tüm yerel dosyaları yedeklemek için uygulamayı sistem tepsisinden de kapattıktan sonra veri klasörünü kopyalayın. API anahtarı Windows DPAPI ile korunur ve başka bir kullanıcı hesabında yeniden girilmesi gerekebilir.

## Geliştirme

Windows üzerinde Rust stable (MSVC), Visual Studio C++ derleme araçları ve WebView2 gerekir. Ön yüz statik HTML, CSS ve JavaScript kullanır. JavaScript testleri için ayrıca Node.js gerekir.

Proje kökünden testleri çalıştırın ve Windows uygulamasını derleyin.

```powershell
node tests/lists.cjs
node tests/rendering.cjs
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo build --locked --release --manifest-path src-tauri/Cargo.toml
```

Çıktı dosyası `src-tauri/target/release/yks-studio.exe` olur. Önceki sürüm etiketi yerel depoda varsa `node tests/lists.cjs v1.4.7` komutu eski ve yeni liste çıktılarını karşılaştırır. `node tests/rendering.cjs --bench` uzun çizgilerde nokta yumuşatma süresini ölçer. Bu ölçümler ekranın tamamının çizim süresini kapsamaz.

## Sürüm yayımlama

Cargo, Tauri ve ayarlarda görünen sürüm numaraları birlikte güncellenir. `v` ile başlayan sürüm etiketleri [GitHub Actions iş akışını](.github/workflows/release.yml) tetikler. İş akışı Windows NSIS kurucusunu, güncelleyici imzasını ve güncelleme bildirim dosyasını yayımlar. Özel imzalama anahtarını ve parolasını yalnızca GitHub Actions sırlarında saklayın.
