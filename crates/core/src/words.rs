//! What macOS windows say. The panel has its own words, in `ui/src/words`.

/// The languages of the interface, in the order of every list below.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tongue {
    Tr,
    En,
    De,
    Es,
    Fr,
    Pt,
    Ru,
    Ar,
    Hi,
    Zh,
    Ja,
    Ko,
}

const CODES: [(&str, Tongue); 12] = [
    ("tr", Tongue::Tr),
    ("en", Tongue::En),
    ("de", Tongue::De),
    ("es", Tongue::Es),
    ("fr", Tongue::Fr),
    ("pt", Tongue::Pt),
    ("ru", Tongue::Ru),
    ("ar", Tongue::Ar),
    ("hi", Tongue::Hi),
    ("zh", Tongue::Zh),
    ("ja", Tongue::Ja),
    ("ko", Tongue::Ko),
];

macro_rules! words {
    ($($name:ident: $($word:literal),+;)*) => {
        impl Tongue {
            $(pub fn $name(self) -> &'static str {
                const WORDS: [&str; CODES.len()] = [$($word),+];
                WORDS[self as usize]
            })*
        }
    };
}

words! {
    bead: "Boncuk: paneli aç veya kapat", "Boncuk: open or close the panel", "Boncuk: Fenster öffnen oder schließen", "Boncuk: abrir o cerrar el panel", "Boncuk : ouvrir ou fermer le panneau", "Boncuk: abrir ou fechar o painel", "Boncuk: открыть или закрыть панель", "Boncuk: افتح اللوحة أو أغلقها", "Boncuk: पैनल खोलें या बंद करें", "Boncuk：打开或关闭面板", "Boncuk：パネルを開く、閉じる", "Boncuk: 패널 열기 또는 닫기";
    camera: "Kamera, ok tuşlarıyla taşınır", "Camera, moves with the arrow keys", "Kamera, bewegt sich mit den Pfeiltasten", "Cámara, se mueve con las flechas", "Caméra, se déplace avec les flèches", "Câmera, move-se com as setas", "Камера, двигается стрелками", "الكاميرا، تتحرك بمفاتيح الأسهم", "कैमरा, तीर कुंजियों से चलता है", "摄像头，用方向键移动", "カメラ、矢印キーで動きます", "카메라, 화살표 키로 움직입니다";
    picture: "Görsel, ok tuşlarıyla taşınır", "Picture, moves with the arrow keys", "Bild, bewegt sich mit den Pfeiltasten", "Imagen, se mueve con las flechas", "Image, se déplace avec les flèches", "Imagem, move-se com as setas", "Картинка, двигается стрелками", "الصورة، تتحرك بمفاتيح الأسهم", "चित्र, तीर कुंजियों से चलता है", "图片，用方向键移动", "画像、矢印キーで動きます", "그림, 화살표 키로 움직입니다";
    circle: "Daire", "Circle", "Kreis", "Círculo", "Cercle", "Círculo", "Круг", "دائرة", "गोल", "圆形", "円", "원";
    square: "Kare", "Square", "Quadrat", "Cuadrado", "Carré", "Quadrado", "Квадрат", "مربع", "वर्ग", "方形", "正方形", "정사각형";
    portrait: "Dikey", "Portrait", "Hochformat", "Vertical", "Portrait", "Vertical", "Вертикально", "عمودي", "खड़ा", "竖向", "縦長", "세로";
    wide: "Geniş", "Wide", "Breit", "Ancho", "Large", "Largo", "Широко", "عريض", "चौड़ा", "宽", "横長", "가로";
    change_picture: "Görseli değiştir", "Change the picture", "Bild wechseln", "Cambiar la imagen", "Changer l’image", "Trocar a imagem", "Сменить картинку", "تغيير الصورة", "चित्र बदलें", "更换图片", "画像を変更", "그림 바꾸기";
    put: "Yerleştir", "Place", "Platzieren", "Colocar", "Placer", "Posicionar", "Разместить", "ضع", "जगह दें", "摆放", "配置", "배치";
    grid: "Izgara ve mıknatıs", "Grid and magnet", "Raster und Magnet", "Cuadrícula e imán", "Grille et aimant", "Grade e ímã", "Сетка и магнит", "الشبكة والمغناطيس", "ग्रिड और चुंबक", "网格与磁吸", "グリッドと吸着", "격자와 자석";
    pick_window: "Kaydedilecek pencereye dokunun", "Click the window to record", "Auf das Fenster klicken, das aufgenommen wird", "Haz clic en la ventana que quieres grabar", "Cliquez sur la fenêtre à enregistrer", "Clique na janela que quer gravar", "Нажмите на окно для записи", "انقر النافذة التي تريد تسجيلها", "जिस विंडो को रिकॉर्ड करना है उस पर क्लिक करें", "点按要录制的窗口", "録画するウインドウをクリック", "녹화할 윈도우를 클릭하세요";
    pick_display: "Kaydedilecek ekrana dokunun", "Click the display to record", "Auf den Bildschirm klicken, der aufgenommen wird", "Haz clic en la pantalla que quieres grabar", "Cliquez sur l’écran à enregistrer", "Clique na tela que quer gravar", "Нажмите на экран для записи", "انقر الشاشة التي تريد تسجيلها", "जिस स्क्रीन को रिकॉर्ड करना है उस पर क्लिक करें", "点按要录制的屏幕", "録画する画面をクリック", "녹화할 화면을 클릭하세요";
    pick_desktop: "Masaüstüne dokunursanız bütün ekran, vazgeçmek için esc", "The desktop records the whole display, Esc to go back", "Der Schreibtisch nimmt den ganzen Bildschirm auf, Esc bricht ab", "El escritorio graba la pantalla entera, Esc para volver", "Le bureau enregistre tout l’écran, Esc pour revenir", "A mesa grava a tela inteira, Esc para voltar", "Рабочий стол запишет весь экран, Esc — назад", "سطح المكتب يسجل الشاشة كلها، Esc للرجوع", "डेस्कटॉप पूरी स्क्रीन रिकॉर्ड करता है, लौटने के लिए Esc", "点按桌面录制整个屏幕，按 Esc 返回", "デスクトップなら画面全体、Escで戻る", "데스크탑은 화면 전체를 녹화합니다, Esc로 돌아가기";
    pick_region: "Kaydedilecek alanı sürükleyerek seçin", "Drag over the area to record", "Den Bereich aufziehen, der aufgenommen wird", "Arrastra sobre el área que quieres grabar", "Tracez la zone à enregistrer", "Arraste sobre a área que quer gravar", "Обведите область для записи", "اسحب فوق المنطقة التي تريد تسجيلها", "जो हिस्सा रिकॉर्ड करना है उसे खींचकर चुनें", "拖出要录制的区域", "録画する範囲をドラッグ", "녹화할 영역을 드래그하세요";
    pick_click: "Bir pencereye ya da ekrana dokunabilirsiniz de, vazgeçmek için esc", "Or click a window or a display, Esc to go back", "Oder auf ein Fenster oder einen Bildschirm klicken, Esc bricht ab", "O haz clic en una ventana o pantalla, Esc para volver", "Ou cliquez sur une fenêtre ou un écran, Esc pour revenir", "Ou clique em uma janela ou tela, Esc para voltar", "Или нажмите на окно либо экран, Esc — назад", "أو انقر نافذة أو شاشة، Esc للرجوع", "या किसी विंडो या स्क्रीन पर क्लिक करें, लौटने के लिए Esc", "也可以点按窗口或屏幕，按 Esc 返回", "ウインドウや画面のクリックでも選べます、Escで戻る", "윈도우나 화면을 클릭해도 됩니다, Esc로 돌아가기";
    pick_cancel: "Vazgeçmek için esc", "Esc to go back", "Esc bricht ab", "Esc para volver", "Esc pour revenir", "Esc para voltar", "Esc — назад", "Esc للرجوع", "लौटने के लिए Esc", "按 Esc 返回", "Escで戻る", "Esc로 돌아가기";
    screen_recording: "Ekran kaydı", "Screen recording", "Bildschirmaufnahme", "Grabación de pantalla", "Enregistrement d’écran", "Gravação de tela", "Запись экрана", "تسجيل الشاشة", "स्क्रीन रिकॉर्डिंग", "屏幕录制", "画面の録画", "화면 녹화";
    voice_recording: "Ses kaydı", "Voice recording", "Sprachaufnahme", "Grabación de voz", "Enregistrement de voix", "Gravação de voz", "Запись голоса", "تسجيل الصوت", "आवाज़ रिकॉर्डिंग", "声音录制", "声の録音", "음성 녹음";
    open_panel: "Boncuk'u aç", "Open Boncuk", "Boncuk öffnen", "Abrir Boncuk", "Ouvrir Boncuk", "Abrir o Boncuk", "Открыть Boncuk", "افتح Boncuk", "Boncuk खोलें", "打开 Boncuk", "Boncukを開く", "Boncuk 열기";
    clipboard: "Panoyu aç", "Open the clipboard", "Ablage öffnen", "Abrir las copias", "Ouvrir les copies", "Abrir as cópias", "Открыть буфер", "افتح الحافظة", "क्लिपबोर्ड खोलें", "打开剪贴板", "履歴を開く", "클립보드 열기";
    settings: "Ayarlar…", "Settings…", "Einstellungen …", "Ajustes…", "Réglages…", "Ajustes…", "Настройки…", "الإعدادات…", "सेटिंग…", "设置…", "設定…", "설정…";
    hang: "Boncuğu yerine as", "Hang the bead", "Perle aufhängen", "Colgar la cuenta", "Accrocher la perle", "Pendurar a conta", "Повесить бусину", "علّق الخرزة", "मनका लटकाएँ", "挂上珠子", "玉を下げる", "구슬 걸기";
    tuck: "Boncuğu gizle", "Hide the bead", "Perle verstecken", "Ocultar la cuenta", "Cacher la perle", "Esconder a conta", "Скрыть бусину", "أخفِ الخرزة", "मनका छिपाएँ", "隐藏珠子", "玉を隠す", "구슬 숨기기";
    quit: "Boncuk'tan çık", "Quit Boncuk", "Boncuk beenden", "Salir de Boncuk", "Quitter Boncuk", "Sair do Boncuk", "Выйти из Boncuk", "إنهاء Boncuk", "Boncuk बंद करें", "退出 Boncuk", "Boncukを終了", "Boncuk 종료";
    save_where: "Kaydınız hazır. Vazgeçerseniz Boncuk klasöründe kalır.", "Your recording is ready. If you cancel, it stays in the Boncuk folder.", "Ihre Aufnahme ist fertig. Bei „Abbrechen“ bleibt sie im Boncuk-Ordner.", "Tu grabación está lista. Si cancelas, se queda en la carpeta Boncuk.", "Votre enregistrement est prêt. Si vous annulez, il reste dans le dossier Boncuk.", "Sua gravação está pronta. Se cancelar, ela fica na pasta Boncuk.", "Запись готова. Если отменить, она останется в папке Boncuk.", "تسجيلك جاهز. إن ألغيت يبقى في مجلد Boncuk.", "आपकी रिकॉर्डिंग तैयार है। रद्द करने पर यह Boncuk फ़ोल्डर में रहेगी।", "录制已完成。如果取消，会留在 Boncuk 文件夹。", "記録ができました。キャンセルするとBoncukフォルダに残ります。", "기록이 준비되었습니다. 취소하면 Boncuk 폴더에 남습니다.";
    save: "Kaydet", "Save", "Sichern", "Guardar", "Enregistrer", "Salvar", "Сохранить", "حفظ", "सहेजें", "存储", "保存", "저장";
    choose: "Seç", "Choose", "Auswählen", "Elegir", "Choisir", "Escolher", "Выбрать", "اختر", "चुनें", "选择", "選択", "선택";
    dragged: "Görsel", "Picture", "Bild", "Imagen", "Image", "Imagem", "Картинка", "صورة", "चित्र", "图片", "画像", "그림";
    small: "küçük", "small", "klein", "pequeño", "petit", "pequeno", "сжато", "مصغّر", "छोटा", "已压缩", "縮小", "작게";
    update_waits: "Yeni sürüm çıktı. Boncuk’u kullanmadığınız ilk anda kendiliğinden kurulur", "A new version is out. It installs by itself as soon as you are not using Boncuk", "Eine neue Version ist da. Sie installiert sich selbst, sobald Sie Boncuk nicht benutzen", "Hay una versión nueva. Se instala sola en cuanto no uses Boncuk", "Une nouvelle version est sortie. Elle s’installe seule dès que vous n’utilisez pas Boncuk", "Saiu uma versão nova. Ela se instala sozinha assim que você não estiver usando o Boncuk", "Вышла новая версия. Она установится сама, как только вы не будете пользоваться Boncuk", "صدر إصدار جديد. يُثبَّت تلقائيًا فور توقفك عن استخدام Boncuk", "नया संस्करण आ गया है। जब आप Boncuk इस्तेमाल नहीं कर रहे होंगे, यह अपने आप इंस्टॉल हो जाएगा", "新版本已发布。您不使用 Boncuk 时会自动安装", "新しいバージョンが出ました。Boncukを使っていないときに自動でインストールされます", "새 버전이 나왔습니다. Boncuk을 쓰지 않을 때 자동으로 설치됩니다";
    updated: "Boncuk güncellendi. Kayıtlarınız ve ayarlarınız yerinde", "Boncuk was updated. Your recordings and settings are as they were", "Boncuk wurde aktualisiert. Ihre Aufnahmen und Einstellungen sind unverändert", "Boncuk se actualizó. Tus grabaciones y ajustes siguen igual", "Boncuk a été mis à jour. Vos enregistrements et réglages sont intacts", "O Boncuk foi atualizado. Suas gravações e ajustes continuam iguais", "Boncuk обновлён. Ваши записи и настройки на месте", "تم تحديث Boncuk. تسجيلاتك وإعداداتك كما هي", "Boncuk अपडेट हो गया। आपकी रिकॉर्डिंग और सेटिंग वैसी ही हैं", "Boncuk 已更新。您的录制和设置保持不变", "Boncukをアップデートしました。記録と設定はそのままです", "Boncuk이 업데이트되었습니다. 녹화와 설정은 그대로입니다";
    update: "Boncuk’u güncelle", "Update Boncuk", "Boncuk aktualisieren", "Actualizar Boncuk", "Mettre Boncuk à jour", "Atualizar o Boncuk", "Обновить Boncuk", "تحديث Boncuk", "Boncuk अपडेट करें", "更新 Boncuk", "Boncukをアップデート", "Boncuk 업데이트";
}

/// The nine places, from the top left to the bottom right.
const PLACES: [[&str; CODES.len()]; 9] = [
    [
        "Sol üst",
        "Top left",
        "Oben links",
        "Arriba a la izquierda",
        "En haut à gauche",
        "Acima à esquerda",
        "Сверху слева",
        "أعلى اليسار",
        "ऊपर बाएँ",
        "左上",
        "左上",
        "왼쪽 위",
    ],
    ["Üst", "Top", "Oben", "Arriba", "En haut", "Acima", "Сверху", "أعلى", "ऊपर", "上", "上", "위"],
    [
        "Sağ üst",
        "Top right",
        "Oben rechts",
        "Arriba a la derecha",
        "En haut à droite",
        "Acima à direita",
        "Сверху справа",
        "أعلى اليمين",
        "ऊपर दाएँ",
        "右上",
        "右上",
        "오른쪽 위",
    ],
    ["Sol", "Left", "Links", "Izquierda", "Gauche", "Esquerda", "Слева", "يسار", "बाएँ", "左", "左", "왼쪽"],
    ["Orta", "Middle", "Mitte", "Centro", "Centre", "Centro", "По центру", "وسط", "बीच", "中间", "中央", "가운데"],
    ["Sağ", "Right", "Rechts", "Derecha", "Droite", "Direita", "Справа", "يمين", "दाएँ", "右", "右", "오른쪽"],
    [
        "Sol alt",
        "Bottom left",
        "Unten links",
        "Abajo a la izquierda",
        "En bas à gauche",
        "Abaixo à esquerda",
        "Снизу слева",
        "أسفل اليسار",
        "नीचे बाएँ",
        "左下",
        "左下",
        "왼쪽 아래",
    ],
    ["Alt", "Bottom", "Unten", "Abajo", "En bas", "Abaixo", "Снизу", "أسفل", "नीचे", "下", "下", "아래"],
    [
        "Sağ alt",
        "Bottom right",
        "Unten rechts",
        "Abajo a la derecha",
        "En bas à droite",
        "Abaixo à direita",
        "Снизу справа",
        "أسفل اليمين",
        "नीचे दाएँ",
        "右下",
        "右下",
        "오른쪽 아래",
    ],
];

impl Tongue {
    pub fn place(self, index: usize) -> &'static str {
        PLACES[index][self as usize]
    }

    /// The code that the pages and the announcements use.
    pub fn code(self) -> &'static str {
        CODES[self as usize].0
    }

    /// `de-AT` is German. Languages that Boncuk does not speak become English.
    pub fn of(language: &str) -> Self {
        let code = language.split(['-', '_']).next().unwrap_or_default();
        CODES.iter().find(|(c, _)| *c == code).map_or(Self::En, |(_, tongue)| *tongue)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_is_found_by_its_code() {
        for (i, (code, tongue)) in CODES.into_iter().enumerate() {
            assert_eq!((tongue as usize, tongue.code(), Tongue::of(code)), (i, code, tongue));
        }
        assert_eq!((Tongue::of("de-AT"), Tongue::of("zh-Hans-CN")), (Tongue::De, Tongue::Zh));
        assert_eq!((Tongue::of("fil-PH"), Tongue::of("")), (Tongue::En, Tongue::En));
    }
}
