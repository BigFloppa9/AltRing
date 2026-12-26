use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

pub static LANG: AtomicUsize = AtomicUsize::new(0);

/// ru|en|es|de|fr
const WORDS: &str = "Описания нет|No description|Sin descripción|Keine Beschreibung|Aucune description|Nessuna descrizione
Заменить модуль|Replace module|Reemplazar módulo|Modul ersetzen|Remplacer le module|Sostituisci modulo
Модуль установлен|Module installed|Módulo instalado|Modul installiert|Module installé|Modulo installato
Модули|Modules|Módulos|Module|Modules|Moduli
Модулей пока нет|No modules yet|Aún no hay módulos|Noch keine Module|Aucun module|Ancora nessun modulo
доступ|access|acceso|Zugriff|accès|accesso
Из файла|From file|Desde archivo|Aus Datei|Depuis un fichier|Da file
По ссылке|From link|Desde enlace|Per Link|Par lien|Da link
Шаблон|Template|Plantilla|Vorlage|Modèle|Modello
Ссылка берётся из буфера обмена|The link is taken from the clipboard|El enlace se toma del portapapeles|Der Link kommt aus der Zwischenablage|Le lien vient du presse-papiers|Il link viene preso dagli appunti
Применить|Apply|Aplicar|Anwenden|Appliquer|Applica
Модуль не установлен|Module not installed|Módulo no instalado|Modul nicht installiert|Module non installé|Modulo non installato
Установить модуль|Install module|Instalar módulo|Modul installieren|Installer le module|Installa modulo
Удалить модуль|Delete module|Eliminar módulo|Modul löschen|Supprimer le module|Elimina modulo
Автор|Author|Autor|Autor|Auteur|Autore
Кнопки|Buttons|Botones|Knöpfe|Boutons|Pulsanti
В буфере нет ссылки на .lua|No .lua link in the clipboard|No hay enlace .lua en el portapapeles|Kein .lua-Link in der Zwischenablage|Aucun lien .lua dans le presse-papiers|Nessun link .lua negli appunti
Модулю это запрещено|Not allowed for a module|No permitido para un módulo|Für Module nicht erlaubt|Interdit à un module|Non consentito a un modulo
Участвовать в бета-версиях|Join beta versions|Participar en versiones beta|An Beta-Versionen teilnehmen|Participer aux versions bêta|Partecipa alle versioni beta
Брать самый свежий выпуск, включая пре-релизы|Get the newest build, pre-releases included|Usar la versión más reciente, incluidas las previas|Neueste Version, auch Vorabversionen|La version la plus récente, préversions incluses|La versione più recente, anche in anteprima
Проверка…|Checking…|Comprobando…|Prüfung…|Vérification…|Controllo…
Выпусков на сайте нет|No releases on the site|No hay versiones en el sitio|Keine Versionen auf der Seite|Aucune version sur le site|Nessuna versione sul sito
Доступно обновление|Update available|Actualización disponible|Update verfügbar|Mise à jour disponible|Aggiornamento disponibile
Новой версии нет|No newer version|No hay versión nueva|Keine neuere Version|Pas de nouvelle version|Nessuna nuova versione
пре-релиз|pre-release|versión previa|Vorabversion|préversion|pre-release
релиз|release|estable|Release|version stable|release
коммит|commit|commit|Commit|commit|commit
Обновить|Update|Actualizar|Aktualisieren|Mettre à jour|Aggiorna
Установить заново|Reinstall|Reinstalar|Neu installieren|Réinstaller|Reinstalla
Установлено|Installed|Instalado|Installiert|Installé|Installata
Сохранить копию|Save a copy|Guardar copia|Kopie speichern|Enregistrer une copie|Salva una copia
Копировать в буфер|Copy to clipboard|Copiar al portapapeles|In Zwischenablage|Copier|Copia negli appunti
заменить исходный|replace the original|reemplazar el original|Original ersetzen|remplacer l’original|sostituisci l’originale
В буфере обмена|In the clipboard|En el portapapeles|In der Zwischenablage|Dans le presse-papiers|Negli appunti
Буфер обмена занят|Clipboard is busy|Portapapeles ocupado|Zwischenablage belegt|Presse-papiers occupé|Appunti occupati
Прежний файл оставлен|The old file was kept|Se conservó el archivo anterior|Alte Datei behalten|Ancien fichier conservé|Il vecchio file è stato tenuto
Сохранение|Saving|Guardado|Speichern|Enregistrement|Salvataggio
Заменять оригинал вместо копии|Replace the original instead of a copy|Reemplazar el original en vez de copiar|Original ersetzen statt Kopie|Remplacer l’original au lieu de copier|Sostituisci l’originale invece di copiare
Прежний файл попадает в корзину|The old file goes to the Recycle Bin|El archivo anterior va a la papelera|Die alte Datei kommt in den Papierkorb|L’ancien fichier va à la corbeille|Il vecchio file va nel Cestino
Обновления|Updates|Actualizaciones|Updates|Mises à jour|Aggiornamenti
Проверить сейчас|Check now|Comprobar ahora|Jetzt prüfen|Vérifier|Controlla ora
Формат|Format|Formato|Format|Format|Formato
Сжать|Shrink|Reducir|Kleiner|Réduire|Comprimi
Ещё|More|Más|Mehr|Plus|Altro
Без звука|Mute|Sin sonido|Stumm|Muet|Muto
Дубль|Copy|Duplicar|Duplikat|Doubler|Duplica
Путь|Path|Ruta|Pfad|Chemin|Percorso
Имя|Name|Nombre|Name|Nom|Nome
Копия в…|Copy to…|Copiar a…|Kopie nach…|Copier vers…|Copia in…
Перенести|Move|Mover|Verschieben|Déplacer|Sposta
В PDF|To PDF|A PDF|Als PDF|En PDF|In PDF
Настройки|Settings|Ajustes|Einstellungen|Réglages|Impostazioni
Тема|Theme|Tema|Design|Thème|Tema
Цвет|Accent|Color|Farbe|Couleur|Colore
Язык|Language|Idioma|Sprache|Langue|Lingua
Системная|System|Sistema|System|Système|Di sistema
Системный|System|Sistema|System|Système|Di sistema
Тёмная|Dark|Oscuro|Dunkel|Sombre|Scuro
Светлая|Light|Claro|Hell|Clair|Chiaro
Оранжевый|Orange|Naranja|Orange|Orange|Arancione
Синий|Blue|Azul|Blau|Bleu|Blu
Зелёный|Green|Verde|Grün|Vert|Verde
Розовый|Pink|Rosa|Pink|Rose|Rosa
Запускать вместе с Windows|Start with Windows|Iniciar con Windows|Mit Windows starten|Lancer avec Windows|Avvia con Windows
Выход|Exit|Salir|Beenden|Quitter|Esci
Размер|Resize|Tamaño|Größe|Taille|Dimensioni
Повернуть|Rotate|Girar|Drehen|Pivoter|Ruota
Скорость|Speed|Velocidad|Tempo|Vitesse|Velocità
Кадры|Frames|Fotogramas|Bilder|Images|Fotogrammi
Склеить|Join|Unir|Verbinden|Joindre|Unisci
Пипетка|Picker|Cuentagotas|Pipette|Pipette|Contagocce
Снимок|Snip|Captura|Foto|Capture|Cattura
Буфер|Clipboard|Portapapeles|Ablage|Copiés|Appunti
Не спать|Awake|Despierto|Wach|Éveil|Resta attivo
Блок|Lock|Bloquear|Sperren|Verrou|Blocca
Эмодзи|Emoji|Emoji|Emoji|Émoji|Emoji
Файл|File|Archivo|Datei|Fichier|File
Разрезать|Cut up|Trocear|Zerteilen|Découper|Dividi
Объединить|Merge|Unir PDF|Zusammen|Fusionner|Unisci
Разделить|Split|Dividir|Teilen|Diviser|Separa
Коллаж|Collage|Collage|Collage|Collage|Collage
Все окна|Windows|Ventanas|Fenster|Fenêtres|Finestre
Музыка|Music|Música|Musik|Musique|Musica
Утилиты|Tools|Útiles|Werkzeuge|Outils|Strumenti
Терминал|Terminal|Terminal|Terminal|Terminal|Terminale
Поверх|Float|Flotar|Anheften|Épingler|In primo piano
Без меток|No metadata|Sin metadatos|Ohne Metadaten|Sans métadonnées|Senza metadati
Разобрать|Sort|Ordenar|Sortieren|Trier|Riordina
Отменить|Undo|Deshacer|Zurück|Annuler|Annulla
Готово|Done|Listo|Fertig|Terminé|Fatto
Ошибка|Error|Error|Fehler|Erreur|Errore
Кадр|Crop|Recortar|Zuschnitt|Rogner|Ritaglia
Рядом|Side by side|Lado a lado|Nebeneinander|Côte à côte|Affiancate
Столбцом|Stacked|En columna|Untereinander|En colonne|In colonna
Сеткой|Grid|Cuadrícula|Raster|Grille|A griglia
Вправо|Right|Derecha|Rechts|Droite|A destra
Влево|Left|Izquierda|Links|Gauche|A sinistra
Обработка|Processing|Procesando|Läuft|En cours|Elaborazione
Пред.|Prev|Ant.|Zurück|Préc.|Prec.
Пауза|Play|Pausa|Pause|Pause|Play
След.|Next|Sig.|Weiter|Suiv.|Succ.
Материал|Material|Material|Material|Matière|Materiale
Стекло|Glass|Vidrio|Glas|Verre|Vetro
Плотный|Solid|Sólido|Fest|Plein|Pieno
Фильтр|Filter|Filtro|Filter|Filtre|Filtro
Ч/Б|B&W|B/N|S/W|N&B|B/N
Тёплый|Warm|Cálido|Warm|Chaud|Caldo
Холодный|Cool|Frío|Kalt|Froid|Freddo
Сепия|Sepia|Sepia|Sepia|Sépia|Seppia
Негатив|Negative|Negativo|Negativ|Négatif|Negativo
Контраст|Contrast|Contraste|Kontrast|Contraste|Contrasto
Ярче|Brighter|Más brillo|Heller|Plus clair|Più luce
Полночь|Midnight|Medianoche|Mitternacht|Minuit|Mezzanotte
Графит|Graphite|Grafito|Graphit|Graphite|Grafite
Фиолетовый|Purple|Morado|Lila|Violet|Viola
Бирюзовый|Teal|Turquesa|Türkis|Turquoise|Turchese
Красный|Red|Rojo|Rot|Rouge|Rosso
Скопировано|Copied|Copiado|Kopiert|Copié|Copiato
Оникс|Onyx|Ónix|Onyx|Onyx|Onice
Обрезать|Trim|Recortar|Kürzen|Couper|Taglia
Звук|Sound|Sonido|Ton|Son|Audio
Выровнять|Normalize|Normalizar|Angleichen|Normaliser|Normalizza
Сохранить|Save|Guardar|Speichern|Enregistrer|Salva
Отмена|Cancel|Cancelar|Abbrechen|Annuler|Annulla
Играть|Play|Reproducir|Abspielen|Lire|Riproduci
Стоп|Stop|Parar|Stopp|Arrêter|Stop
Точно|Exact|Exacto|Genau|Précis|Preciso
Свободно|Free|Libre|Frei|Libre|Libero
Начало|Start|Inicio|Anfang|Début|Inizio
Конец|End|Final|Ende|Fin|Fine
Длина|Length|Duración|Länge|Durée|Durata
Загрузка|Loading|Cargando|Lädt|Chargement|Caricamento
Нет ffplay|No ffplay|Sin ffplay|Kein ffplay|Pas de ffplay|ffplay mancante
Громкость|Volume|Volumen|Lautstärke|Volume|Volume
дБ|dB|dB|dB|dB|dB
Свой…|Custom…|Otro…|Eigene…|Autre…|Scegli…
Лёгкий|Light|Ligero|Leicht|Léger|Leggero
По типу|By type|Por tipo|Nach Typ|Par type|Per tipo
По дате|By date|Por fecha|Nach Datum|Par date|Per data
По расширению|By extension|Por extensión|Nach Endung|Par extension|Per estensione
Фокус|Focus|Foco|Fokus|Focus|Concentrazione
По правилам|By rules|Por reglas|Nach Regeln|Par règles|Per regole
Плеер|Player|Reproductor|Player|Lecteur|Lettore
Оригинал|Original|Original|Original|Original|Originale
Рисовать|Draw|Dibujar|Zeichnen|Dessiner|Disegna
Перо|Pen|Lápiz|Stift|Stylo|Penna
Стрелка|Arrow|Flecha|Pfeil|Flèche|Freccia
Маркер|Marker|Marcador|Marker|Surligneur|Evidenziatore
Шаг назад|Undo|Deshacer|Zurück|Annuler|Passo indietro
Страницы|Pages|Páginas|Seiten|Pages|Pagine
Наоборот|Reverse|Invertir|Umkehren|Inverser|Inverti
Нечётные|Odd|Impares|Ungerade|Impaires|Dispari
Чётные|Even|Pares|Gerade|Paires|Pari
Подпись|Sign|Firmar|Signieren|Signer|Firma
Убрать фон|Remove background|Quitar fondo|Hintergrund entfernen|Supprimer le fond|Togli sfondo
Линия|Line|Línea|Linie|Ligne|Linea
Стр.|Page|Pág.|Seite|Page|Pag.
Рамка|Frame|Marco|Rahmen|Cadre|Cornice
Стиль|Style|Estilo|Stil|Style|Stile
Классика|Classic|Clásico|Klassisch|Classique|Classico
Орбита|Orbit|Órbita|Orbit|Orbite|Orbita
Жидкое|Liquid|Líquido|Flüssig|Liquide|Liquido
Моно|Mono|Mono|Mono|Mono|Mono
все|all|todas|alle|toutes|tutte
Все|All|Todas|Alle|Toutes|Tutte
Проверить обновления|Check for updates|Buscar actualizaciones|Nach Updates suchen|Rechercher des mises à jour|Cerca aggiornamenti
Проверять обновления автоматически|Check for updates automatically|Buscar actualizaciones automáticamente|Automatisch nach Updates suchen|Rechercher automatiquement les mises à jour|Controlla gli aggiornamenti in automatico
Установлена последняя версия|You have the latest version|Tiene la última versión|Sie haben die neueste Version|Vous avez la dernière version|Hai l’ultima versione
Нет соединения с сайтом|Can't reach the site|Sin conexión con el sitio|Keine Verbindung zur Seite|Site injoignable|Sito non raggiungibile
Проверьте подключение к интернету|Check your internet connection|Compruebe su conexión a internet|Prüfen Sie die Internetverbindung|Vérifiez votre connexion internet|Controlla la connessione a Internet
Обновление|Update|Actualización|Update|Mise à jour|Aggiornamento
Установить сейчас?|Install now?|¿Instalar ahora?|Jetzt installieren?|Installer maintenant ?|Installare ora?
Да|Yes|Sí|Ja|Oui|Sì
Нет|No|No|Nein|Non|No
Напомнить позже|Remind me later|Recordar más tarde|Später erinnern|Rappeler plus tard|Più tardi
Не напоминать|Don't remind me|No recordar|Nicht erinnern|Ne plus rappeler|Non ricordare
Загрузка обновления|Downloading update|Descargando actualización|Update wird geladen|Téléchargement de la mise à jour|Scarico l’aggiornamento
Не удалось скачать|Download failed|Error de descarga|Download fehlgeschlagen|Échec du téléchargement|Download non riuscito
Не удалось|Failed|Error|Fehlgeschlagen|Échec|Non riuscito
Фиолет|Violet|Violeta|Violett|Violet|Viola
Закат|Sunset|Atardecer|Sonnenuntergang|Couchant|Tramonto
Океан|Ocean|Océano|Ozean|Océan|Oceano
Мята|Mint|Menta|Minze|Menthe|Menta
Прямоугольник|Rectangle|Rectángulo|Rechteck|Rectangle|Rettangolo
Круг|Circle|Círculo|Kreis|Cercle|Cerchio
Текст|Text|Texto|Text|Texte|Testo
Скрыть|Hide|Ocultar|Verbergen|Masquer|Nascondi
Заливка|Fill|Relleno|Füllung|Remplir|Riempi
осталось|left|restante|übrig|restant|rimanenti
Поиск текста|Finding text|Buscando texto|Suche Text|Recherche du texte|Cerco il testo
Текст не найден: рамкой|No text found: use a box|Sin texto: use un cuadro|Kein Text: Rahmen ziehen|Pas de texte : cadre|Testo non trovato: usa un riquadro
Клик и Enter|Click, then Enter|Clic y Enter|Klick, dann Enter|Clic puis Entrée|Clic e Invio
Слова: клик или протяжка|Words: click or drag|Palabras: clic o arrastre|Wörter: Klick oder ziehen|Mots : clic ou glisser|Parole: clic o trascina";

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
        assert!(super::WORDS.lines().all(|l| l.split('|').count() == 6));
    }
}
