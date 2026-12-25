//! What macOS windows say. The panel has its own words, in `ui/src/words.ts`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tongue {
    Tr,
    En,
}

macro_rules! words {
    ($($name:ident: $tr:literal, $en:literal;)*) => {
        impl Tongue {
            $(pub fn $name(self) -> &'static str {
                match self { Tongue::Tr => $tr, Tongue::En => $en }
            })*
        }
    };
}

words! {
    bead: "Boncuk: paneli aç veya kapat", "Boncuk: open or close the panel";
    tucked: "Boncuk: yerine as", "Boncuk: hang the bead";
    camera: "Kamera, ok tuşlarıyla taşınır", "Camera, moves with the arrow keys";
    picture: "Görsel, ok tuşlarıyla taşınır", "Picture, moves with the arrow keys";
    circle: "Daire", "Circle";
    square: "Kare", "Square";
    portrait: "Dikey", "Portrait";
    wide: "Geniş", "Wide";
    change_picture: "Görseli değiştir", "Change the picture";
    put: "Yerleştir", "Place";
    grid: "Izgara ve mıknatıs", "Grid and magnet";
    pick_window: "Kaydedilecek pencereye dokunun", "Click the window to record";
    pick_display: "Kaydedilecek ekrana dokunun", "Click the display to record";
    pick_desktop: "Masaüstüne dokunursanız bütün ekran, vazgeçmek için esc", "The desktop records the whole display, Esc to go back";
    pick_region: "Kaydedilecek alanı sürükleyerek seçin", "Drag over the area to record";
    pick_click: "Bir pencereye ya da ekrana dokunabilirsiniz de, vazgeçmek için esc", "Or click a window or a display, Esc to go back";
    pick_cancel: "Vazgeçmek için esc", "Esc to go back";
    screen_recording: "Ekran kaydı", "Screen recording";
    voice_recording: "Ses kaydı", "Voice recording";
    open_panel: "Boncuk'u aç", "Open Boncuk";
    clipboard: "Pano", "Clipboard";
    settings: "Ayarlar…", "Settings…";
    hang: "Boncuğu yerine as", "Hang the bead";
    tuck: "Menü çubuğuna al", "Move to the menu bar";
    quit: "Boncuk'tan çık", "Quit Boncuk";
    save_where: "Kaydınız hazır. Vazgeçerseniz Boncuk klasöründe kalır.", "Your recording is ready. If you cancel, it stays in the Boncuk folder.";
    save: "Kaydet", "Save";
    choose: "Seç", "Choose";
    small: "küçük", "small";
}

pub const PLACES: [(&str, &str); 9] = [
    ("Sol üst", "Top left"),
    ("Üst", "Top"),
    ("Sağ üst", "Top right"),
    ("Sol", "Left"),
    ("Orta", "Middle"),
    ("Sağ", "Right"),
    ("Sol alt", "Bottom left"),
    ("Alt", "Bottom"),
    ("Sağ alt", "Bottom right"),
];

impl Tongue {
    pub fn place(self, index: usize) -> &'static str {
        let (tr, en) = PLACES[index];
        if self == Tongue::Tr { tr } else { en }
    }
}
