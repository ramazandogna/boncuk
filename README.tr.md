<p align="center"><img src="design/icon/boncuk.svg" width="112" alt="Kırmızı ipte kobalt cam boncuk"></p>
<h1 align="center">Boncuk</h1>
<p align="center">Mac'inizin çentiğine asılan küçük ekran ve ses kaydedici.</p>
<p align="center"><a href="README.md">English</a> · <a href="docs/features.md">Özellikler</a> · <a href="docs/architecture.md">Mimari</a> · <a href="docs/design.md">Tasarım</a> · <a href="docs/roadmap.md">Yol haritası</a> · <a href="CONTRIBUTING.md">Katkı</a></p>

> **Durum: uygulama çalışıyor ama yayımlanmadı.** Henüz imzalı bir indirme yok. [Kendiniz derleyebilir](CONTRIBUTING.md#build-and-run) ya da prototipi açabilirsiniz. Nelerin denendiği, nelerin denenmediği [yol haritasında](docs/roadmap.md) yazıyor.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="design/screens/dark/desktop.webp">
  <img src="design/screens/light/desktop.webp" alt="Çentikten sarkan boncuk, açık panel ve köşede yuvarlak kamera">
</picture>

## Neden

Nazar boncuğu en gözde yere asılır, kötü bakışı üstüne alır. Bu boncuk da çentikte durur, siz isteyince ekranınıza bakar.

Kayıt uygulamalarının çoğu ya koca bir düzenleme programı ya da tek bir düğme. Boncuk aradaki işi yapar:

- **Bir cümleyi yanlış söylediniz.** Seçip yeniden söyleyin ya da atın. Düzenleme programı gerekmez.
- **Ekranda yüzünüz ve bir görsel olsun istiyorsunuz.** Sürükleyin, boyutlandırın, ızgaraya oturtun, kayıt sürerken açıp kapatın.
- **Dosya göndermek için çok büyük.** Küçültün, aynı görünsün.

## Neler yapıyor

| | |
|---|---|
| **Ekran** | Bütün ekran, tek pencere ya da seçtiğiniz alan. Saniyede 30, 60 veya 120 kare. Duraklatma. |
| **Ses** | Kayıt sırasında açılıp kapanan mikrofon ve Mac sesi. Beş kademe gürültü engelleme, YouTube ya da anlatım için ses seviyesi. |
| **Hata düzeltme** | Üstüne kaydet, yeniden söyle, at, geri al. İlk kayıt hiç değişmez. |
| **Kamera ve görsel** | Dört kamera biçimi, en boy oranı bozulmayan boyutlandırma, dokuz konum, ızgara ve mıknatıs. |
| **Oynatıcı** | Video, ses ve görsel. Çift tıkla tam ekran, hız, rakamlarla sarma, cihazda üretilen altyazı. |
| **Küçültme** | Yeni dosya kaydedilmeden önce aslıyla karşılaştırılır. |
| **Gizlilik** | Hesap, sunucu, takip yok. Kayıtlar Mac'inizde kalır. |

Ayrıntılı belgeler, herkes katkı verebilsin diye İngilizce: [özellikler](docs/features.md), [mimari](docs/architecture.md), [tasarım](docs/design.md).

## Ekranlar

| Hazır | Onay | Kayıt |
|---|---|---|
| ![Ekran sekmesi](design/screens/light/screen.webp) | ![Kayıttan önce onay](design/screens/light/confirm.webp) | ![Kayıt çubuğu](design/screens/light/recording.webp) |
| **Hatayı düzeltme** | **Kayıtlar** | **Kamera** |
| ![Ses kaydında seçili kısım](design/screens/light/voice-select.webp) | ![Kayıtlar](design/screens/light/library.webp) | ![Izgarada kamera](design/screens/light/camera.webp) |

Bütün ekranlar, açık ve koyu: [design/screens](design/screens).

## Prototipi deneyin

Prototip, hiçbir şey kurmadan açılan tek bir HTML dosyası. Arayüzü gösterir, sesleri çalar; kayıt yapmaz.

```bash
git clone https://github.com/ramazandogna/boncuk.git
open boncuk/design/prototype/index.html
```

Tarayıcı bazı ⌘ kısayollarını kendine ayırır. Prototipte ⌘ yerine ⌃ kullanın.

## Katkı

Kod, çeviri, çentiksiz Mac'te deneme ve tasarım görüşü: hepsi değerli. [CONTRIBUTING.md](CONTRIBUTING.md) ile başlayın. Türkçe de yazabilirsiniz.

## Yapan

[Ramazan Doğan](https://ramazandogna.com). [MIT lisansı](LICENSE).
