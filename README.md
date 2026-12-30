# YKS Studio

YKS Studio, Windows için bir TYT ve AYT deneme takip uygulamasıdır. Genel ve branş denemelerini kaydedebilir, net değişimlerini grafiklerle izleyebilir ve hata defterinde tekrar gerektiren konuları işaretleyebilirsiniz.

[Windows x64 için son sürümü indir](https://github.com/rradaa/YKS-Studio/releases/latest) · [1.5.0 sürüm notları](https://github.com/rradaa/YKS-Studio/releases/tag/v1.5.0)

## PDF Stüdyo

Üst çubuktaki **PDF** düğmesi veya **Alt+5** ile açılır. **Ctrl+O** ile bir veya birkaç PDF seçin. Yıldızlı sekmeler başta kalır. Kapatmak için önce yıldızı kaldırın.

| İşlem | Kullanım |
| --- | --- |
| Sekme değiştir | Ctrl+Tab veya Ctrl+Shift+Tab |
| Sayfaları karşılaştır | Sayfa sayısını seçip **Böl** ile en fazla 12 panel açın. Başka bir sekme seçerek farklı belgeleri karşılaştırabilirsiniz. |
| Sayfa değiştir | Sağ ve sol oklar, Page Up / Page Down, sayfa numarası veya önizleme |
| Yakınlaştır | Ctrl +/− veya Ctrl ve fare tekerleği. F11 tam ekranı açıp kapatır. Yüzdeye tıklayarak genişliğe sığdırın. |
| Ara | Ctrl+F ile metin, yorum veya açık dosyalarda arayın. Sonuca tıklayarak eşleşmeye gidin. |
| Çiz ve geri al | Mevcut kalem modunda şeffaf zemin üzerinde çizin. Ctrl+Z etkin sayfadaki son çizgiyi kaldırır. Şeritte ✎ çizimi, ◆ yer imini gösterir. |
| Büyüt ve odaklan | İmleci PDF üzerinde tutup **M** tuşuna basılı tutun veya **Odak** ile bir alan çizin. Esc etkin aracı kapatır. |

Açık PDF kopyaları, yer imleri ve çizimler bu cihazdaki uygulama profilinde saklanır. Sekmeyi kapatmak yerel PDF kopyasını kaldırır. Aynı içerikteki dosya tekrar açıldığında çizimler ve yer imleri geri gelir. Ctrl+S ile PDF’yi, Ctrl+Shift+S ile bir kopyasını kaydedin. Parolalı belgelerde işaretlemeler uygulamada saklanır. PDF verileri deneme yedeğine dahil değildir.

**İşaretle** ile not ve metin ekleyin. Vurgulama veya çizgi için alanı sürükleyin. **Düzenle** ile işaretlemeye tıklayın. **OCR** Türkçe ve İngilizce çalışır. Gemini ile taramada seçili sayfanın görüntüsü, özette belge metni, sohbette ilgili bölümler Gemini’ye gönderilir.

Görüntüleyici çevrimdışı [PDF.js](https://github.com/mozilla/pdf.js) kullanır. Dağıtım ve lisans dosyaları `frontend/vendor/pdfjs` altındadır. Uçtan uca test için Edge kurulu bir ortamda `playwright-core` ve `pdf-lib` modülleriyle `node tests/pdf-viewer.cjs` çalıştırın.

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
