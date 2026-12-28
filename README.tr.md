<p align="center"><img src="design/icon/boncuk.svg" width="112" alt="Kırmızı ipte kobalt cam boncuk"></p>
<h1 align="center">Boncuk</h1>
<p align="center">Ekranınızın tepesine asılan küçük, ücretsiz ve açık kaynak ekran ve ses kaydedici. Mac ve Windows için.</p>
<p align="center"><b><a href="https://boncuk.ramazandogna.com">İndirin</a></b> · <a href="CHANGELOG.md">Hangi sürümde ne var</a> · <a href="https://boncuk.ramazandogna.com/tr/sayilar/">Sayılar</a> · <a href="README.md">English</a></p>

<p align="center"><a href="https://boncuk.ramazandogna.com/assets/boncuk-intro-av1-1080-D_0HyWOb.mp4"><img src="design/film/preview.webp" width="800" alt="Boncuk’un filmini izleyin, 1 dakika 16 saniye"></a><br>
<sub><b><a href="https://boncuk.ramazandogna.com/assets/boncuk-intro-av1-1080-D_0HyWOb.mp4">Filmi sesli izleyin</a></b>, 76 saniye, İngilizce · <a href="design/film/boncuk-intro-en.mp4">Eski cihazlar için H.264</a></sub></p>

Nazar boncuğu en gözde yere asılır, kötü bakışı üstüne alır. Bu boncuk da çentikte, çentik yoksa ekranın tepesinde durur; siz isteyince ekranınıza bakar.

- **Bir cümleyi yanlış söylediniz.** Seçip yeniden söyleyin. Düzenleme programı gerekmez.
- **Dosya göndermek için çok büyük.** Boyutu söyleyin, o sığdırsın.
- **Bir saat önce bir şey kopyalamıştınız.** Tek tuşla geri gelir.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="design/screens/desktop-tr-dark.webp">
  <img src="design/screens/desktop-tr-light.webp" alt="Çentikten sarkan boncuk ve açık paneli">
</picture>

## Kurulum

[boncuk.ramazandogna.com](https://boncuk.ramazandogna.com) adresinden indirin. Bu sürüm henüz Apple'a ve Microsoft'a kayıtlı değil, o yüzden iki sistem de ilk açılışı durdurur. Bir kez izin verirsiniz.

**Mac** (macOS 14 ve sonrası; Apple silicon ve Intel için tek dosya)
1. `.dmg` dosyasını açıp Boncuk'u Uygulamalar'a sürükleyin.
2. Açın ve Bitti'ye basın. Sistem Ayarları, Gizlilik ve Güvenlik bölümünde **Yine de Aç**'ı seçin.

**Windows** (10 ya da 11, 64 bit)
1. `setup.exe` dosyasını açın. Windows tanımadığını söylerse **Ek bilgi**'ye, sonra **Yine de çalıştır**'a basın.
2. Bitene kadar İleri'ye basın. Yönetici izni gerekmez.

İsterseniz [kendiniz derleyin](CONTRIBUTING.md#build-and-run).

## Neler yapıyor

| | |
|---|---|
| **Ekran** | Bütün ekran, tek pencere ya da bir alan; saniyede 30, 60 veya 120 kare. Duraklatma, sürdürme, on saniye geri. |
| **Ses** | Bir kısmı yeniden söyle, üstüne kaydet, at, geri al. Ham kayıt hiç değişmez. Gürültü temizliği, YouTube ya da anlatım için seviye. |
| **Kamera ve görsel** | Dört kamera biçimi, dokuz konum, ızgara ve mıknatıs; kayıt sürerken açılıp kapanır. |
| **Render** | Video ya da ses bırakın; ne kadar küçüleceğini söyleyin ya da çözünürlüğü, H.265 veya H.264'ü, kareyi ve sesi seçin. |
| **Sıra** | Kayıtlar ve render'lar siz işinize devam ederken arka arkaya hazırlanır. Birini durdurun, çıkarın ya da öne sürükleyin. |
| **Küçültme** | Yeni dosya kaydedilmeden önce aslıyla karşılaştırılır. |
| **Pano** | Kopyaladığınız yazı, görsel ve dosyalar her uygulamada tek tuş uzakta. |
| **Oynatıcı** | Hız, rakamlarla sarma, tam ekran, Mac'te üretilen altyazı (macOS 26). |
| **Gizlilik** | Hesap yok, kayıtlar bilgisayarınızda kalır. Boncuk günde bir kez adınız olmadan sayılır: sürüm, sistem, ülke. [Sayıları herkes görür](https://boncuk.ramazandogna.com/tr/sayilar/). [Gizlilik ve güvenlik](https://boncuk.ramazandogna.com/tr/gizlilik/). |
| **Güncel** | Yeni sürüm, siz Boncuk’u kullanmazken kendiliğinden kurulur. Bunu da kapatabilirsiniz. |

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
| ⌃⌥B · ⌃⌥R · ⌘⇧V | Her uygulamadan: Boncuk'u aç · başlat ya da durdur · pano |
| ⌘1 … ⌘5 | Ekran, ses, kayıtlar, render, pano |
| ⌘R · ⌘P · ⌘J | Başlat ya da durdur · duraklat · on saniye geri |
| ⌘M ⌘S ⌘K ⌘G | Mikrofon, bilgisayarın sesi, kamera, görsel |

Windows'ta ⌘ yerine Ctrl, ⌃⌥ yerine Ctrl+Alt. Tuşları ayarlardan değiştirebilirsiniz.

## Windows'ta

Boncuk, panel, oynatıcı ve dosyalar aynı. Windows'ta tam karşılığı olmayan şu yerler farklı:

- Altyazı henüz yok.
- Kamera ya da görsel açıkken kaydedilen pencere önde durmalı. Üstüne gelen pencere de kayda girer.
- Bilgisayarın sesine Boncuk'un küçük sesleri de girer; sesleri kapatırsanız girmez.
- Paneller cam değil, dolu renk.

## Neyle yapıldı

Rust ve [Tauri 2](https://tauri.app); panel için yalın TypeScript; kayıt ve kodlama için sistemin kendi araçları: Mac'te ScreenCaptureKit ve VideoToolbox, Windows'ta Windows.Graphics.Capture ve Media Foundation. Nedenleri [mimaride](docs/architecture.md), görünüşü [tasarımda](docs/design.md), neyin denenip neyin denenmediği [yol haritasında](docs/roadmap.md).

## Katkı

Bir tuhaflık mı gördünüz? Hangi bilgisayar, hangi sistem ve hangi Boncuk sürümü olduğunu yazıp bir issue açın; Türkçe de olur. Kod, çeviri, Windows'ta ya da Intel veya çentiksiz Mac'te deneme değerli: [CONTRIBUTING.md](CONTRIBUTING.md).

Yapan: [Ramazan Doğan](https://ramazandogna.com). [MIT lisansı](LICENSE).
