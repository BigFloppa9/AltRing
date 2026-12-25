use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

pub static LANG: AtomicUsize = AtomicUsize::new(0);

/// ru|en|es|de|fr
const WORDS: &str = "Описания нет|No description|Sin descripción|Keine Beschreibung|Aucune description
Заменить модуль|Replace module|Reemplazar módulo|Modul ersetzen|Remplacer le module
Модуль установлен|Module installed|Módulo instalado|Modul installiert|Module installé
Модули|Modules|Módulos|Module|Modules
Модулей пока нет|No modules yet|Aún no hay módulos|Noch keine Module|Aucun module
доступ|access|acceso|Zugriff|accès
Из файла|From file|Desde archivo|Aus Datei|Depuis un fichier
По ссылке|From link|Desde enlace|Per Link|Par lien
Шаблон|Template|Plantilla|Vorlage|Modèle
Ссылка берётся из буфера обмена|The link is taken from the clipboard|El enlace se toma del portapapeles|Der Link kommt aus der Zwischenablage|Le lien vient du presse-papiers
Применить|Apply|Aplicar|Anwenden|Appliquer
Модуль не установлен|Module not installed|Módulo no instalado|Modul nicht installiert|Module non installé
Установить модуль|Install module|Instalar módulo|Modul installieren|Installer le module
Удалить модуль|Delete module|Eliminar módulo|Modul löschen|Supprimer le module
Автор|Author|Autor|Autor|Auteur
Кнопки|Buttons|Botones|Knöpfe|Boutons
В буфере нет ссылки на .lua|No .lua link in the clipboard|No hay enlace .lua en el portapapeles|Kein .lua-Link in der Zwischenablage|Aucun lien .lua dans le presse-papiers
Модулю это запрещено|Not allowed for a module|No permitido para un módulo|Für Module nicht erlaubt|Interdit à un module
Участвовать в бета-версиях|Join beta versions|Participar en versiones beta|An Beta-Versionen teilnehmen|Participer aux versions bêta
Брать самый свежий выпуск, включая пре-релизы|Get the newest build, pre-releases included|Usar la versión más reciente, incluidas las previas|Neueste Version, auch Vorabversionen|La version la plus récente, préversions incluses
Проверка…|Checking…|Comprobando…|Prüfung…|Vérification…
Выпусков на сайте нет|No releases on the site|No hay versiones en el sitio|Keine Versionen auf der Seite|Aucune version sur le site
Доступно обновление|Update available|Actualización disponible|Update verfügbar|Mise à jour disponible
Новой версии нет|No newer version|No hay versión nueva|Keine neuere Version|Pas de nouvelle version
пре-релиз|pre-release|versión previa|Vorabversion|préversion
релиз|release|estable|Release|version stable
коммит|commit|commit|Commit|commit
Обновить|Update|Actualizar|Aktualisieren|Mettre à jour
Установить заново|Reinstall|Reinstalar|Neu installieren|Réinstaller
Установлено|Installed|Instalado|Installiert|Installé
Сохранить копию|Save a copy|Guardar copia|Kopie speichern|Enregistrer une copie
Копировать в буфер|Copy to clipboard|Copiar al portapapeles|In Zwischenablage|Copier
заменить исходный|replace the original|reemplazar el original|Original ersetzen|remplacer l’original
В буфере обмена|In the clipboard|En el portapapeles|In der Zwischenablage|Dans le presse-papiers
Буфер обмена занят|Clipboard is busy|Portapapeles ocupado|Zwischenablage belegt|Presse-papiers occupé
Прежний файл оставлен|The old file was kept|Se conservó el archivo anterior|Alte Datei behalten|Ancien fichier conservé
Сохранение|Saving|Guardado|Speichern|Enregistrement
Заменять оригинал вместо копии|Replace the original instead of a copy|Reemplazar el original en vez de copiar|Original ersetzen statt Kopie|Remplacer l’original au lieu de copier
Прежний файл попадает в корзину|The old file goes to the Recycle Bin|El archivo anterior va a la papelera|Die alte Datei kommt in den Papierkorb|L’ancien fichier va à la corbeille
Обновления|Updates|Actualizaciones|Updates|Mises à jour
Проверить сейчас|Check now|Comprobar ahora|Jetzt prüfen|Vérifier
Формат|Format|Formato|Format|Format
Сжать|Shrink|Reducir|Kleiner|Réduire
Ещё|More|Más|Mehr|Plus
Без звука|Mute|Sin sonido|Stumm|Muet
Дубль|Copy|Duplicar|Duplikat|Doubler
Путь|Path|Ruta|Pfad|Chemin
Имя|Name|Nombre|Name|Nom
Копия в…|Copy to…|Copiar a…|Kopie nach…|Copier vers…
Перенести|Move|Mover|Verschieben|Déplacer
В PDF|To PDF|A PDF|Als PDF|En PDF
Настройки|Settings|Ajustes|Einstellungen|Réglages
Тема|Theme|Tema|Design|Thème
Цвет|Accent|Color|Farbe|Couleur
Язык|Language|Idioma|Sprache|Langue
Системная|System|Sistema|System|Système
Системный|System|Sistema|System|Système
Тёмная|Dark|Oscuro|Dunkel|Sombre
Светлая|Light|Claro|Hell|Clair
Оранжевый|Orange|Naranja|Orange|Orange
Синий|Blue|Azul|Blau|Bleu
Зелёный|Green|Verde|Grün|Vert
Розовый|Pink|Rosa|Pink|Rose
Запускать вместе с Windows|Start with Windows|Iniciar con Windows|Mit Windows starten|Lancer avec Windows
Выход|Exit|Salir|Beenden|Quitter
Размер|Resize|Tamaño|Größe|Taille
Повернуть|Rotate|Girar|Drehen|Pivoter
Скорость|Speed|Velocidad|Tempo|Vitesse
Кадры|Frames|Fotogramas|Bilder|Images
Склеить|Join|Unir|Verbinden|Joindre
Пипетка|Picker|Cuentagotas|Pipette|Pipette
Снимок|Snip|Captura|Foto|Capture
Буфер|Clipboard|Portapapeles|Ablage|Copiés
Не спать|Awake|Despierto|Wach|Éveil
Блок|Lock|Bloquear|Sperren|Verrou
Эмодзи|Emoji|Emoji|Emoji|Émoji
Файл|File|Archivo|Datei|Fichier
Разрезать|Cut up|Trocear|Zerteilen|Découper
Объединить|Merge|Unir PDF|Zusammen|Fusionner
Разделить|Split|Dividir|Teilen|Diviser
Коллаж|Collage|Collage|Collage|Collage
Все окна|Windows|Ventanas|Fenster|Fenêtres
Музыка|Music|Música|Musik|Musique
Утилиты|Tools|Útiles|Werkzeuge|Outils
Терминал|Terminal|Terminal|Terminal|Terminal
Поверх|Float|Flotar|Anheften|Épingler
Без меток|No metadata|Sin metadatos|Ohne Metadaten|Sans métadonnées
Разобрать|Sort|Ordenar|Sortieren|Trier
Отменить|Undo|Deshacer|Zurück|Annuler
Готово|Done|Listo|Fertig|Terminé
Ошибка|Error|Error|Fehler|Erreur
Кадр|Crop|Recortar|Zuschnitt|Rogner
Рядом|Side by side|Lado a lado|Nebeneinander|Côte à côte
Столбцом|Stacked|En columna|Untereinander|En colonne
Сеткой|Grid|Cuadrícula|Raster|Grille
Вправо|Right|Derecha|Rechts|Droite
Влево|Left|Izquierda|Links|Gauche
Обработка|Processing|Procesando|Läuft|En cours
Пред.|Prev|Ant.|Zurück|Préc.
Пауза|Play|Pausa|Pause|Pause
След.|Next|Sig.|Weiter|Suiv.
Материал|Material|Material|Material|Matière
Стекло|Glass|Vidrio|Glas|Verre
Плотный|Solid|Sólido|Fest|Plein
Фильтр|Filter|Filtro|Filter|Filtre
Ч/Б|B&W|B/N|S/W|N&B
Тёплый|Warm|Cálido|Warm|Chaud
Холодный|Cool|Frío|Kalt|Froid
Сепия|Sepia|Sepia|Sepia|Sépia
Негатив|Negative|Negativo|Negativ|Négatif
Контраст|Contrast|Contraste|Kontrast|Contraste
Ярче|Brighter|Más brillo|Heller|Plus clair
Полночь|Midnight|Medianoche|Mitternacht|Minuit
Графит|Graphite|Grafito|Graphit|Graphite
Фиолетовый|Purple|Morado|Lila|Violet
Бирюзовый|Teal|Turquesa|Türkis|Turquoise
Красный|Red|Rojo|Rot|Rouge
Скопировано|Copied|Copiado|Kopiert|Copié
Оникс|Onyx|Ónix|Onyx|Onyx
Обрезать|Trim|Recortar|Kürzen|Couper
Звук|Sound|Sonido|Ton|Son
Выровнять|Normalize|Normalizar|Angleichen|Normaliser
Сохранить|Save|Guardar|Speichern|Enregistrer
Отмена|Cancel|Cancelar|Abbrechen|Annuler
Играть|Play|Reproducir|Abspielen|Lire
Стоп|Stop|Parar|Stopp|Arrêter
Точно|Exact|Exacto|Genau|Précis
Свободно|Free|Libre|Frei|Libre
Начало|Start|Inicio|Anfang|Début
Конец|End|Final|Ende|Fin
Длина|Length|Duración|Länge|Durée
Загрузка|Loading|Cargando|Lädt|Chargement
Нет ffplay|No ffplay|Sin ffplay|Kein ffplay|Pas de ffplay
Громкость|Volume|Volumen|Lautstärke|Volume
дБ|dB|dB|dB|dB
Свой…|Custom…|Otro…|Eigene…|Autre…
Лёгкий|Light|Ligero|Leicht|Léger
По типу|By type|Por tipo|Nach Typ|Par type
По дате|By date|Por fecha|Nach Datum|Par date
По расширению|By extension|Por extensión|Nach Endung|Par extension
Фокус|Focus|Foco|Fokus|Focus
По правилам|By rules|Por reglas|Nach Regeln|Par règles
Плеер|Player|Reproductor|Player|Lecteur
Оригинал|Original|Original|Original|Original
Рисовать|Draw|Dibujar|Zeichnen|Dessiner
Перо|Pen|Lápiz|Stift|Stylo
Стрелка|Arrow|Flecha|Pfeil|Flèche
Маркер|Marker|Marcador|Marker|Surligneur
Шаг назад|Undo|Deshacer|Zurück|Annuler
Страницы|Pages|Páginas|Seiten|Pages
Наоборот|Reverse|Invertir|Umkehren|Inverser
Нечётные|Odd|Impares|Ungerade|Impaires
Чётные|Even|Pares|Gerade|Paires
Подпись|Sign|Firmar|Signieren|Signer
Убрать фон|Remove background|Quitar fondo|Hintergrund entfernen|Supprimer le fond
Линия|Line|Línea|Linie|Ligne
Стр.|Page|Pág.|Seite|Page
Рамка|Frame|Marco|Rahmen|Cadre
Стиль|Style|Estilo|Stil|Style
Классика|Classic|Clásico|Klassisch|Classique
Орбита|Orbit|Órbita|Orbit|Orbite
Жидкое|Liquid|Líquido|Flüssig|Liquide
Моно|Mono|Mono|Mono|Mono
все|all|todas|alle|toutes
Все|All|Todas|Alle|Toutes
Проверить обновления|Check for updates|Buscar actualizaciones|Nach Updates suchen|Rechercher des mises à jour
Проверять обновления автоматически|Check for updates automatically|Buscar actualizaciones automáticamente|Automatisch nach Updates suchen|Rechercher automatiquement les mises à jour
Установлена последняя версия|You have the latest version|Tiene la última versión|Sie haben die neueste Version|Vous avez la dernière version
Нет соединения с сайтом|Can't reach the site|Sin conexión con el sitio|Keine Verbindung zur Seite|Site injoignable
Проверьте подключение к интернету|Check your internet connection|Compruebe su conexión a internet|Prüfen Sie die Internetverbindung|Vérifiez votre connexion internet
Обновление|Update|Actualización|Update|Mise à jour
Установить сейчас?|Install now?|¿Instalar ahora?|Jetzt installieren?|Installer maintenant ?
Да|Yes|Sí|Ja|Oui
Нет|No|No|Nein|Non
Напомнить позже|Remind me later|Recordar más tarde|Später erinnern|Rappeler plus tard
Не напоминать|Don't remind me|No recordar|Nicht erinnern|Ne plus rappeler
Загрузка обновления|Downloading update|Descargando actualización|Update wird geladen|Téléchargement de la mise à jour
Не удалось скачать|Download failed|Error de descarga|Download fehlgeschlagen|Échec du téléchargement
Не удалось|Failed|Error|Fehlgeschlagen|Échec
Фиолет|Violet|Violeta|Violett|Violet
Закат|Sunset|Atardecer|Sonnenuntergang|Couchant
Океан|Ocean|Océano|Ozean|Océan
Мята|Mint|Menta|Minze|Menthe
Прямоугольник|Rectangle|Rectángulo|Rechteck|Rectangle
Круг|Circle|Círculo|Kreis|Cercle
Текст|Text|Texto|Text|Texte
Скрыть|Hide|Ocultar|Verbergen|Masquer
Заливка|Fill|Relleno|Füllung|Remplir
осталось|left|restante|übrig|restant
Поиск текста|Finding text|Buscando texto|Suche Text|Recherche du texte
Текст не найден: рамкой|No text found: use a box|Sin texto: use un cuadro|Kein Text: Rahmen ziehen|Pas de texte : cadre
Клик и Enter|Click, then Enter|Clic y Enter|Klick, dann Enter|Clic puis Entrée
Слова: клик или протяжка|Words: click or drag|Palabras: clic o arrastre|Wörter: Klick oder ziehen|Mots : clic ou glisser";

pub fn t(key: &str) -> &str {
    WORDS.lines().find(|l| l.split('|').next() == Some(key)).and_then(|l| l.split('|').nth(LANG.load(Relaxed))).unwrap_or(key)
}

#[derive(Clone)]
pub struct Item { pub label: String, pub act: &'static str, pub sub: Vec<Item> }

fn item(label: &str, act: &'static str) -> Item { Item { label: t(label).into(), act, sub: Vec::new() } }
fn group(label: &str, act: &'static str, sub: Vec<Item>) -> Item { Item { sub, ..item(label, act) } }

const FILE: [(&str, &str); 6] = [("ZIP", "zip"), ("Дубль", "dup"), ("Путь", "path"), ("Имя", "name"), ("Копия в…", "copyto"), ("Перенести", "move")];

/// кольцо для типа: 0 фото, 1 видео, 2 аудио, 3 остальное; codecs - что умеет видеокарта
pub fn ring(kind: usize, codecs: &[Item], ext: &str, undo: bool, count: usize) -> Vec<Item> {
    let list = |v: &[(&str, &'static str)]| v.iter().map(|(l, a)| item(l, a)).collect::<Vec<_>>();
    // формат, в котором файл уже лежит, не предлагается
    let format = |v: &[(&str, &'static str)]| group("Формат", "", list(&v.iter().copied().filter(|(_, a)| *a != ext).collect::<Vec<_>>()));
    let file = || group("Файл", "", list(&FILE));
    let speed = || group("Скорость", "", list(&[("×0.5", "x05"), ("×1.5", "x15"), ("×2", "x2")]));
    // обрезка и кадр открывают мини-редактор
    let trim = || item("Обрезать", "trim");
    let sound = |mute: bool| { let mut v = list(&[("Громкость", "vol_ed"), ("Выровнять", "norm")]); if mute { v.push(item("Без звука", "mute")); } group("Звук", "", v) };
    let crop = || item("Кадр", "crop");
    // порядок действий в кольце: формат, сжатие, правка, файл, ещё
    match kind {
        0 => {
            let mut v = vec![format(&[("JPG", "jpg"), ("PNG", "png"), ("WebP", "webp")]), item("Сжать", "shrink"),
                group("Размер", "", list(&[("75%", "75"), ("50%", "50"), ("25%", "25")])), crop(),
                group("Повернуть", "", list(&[("Вправо", "rot"), ("Влево", "rotl"), ("180°", "rot180")])),
                group("Фильтр", "", list(&[("Ч/Б", "f_bw"), ("Тёплый", "f_warm"), ("Холодный", "f_cool"), ("Сепия", "f_sepia"), ("Негатив", "f_inv"), ("Контраст", "f_con"), ("Ярче", "f_bri")])),
                group("Рамка", "", list(&[("Фиолет", "fr0"), ("Закат", "fr1"), ("Океан", "fr2"), ("Мята", "fr3"), ("Графит", "fr4"), ("Светлая", "fr5")]))];
            if count > 1 { v.push(group("Коллаж", "", list(&[("Рядом", "collagh"), ("Столбцом", "collagv"), ("Сеткой", "collage")]))); }
            let mut f = file();
            f.sub.insert(0, item("Поверх", "float"));
            v.push(f);
            v.push(group("Ещё", "", list(&[("Рисовать", "mark"), ("В PDF", "pdf"), ("Без меток", "clean"), ("Убрать фон", "bg"), ("QR", "qr")])));
            v
        }
        1 => {
            let mut v = vec![format(&[("MP4", "mp4"), ("GIF", "gif"), ("MP3", "mp3")])];
            if let Some(first) = codecs.first() {
                let mut sizes = codecs.to_vec();
                sizes.extend(list(&[("10 МБ", "mb10"), ("25 МБ", "mb25"), ("50 МБ", "mb50")]));
                v.push(group("Сжать", first.act, sizes));
            }
            v.extend([trim(), speed(), crop(), sound(true), file(), group("Ещё", "", list(&[("Плеер", "player"), ("Разрезать", "split"), ("Склеить", "join"), ("Кадры", "frames")]))]);
            v
        }
        2 => vec![format(&[("MP3", "mp3"), ("WAV", "wav"), ("M4A", "m4a"), ("FLAC", "flac")]), item("Сжать", "small"), trim(), speed(), sound(false), file(),
            group("Ещё", "", list(&[("Плеер", "player"), ("Разрезать", "split"), ("Склеить", "join")]))],
        // «Отменить» видна только там, где есть что отменять
        5 => { let mut v = vec![group("Разобрать", "", list(&[("По типу", "sort"), ("По дате", "sort_date"), ("По расширению", "sort_ext"), ("По правилам", "sort_rules")]))]; if undo { v.push(item("Отменить", "unsort")); } v.extend(list(&[("ZIP", "zip"), ("Путь", "path"), ("Имя", "name"), ("Перенести", "move")])); v }
        4 => list(&[("Объединить", "merge"), ("Разделить", "psplit"), ("Повернуть", "prot"), ("Сжать", "pcomp"), ("Подпись", "sign")]).into_iter().chain([group("Страницы", "", list(&[("Наоборот", "pgrev"), ("Нечётные", "pgodd"), ("Чётные", "pgeven")])), file()]).collect(),
        _ => { let mut v = list(&FILE); v.push(item("Терминал", "term")); v }
    }
}

/// кольцо без файла (Win+Alt): быстрые действия и внешний вид
pub fn quick() -> Vec<Item> {
    let list = |v: &[(&str, &'static str)]| v.iter().map(|(l, a)| item(l, a)).collect::<Vec<_>>();
    vec![item("Не спать", "awake"),
        group("Музыка", "play", list(&[("Пред.", "prev"), ("Пауза", "play"), ("След.", "next")])),
        group("Утилиты", "", list(&[("Пипетка", "pick"), ("Без звука", "vol"), ("Блок", "lock"), ("Фокус", "focus")])),
        group("Тема", "", list(&[("Системная", "t0"), ("Тёмная", "t1"), ("Светлая", "t2"), ("Полночь", "t3"), ("Графит", "t4"), ("Оникс", "t5")])),
        group("Цвет", "", list(&[("Оранжевый", "a0"), ("Синий", "a1"), ("Зелёный", "a2"), ("Розовый", "a3"), ("Фиолетовый", "a4"), ("Бирюзовый", "a5"), ("Красный", "a6"), ("Свой…", "a7")])),
        group("Материал", "", list(&[("Плотный", "m0"), ("Стекло", "m1"), ("Лёгкий", "m2")])),
        group("Стиль", "", list(&[("Классика", "s0"), ("Орбита", "s1"), ("Стекло", "s2"), ("Жидкое", "s3"), ("Моно", "s4")]))]
}

#[cfg(test)]
mod tests {
    #[test]
    fn menus() {
        assert_eq!(super::ring(0, &[], "", false, 1).len(), 9);
        assert!(super::ring(1, &[], "", false, 1).iter().all(|i| i.label != "Сжать"));
        assert!(super::WORDS.lines().all(|l| l.split('|').count() == 5));
    }
}
