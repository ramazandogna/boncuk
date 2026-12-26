import type { Tongue, Word } from '../words';

/** What is called something else on Windows. Everything else is the same there. */
export const WINDOWS: Record<Tongue, Partial<Record<Word, string>>> = {
  tr: {
    macSound: 'PC sesi', languageSystem: 'Windows’un dili', keepNote: 'Süre dolunca Geri Dönüşüm Kutusu’na gider', openAtLogin: 'Windows açılınca başlat',
    macChoice: 'Windows’un seçtiği', trashed: 'Geri Dönüşüm Kutusu’na taşındı', needMicrophone: 'Mikrofon izni gerekiyor. Windows Ayarları’nda açabilirsiniz',
    needCamera: 'Kamera izni gerekiyor. Windows Ayarları’nda açabilirsiniz', inMenuNote: 'Simgesi saatin yanında her zaman durur', permitText: 'Boncuk yalnız siz başlatınca kaydeder.',
    clipsText: 'Yazı, görsel ve dosyalar yalnız bu bilgisayarda kalır. Parola yöneticilerinin gizli dedikleri saklanmaz',
    clipsOffText: 'Yazı, görsel ve dosyalar bir tuş ötede durur ve yalnız bu bilgisayarda kalır', defaultNote: 'Windows Ayarları açılır. Orada Boncuk’u seçin',
  },
  en: {
    macSound: 'PC sound', languageSystem: 'The language of Windows', keepNote: 'Then they go to the Recycle Bin', openAtLogin: 'Open when Windows starts',
    macChoice: 'The choice of Windows', trashed: 'Moved to the Recycle Bin', needMicrophone: 'Boncuk needs the microphone. You can allow it in Windows Settings',
    needCamera: 'Boncuk needs the camera. You can allow it in Windows Settings', inMenuNote: 'Its icon is always beside the clock', permitText: 'Boncuk records only when you start it.',
    clipsText: 'Text, pictures and files stay on this computer. What a password manager marks as secret is not kept',
    clipsOffText: 'Text, pictures and files stay one key away, and only on this computer', defaultNote: 'Windows Settings opens. Choose Boncuk there',
  },
  de: {
    macSound: 'PC-Ton', languageSystem: 'Sprache von Windows', openAtLogin: 'Beim Start von Windows öffnen',
    macChoice: 'Auswahl von Windows', needMicrophone: 'Boncuk braucht das Mikrofon. Erlauben können Sie es in den Windows-Einstellungen',
    needCamera: 'Boncuk braucht die Kamera. Erlauben können Sie es in den Windows-Einstellungen', inMenuNote: 'Ihr Symbol bleibt immer neben der Uhr', permitText: 'Boncuk nimmt nur auf, wenn Sie es starten.',
    clipsText: 'Text, Bilder und Dateien bleiben auf diesem Computer. Was ein Passwortmanager als geheim markiert, wird nicht behalten',
    clipsOffText: 'Text, Bilder und Dateien sind eine Taste entfernt, und nur auf diesem Computer', defaultNote: 'Die Windows-Einstellungen öffnen sich. Wählen Sie dort Boncuk',
  },
  es: {
    languageSystem: 'El idioma de Windows', keepNote: 'Después van a la Papelera de reciclaje', openAtLogin: 'Abrir al iniciar Windows',
    macChoice: 'La elección de Windows', trashed: 'Movido a la Papelera de reciclaje', needMicrophone: 'Boncuk necesita el micrófono. Puedes permitirlo en la Configuración de Windows',
    needCamera: 'Boncuk necesita la cámara. Puedes permitirlo en la Configuración de Windows', inMenuNote: 'Su icono siempre está junto al reloj', permitText: 'Boncuk solo graba cuando tú lo inicias.',
    clipsText: 'El texto, las imágenes y los archivos se quedan en este equipo. Lo que un gestor de contraseñas marca como secreto no se guarda',
    clipsOffText: 'Texto, imágenes y archivos a una tecla, y solo en este equipo', defaultNote: 'Se abre la Configuración de Windows. Elige Boncuk allí',
  },
  fr: {
    macSound: 'Son du PC', languageSystem: 'La langue de Windows', openAtLogin: 'Ouvrir au démarrage de Windows',
    macChoice: 'Le choix de Windows', needMicrophone: 'Boncuk a besoin du micro. Vous pouvez l’autoriser dans les Paramètres de Windows',
    needCamera: 'Boncuk a besoin de la caméra. Vous pouvez l’autoriser dans les Paramètres de Windows', inMenuNote: 'Son icône reste toujours à côté de l’heure', permitText: 'Boncuk n’enregistre que lorsque vous le lancez.',
    clipsText: 'Le texte, les images et les fichiers restent sur cet ordinateur. Ce qu’un gestionnaire de mots de passe marque comme secret n’est pas gardé',
    clipsOffText: 'Texte, images et fichiers à une touche, et seulement sur cet ordinateur', defaultNote: 'Les Paramètres de Windows s’ouvrent. Choisissez-y Boncuk',
  },
  pt: {
    macSound: 'Som do PC', languageSystem: 'O idioma do Windows', keepNote: 'Depois elas vão para a Lixeira', openAtLogin: 'Abrir ao iniciar o Windows',
    macChoice: 'Escolha do Windows', trashed: 'Movido para a Lixeira', needMicrophone: 'O Boncuk precisa do microfone. Você pode permitir nas Configurações do Windows',
    needCamera: 'O Boncuk precisa da câmera. Você pode permitir nas Configurações do Windows', inMenuNote: 'O ícone fica sempre ao lado do relógio', permitText: 'O Boncuk só grava quando você começa.',
    clipsText: 'Textos, imagens e arquivos ficam neste computador. O que um gerenciador de senhas marca como secreto não é guardado',
    clipsOffText: 'Textos, imagens e arquivos a uma tecla, e só neste computador', defaultNote: 'As Configurações do Windows se abrem. Escolha o Boncuk ali',
  },
  ru: {
    macSound: 'Звук ПК', languageSystem: 'Язык Windows', openAtLogin: 'Открывать при запуске Windows',
    macChoice: 'Выбор Windows', needMicrophone: 'Boncuk нужен микрофон. Разрешить можно в Параметрах Windows',
    needCamera: 'Boncuk нужна камера. Разрешить можно в Параметрах Windows', inMenuNote: 'Её значок всегда рядом с часами', permitText: 'Boncuk записывает, только когда вы начали.',
    clipsText: 'Тексты, картинки и файлы остаются на этом компьютере. То, что менеджер паролей пометил как секрет, не хранится',
    clipsOffText: 'Тексты, картинки и файлы на расстоянии одной клавиши, и только на этом компьютере', defaultNote: 'Откроются Параметры Windows. Выберите там Boncuk',
  },
  ar: {
    macSound: 'صوت الحاسوب', languageSystem: 'لغة Windows', keepNote: 'ثم تنتقل إلى سلة المحذوفات', openAtLogin: 'افتحه عند تشغيل Windows',
    macChoice: 'اختيار Windows', trashed: 'نُقل إلى سلة المحذوفات', needMicrophone: 'يحتاج Boncuk إلى الميكروفون. يمكنك السماح به في إعدادات Windows',
    needCamera: 'يحتاج Boncuk إلى الكاميرا. يمكنك السماح بها في إعدادات Windows', inMenuNote: 'أيقونتها دائمًا بجانب الساعة', permitText: 'لا يسجل Boncuk إلا حين تبدأ أنت.',
    clipsText: 'تبقى النصوص والصور والملفات على هذا الحاسوب. ما يصنفه مدير كلمات السر سريًا لا يُحفظ',
    clipsOffText: 'النصوص والصور والملفات على بعد مفتاح، وعلى هذا الحاسوب فقط', defaultNote: 'تُفتح إعدادات Windows. اختر Boncuk هناك',
  },
  hi: {
    macSound: 'PC ध्वनि', languageSystem: 'Windows की भाषा', keepNote: 'फिर वे रीसायकल बिन में जाती हैं', openAtLogin: 'Windows शुरू होने पर खोलें',
    macChoice: 'Windows की पसंद', trashed: 'रीसायकल बिन में डाल दिया गया', needMicrophone: 'Boncuk को माइक चाहिए। Windows सेटिंग में अनुमति दे सकते हैं',
    needCamera: 'Boncuk को कैमरा चाहिए। Windows सेटिंग में अनुमति दे सकते हैं', inMenuNote: 'इसका आइकन हमेशा घड़ी के पास रहता है', permitText: 'Boncuk तभी रिकॉर्ड करता है जब आप शुरू करें।',
    clipsText: 'लेख, चित्र और फ़ाइलें इसी कंप्यूटर पर रहती हैं। पासवर्ड मैनेजर जिसे गुप्त कहे, वह नहीं रखा जाता',
    clipsOffText: 'लेख, चित्र और फ़ाइलें एक कुंजी दूर, और सिर्फ़ इसी कंप्यूटर पर', defaultNote: 'Windows सेटिंग खुलेगी। वहाँ Boncuk चुनें',
  },
  zh: {
    macSound: '电脑声音', languageSystem: '跟随 Windows', keepNote: '到期后移到回收站', openAtLogin: 'Windows 启动时打开',
    macChoice: '由 Windows 选择', trashed: '已移到回收站', needMicrophone: 'Boncuk 需要麦克风。可以在 Windows 设置中允许',
    needCamera: 'Boncuk 需要摄像头。可以在 Windows 设置中允许', inMenuNote: '图标始终在时钟旁边', permitText: '只有您开始时，Boncuk 才会录制。',
    clipsText: '文字、图片和文件只留在这台电脑上。密码管理器标为机密的内容不会保存',
    clipsOffText: '文字、图片和文件一键可得，而且只在这台电脑上', defaultNote: '会打开 Windows 设置，请在那里选择 Boncuk',
  },
  ja: {
    macSound: 'PCの音', languageSystem: 'Windowsの言語', keepNote: '過ぎるとごみ箱に入ります', openAtLogin: 'Windowsの起動時に開く',
    macChoice: 'Windowsに任せる', trashed: 'ごみ箱に入れました', needMicrophone: 'マイクが必要です。Windowsの設定で許可できます',
    needCamera: 'カメラが必要です。Windowsの設定で許可できます', inMenuNote: 'アイコンはいつも時計の横にあります', permitText: 'Boncukは、あなたが始めたときだけ記録します。',
    clipsText: '文字、画像、ファイルはこのパソコンの中だけに残ります。パスワード管理アプリが秘密とした内容は保存しません',
    clipsOffText: '文字、画像、ファイルがキー一つで。このパソコンの中だけに', defaultNote: 'Windowsの設定が開きます。そこでBoncukを選んでください',
  },
  ko: {
    macSound: 'PC 소리', languageSystem: 'Windows 언어', openAtLogin: 'Windows를 켤 때 열기',
    macChoice: 'Windows의 선택', needMicrophone: '마이크가 필요합니다. Windows 설정에서 허용할 수 있습니다',
    needCamera: '카메라가 필요합니다. Windows 설정에서 허용할 수 있습니다', inMenuNote: '아이콘은 항상 시계 옆에 있습니다', permitText: 'Boncuk은 직접 시작할 때만 기록합니다.',
    clipsText: '글, 그림, 파일은 이 컴퓨터에만 남습니다. 암호 관리자가 비밀로 표시한 것은 보관하지 않습니다',
    clipsOffText: '글, 그림, 파일이 키 하나 거리에. 이 컴퓨터에만 있습니다', defaultNote: 'Windows 설정이 열립니다. 거기서 Boncuk을 고르세요',
  },
};
