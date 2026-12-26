<p align="center"><img src="design/icon/boncuk.svg" width="112" alt="Kırmızı ipte kobalt cam boncuk"></p>
<h1 align="center">Boncuk</h1>
<p align="center">Mac'inizin çentiğine asılan küçük ekran ve ses kaydedici.</p>
<p align="center"><b><a href="https://boncuk.ramazandogna.com">v0.1 sürümünü indirin</a></b> · <a href="CHANGELOG.md">Hangi sürümde ne var</a> · <a href="README.md">English</a></p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="design/screens/desktop-tr-dark.webp">
  <img src="design/screens/desktop-tr-light.webp" alt="Çentikten sarkan boncuk ve açık paneli">
</picture>

Nazar boncuğu en gözde yere asılır, kötü bakışı üstüne alır. Bu boncuk da çentikte durur, siz isteyince ekranınıza bakar.

- **Bir cümleyi yanlış söylediniz.** Seçip yeniden söyleyin. Düzenleme programı gerekmez.
- **Dosya göndermek için çok büyük.** Boyutu söyleyin, o sığdırsın.
- **Bir saat önce bir şey kopyalamıştınız.** Tek tuşla geri gelir.

## Kurulum

1. `.dmg` dosyasını [boncuk.ramazandogna.com](https://boncuk.ramazandogna.com) adresinden indirin. Aynı dosya hem Apple silicon hem Intel için, macOS 14 ve sonrasında çalışır.
2. Boncuk'u Uygulamalar'a sürükleyip açın.
3. Bu sürüm henüz Apple'a kayıtlı olmadığı için ilk açılışı macOS durdurur. Bitti'ye basın; Sistem Ayarları, Gizlilik ve Güvenlik bölümünde **Yine de Aç**'ı seçin. Bunu yalnız bir kez yaparsınız.

İsterseniz [kendiniz derleyin](CONTRIBUTING.md#build-and-run). Windows sürümü henüz yok.

## Neler yapıyor

| | |
|---|---|
| **Ekran** | Bütün ekran, tek pencere ya da bir alan; saniyede 30, 60 veya 120 kare. Duraklatma, sürdürme, on saniye geri. |
| **Ses** | Bir kısmı yeniden söyle, üstüne kaydet, at, geri al. Ham kayıt hiç değişmez. Gürültü temizliği, YouTube ya da anlatım için seviye. |
| **Kamera ve görsel** | Dört kamera biçimi, dokuz konum, ızgara ve mıknatıs; kayıt sürerken açılıp kapanır. |
| **Render** | Video ya da ses bırakın; ne kadar küçüleceğini söyleyin ya da çözünürlüğü, H.265 veya H.264'ü, kareyi ve sesi seçin. |
| **Küçültme** | Yeni dosya kaydedilmeden önce aslıyla karşılaştırılır. |
| **Pano** | Kopyaladığınız yazı, görsel ve dosyalar her uygulamada tek tuş uzakta. |
| **Oynatıcı** | Hız, rakamlarla sarma, tam ekran, Mac'te üretilen altyazı (macOS 26). |
| **Gizlilik** | Hesap, sunucu, takip yok. Kayıtlar Mac'inizde kalır. |

Her birinin ayrıntısı [docs/features.md](docs/features.md) içinde. Ayrıntılı belgeler, herkes katkı verebilsin diye İngilizce.

| Hazır | Onay | Render |
|---|---|---|
| ![Ekran sekmesi](design/screens/screen-tr-light.webp) | ![Kayıttan önce onay](design/screens/confirm-tr-light.webp) | ![10 MB'a render edilecek bir video](design/screens/render-tr-light.webp) |
| **Yeniden söyle** | **Kayıtlar** | **İlk açılış** |
| ![Ses kaydında seçili kısım](design/screens/voice-tr-light.webp) | ![Kayıtlar](design/screens/library-tr-light.webp) | ![Dil seçimi](design/screens/language-tr-light.webp) |

![Pano geçmişi](design/screens/clips-tr-light.webp)

## Kısayollar

| Tuş | İş |
|---|---|
| ⌃⌥B · ⌃⌥R · ⌃⌥V | Her uygulamadan: Boncuk'u aç · başlat ya da durdur · pano |
| ⌘1 … ⌘5 | Ekran, ses, kayıtlar, render, pano |
| ⌘R · ⌘P · ⌘J | Başlat ya da durdur · duraklat · on saniye geri |
| ⌘M ⌘S ⌘K ⌘G | Mikrofon, Mac sesi, kamera, görsel |

Tuşları ayarlardan değiştirebilirsiniz.

## Neyle yapıldı

Rust ve [Tauri 2](https://tauri.app); panel için yalın TypeScript; kayıt, kodlama ve altyazı için macOS'un kendi araçları. Nedenleri [mimaride](docs/architecture.md), görünüşü [tasarımda](docs/design.md), neyin denenip neyin denenmediği [yol haritasında](docs/roadmap.md).

## Katkı

Bir tuhaflık mı gördünüz? Hangi Mac, hangi macOS ve hangi Boncuk sürümü olduğunu yazıp bir issue açın; Türkçe de olur. Kod, çeviri, Intel ya da çentiksiz Mac'te deneme değerli: [CONTRIBUTING.md](CONTRIBUTING.md).

Yapan: [Ramazan Doğan](https://ramazandogna.com). [MIT lisansı](LICENSE).
