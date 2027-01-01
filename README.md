# YKS Studio

YKS Studio, Windows için bir TYT ve AYT deneme takip uygulamasıdır. Genel ve branş denemelerini kaydedebilir, net değişimlerini grafiklerle izleyebilir ve hata defterinde tekrar gerektiren konuları işaretleyebilirsiniz.

[Windows x64 için son sürümü indir](https://github.com/rradaa/YKS-Studio/releases/latest) · [1.5.2 sürüm notları](https://github.com/rradaa/YKS-Studio/releases/tag/v1.5.2)

## 1.5.2 ile gelenler

- **Denemeler** ekranında son denemeyi önceki bir kayıtla ders ders karşılaştırın. AYT grafiklerinde alan seçin, dönem ortalamasını ve en iyi neti görün.
- **Branş Denemeleri** kartından dersin geçmişine gidin. Son altı denemenin soru sayısı eşitse son üç denemenin ortalamasını önceki üçüyle karşılaştırın.
- **Hata Defteri** kayıtlarını ders, durum, tarih ve hata sıklığına göre inceleyin. Aynı konudaki farklı hata nedenlerini ve sayılarını görün.
- **AI Stüdyo** içinde sohbet başlıklarını ve mesaj metinlerini cihazınızda arayın. Görsel içeren sohbetleri filtreleyin.
- **PDF Stüdyo** yer imlerini arayın ve yeniden adlandırın. Ctrl+G ile sayfa numarasına, Home ve End ile ilk ve son sayfaya gidin.
- **Fotoğraf Stüdyosu** karşılaştırma ayracını klavyeyle hareket ettirin veya çift tıklayarak ortalayın.
- Windows cam efektleri ve kalem önizlemesi güncellendi. Deneme aramalarında sonuç bulunmadığında artık kayıtların boş olduğu izlenimi verilmiyor.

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

## Denemeleri karşılaştırma

**Denemelerim** ekranında 7 gün, 30 gün veya tüm kayıtları seçin. Özet, grafikler ve geçmiş aynı dönemi kullanır. AYT grafiği başlangıçta dönemdeki son denemenin alanını gösterir. Grafiğin sağ üstünden başka bir alan seçebilirsiniz.

Aynı grupta en az iki kayıt varsa grafiğin altındaki **Son denemeyi karşılaştır** bölümünü açın. Listeden eski bir denemeyi seçtiğinizde tablo, son denemenin ders ve toplam netlerinden seçilen denemenin netlerini çıkarır.

Geçmişte ad, alan ya da not arayabilir, türü seçebilir ve tarihe veya nete göre sıralayabilirsiniz. Bu seçenekler yalnızca listeyi etkiler. **Filtreleri sıfırla** zaman aralığını da tüm kayıtlara döndürür.

## Ders, hata ve sohbet geçmişi

- **Branş Denemeleri** ekranında kartın kayıt sayısına tıklayarak dersin geçmişine gidin. Kart, son altı denemede soru sayısı aynıysa son üç netin ortalaması ile önceki üçün ortalaması arasındaki farkı gösterir.
- **Hata Defteri** içinde ders ve durum filtrelerini birlikte kullanabilirsiniz. Bir konunun birden fazla hata nedeni varsa her nedenin sayısı görünür. Arama tüm nedenleri kapsar.
- **AI Stüdyo** geçmişinde başlık ve mesaj metni cihazda aranır. Görselli sohbetleri ayrıca filtreleyebilirsiniz.
- **PDF Stüdyo** içinde Ctrl+G sayfa numarasını seçer. Home ve End ilk ve son sayfaya gider. Yer imlerini ad veya sayfa numarasıyla arayın ve kalem simgesiyle yeniden adlandırın.
- **Fotoğraf Stüdyosu** içinde önce/sonra ayracına çift tıklayarak ortalayın. Ayraç odaktayken sağ ve sol oklarla birer, Shift ile onar yüzde puanı hareket ettirin. Orijinali göster düğmesi odaktayken boşluk veya Enter tuşunu basılı tutabilirsiniz.

## Veriler ve yedekleme

Denemeler, ayarlar, sohbet geçmişi ve galeri yerel kullanıcı klasöründe tutulur. Windows'ta klasörü açmak için Dosya Gezgini'nin adres çubuğuna `%APPDATA%\com.tytstudio.desktop` yazın.

JSON dışa aktarma ve içe aktarma işlemleri denemeleri, branş kayıtlarını ve hata defteri bilgilerini kapsar. Sohbet geçmişi ve galeri bu yedeğe dahil değildir. Tüm yerel dosyaları yedeklemek için uygulamayı sistem tepsisinden de kapattıktan sonra veri klasörünü kopyalayın. API anahtarı Windows DPAPI ile korunur ve başka bir kullanıcı hesabında yeniden girilmesi gerekebilir.

## Geliştirme

Windows üzerinde Rust stable (MSVC), Visual Studio C++ derleme araçları ve WebView2 gerekir. Ön yüz statik HTML, CSS ve JavaScript kullanır. JavaScript testleri için ayrıca Node.js gerekir.

Proje kökünden testleri çalıştırın ve Windows uygulamasını derleyin.

```powershell
node tests/lists.cjs
node tests/rendering.cjs
node tests/storage-queue.cjs
# Edge ve playwright-core ile
node tests/progress.cjs
node tests/sections.cjs
# Edge, playwright-core ve pdf-lib ile
node tests/optics.cjs
node tests/pdf-viewer.cjs
node tests/pdf-performance.cjs
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo build --locked --release --manifest-path src-tauri/Cargo.toml
```

Çıktı dosyası `src-tauri/target/release/yks-studio.exe` olur.

## Sürüm yayımlama

1. Sürüm numarasını Cargo.toml, Cargo.lock içindeki yks-studio paketi, tauri.conf.json ve ayarlardaki sürüm rozeti için birlikte güncelleyin. Testleri çalıştırın.
2. Windows x64 üzerinde Tauri CLI ile NSIS kurucusunu oluşturun. Güncelleyici imzası için uygulamanın açık anahtarıyla eşleşen özel anahtarı kullanın. Özel anahtarı ve parolayı depoya eklemeyin.
3. Test edilen commit için yeni bir sürüm etiketi oluşturun. Etiket tek başına yayın başlatmaz. GitHub Releases taslağına kurucuyu, onun `.sig` dosyasını ve `latest.json` bildirimini ekleyin.
4. Bildirimdeki `windows-x86_64` ve `windows-x86_64-nsis` girdilerinin aynı kurucu adresini ve imzayı içerdiğini kontrol edin. Kurucu imzasını doğruladıktan sonra taslağı yayımlayın.
