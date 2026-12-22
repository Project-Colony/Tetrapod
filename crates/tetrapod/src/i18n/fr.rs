//! French. Same keys as en.rs, written as French rather than translated word
//! for word. A no-break space keeps each colon on the line of the word before
//! it.

pub(super) const STRINGS: &[(&str, &str)] = &[
    // Command line
    (
        "usage",
        "Utilisation\u{a0}: {bin} [OPTION]\n              {bin} send FICHIER...\n              {bin} show\n\n\
         Sans argument, {name} ouvre sa fenêtre. Avec send, les fichiers et\n\
         dossiers sont prêts dans la fenêtre\u{a0}: choisissez-y un appareil. Quand\n\
         {name} tourne déjà, send et show ramènent sa fenêtre devant.\n\n\
         Options\u{a0}:\n\
         \x20     --background  Démarre sans fenêtre, pour recevoir des fichiers\n\
         \x20 -h, --help        Affiche cette aide et quitte\n\
         \x20 -V, --version     Affiche la version et quitte",
    ),
    ("unknown_argument", "Argument inconnu\u{a0}: {arg}"),
    (
        "send_no_file",
        "send attend au moins un fichier ou un dossier.",
    ),
    (
        "send_cannot_read",
        "Impossible de lire {file}\u{a0}: {error}",
    ),
    (
        "instance_no_answer",
        "Tetrapod tourne mais ne répond pas. Fermez-le, puis réessayez.",
    ),
    // Sidebar
    ("nav_sections", "Sections"),
    ("nav_home", "Accueil"),
    (
        "nav_hint",
        "Cliquez sur {name} pour ouvrir les préférences, Échap les ferme",
    ),
    // Home
    ("home_empty", "Rien ici pour l’instant."),
    (
        "home_empty_desc",
        "Pour l’instant, cette fenêtre liste seulement les appareils autour.",
    ),
    // The engine, and what can go wrong
    (
        "engine_failed",
        "Rien ne peut être envoyé ni reçu\u{a0}: {error}",
    ),
    ("size_units", "o ko Mo Go To"),
    ("device_here", "{name} ({code}) est là"),
    ("device_away", "{name} ({code}) n’est pas là"),
    (
        "failure_not_an_address",
        "Ce n’est pas une adresse. Tapez par exemple 192.168.1.24, ou #24 pour la fin de la vôtre.",
    ),
    (
        "failure_itself",
        "C’est l’adresse de cet ordinateur. Tapez celle que l’autre appareil affiche.",
    ),
    (
        "failure_unreachable",
        "L’appareil ne répond pas. Ouvrez-y LocalSend ou Tetrapod, sur le même réseau.",
    ),
    (
        "failure_someone_else",
        "Un autre appareil répond à cette adresse. Rien n’a été envoyé. Relancez la recherche pour trouver le bon.",
    ),
    (
        "failure_not_encrypted",
        "Le chiffrement est coupé sur cet appareil. Activez-le dans les réglages réseau de LocalSend.",
    ),
    ("failure_refused", "L’autre appareil a refusé."),
    (
        "failure_busy",
        "L’autre appareil est occupé par un autre transfert. Réessayez quand il sera fini.",
    ),
    (
        "failure_blocked",
        "Trop de codes PIN faux. Relancez l’application sur l’autre appareil, puis réessayez.",
    ),
    (
        "failure_no_answer",
        "Personne n’a répondu sur l’autre appareil. Renvoyez quand quelqu’un sera devant.",
    ),
    (
        "failure_unexpected",
        "L’autre appareil a donné une réponse que Tetrapod ne comprend pas (code {status}). Mettez son application à jour.",
    ),
    ("failure_cancelled", "Annulé."),
    ("failure_cancelled_by_peer", "Annulé sur l’autre appareil."),
    (
        "failure_cut",
        "La connexion a été coupée. Vérifiez le Wi-Fi des deux appareils, puis renvoyez.",
    ),
    (
        "failure_silent",
        "Plus rien n’arrive depuis une minute, le transfert a donc été arrêté. Gardez l’application ouverte sur l’autre appareil et renvoyez.",
    ),
    (
        "failure_closed",
        "Tetrapod a été fermé pendant le transfert.",
    ),
    ("failure_vanished", "Le fichier n’est plus là."),
    (
        "failure_unreadable",
        "Le fichier ne peut pas être lu. Vérifiez ses droits d’accès.",
    ),
    (
        "failure_changed",
        "Le fichier a changé pendant l’envoi. Renvoyez-le.",
    ),
    (
        "failure_not_saved",
        "L’autre appareil n’a pas pu enregistrer le fichier. Vérifiez sa place libre.",
    ),
    (
        "failure_damaged",
        "Ce qui est arrivé n’est pas ce qui était annoncé, le fichier n’a donc pas été gardé. Renvoyez-le.",
    ),
    (
        "failure_nothing_to_send",
        "Il n’y a aucun fichier dans ce que vous avez choisi.",
    ),
    (
        "failure_too_many_files",
        "Un transfert de plus de {most} fichiers a été refusé. Demandez un zip, ou plusieurs envois.",
    ),
    (
        "failure_impossible_size",
        "Un transfert a été refusé, car la taille annoncée est impossible.",
    ),
    (
        "failure_no_room",
        "Pas assez de place\u{a0}: {needed} à recevoir, {free} libres, et il doit toujours en rester {reserve}. Choisissez un autre dossier ou faites de la place.",
    ),
    (
        "failure_folder_missing",
        "Le dossier {path} n’est pas là. Branchez son disque ou choisissez un autre dossier.",
    ),
    (
        "failure_cannot_write",
        "Impossible d’écrire dans {path}\u{a0}: {detail}. Choisissez un autre dossier.",
    ),
    (
        "failure_identity_damaged",
        "Le certificat de cet ordinateur est illisible, dans {path}. Remettez une copie du fichier, ou créez un nouveau certificat\u{a0}: vos appareils verront alors cet ordinateur comme un nouveau.",
    ),
    (
        "failure_known_damaged",
        "La liste des appareils connus est illisible. Elle est gardée sous {path}, et une nouvelle commence vide\u{a0}: acceptez à nouveau vos appareils.",
    ),
    (
        "failure_storage",
        "Impossible d’écrire {path}\u{a0}: {detail}. Vérifiez la place libre et les droits d’accès.",
    ),
    // Preferences, beyond the shared Colony labels
    ("preferences_section_language", "Langue"),
    (
        "preferences_language_desc",
        "La langue de l’interface. Un changement s’applique aussitôt.",
    ),
    ("preferences_language", "Langue de l’interface"),
    (
        "preferences_language_auto_desc",
        "Automatique suit la langue du système.",
    ),
    ("preferences_language_auto", "Automatique"),
    ("preferences_language_en", "English"),
    ("preferences_language_fr", "Français"),
    (
        "preferences_about_desc",
        "Des fichiers entre les appareils de votre réseau, avec le protocole LocalSend.",
    ),
    ("preferences_about_version", "Version {version}"),
    (
        "preferences_about_license",
        "Licence\u{a0}: GPL-3.0-or-later",
    ),
    ("preferences_about_source", "Code source\u{a0}: {url}"),
    (
        "preferences_about_file",
        "Fichier de préférences\u{a0}: {path}",
    ),
    ("preferences_about_log", "Journal\u{a0}: {path}"),
    (
        "preferences_about_no_folder",
        "aucun, ce système n’a pas de dossier pour lui",
    ),
    (
        "preferences_save_failed",
        "Impossible d’enregistrer les préférences\u{a0}: {error}",
    ),
    (
        "preferences_load_failed",
        "Impossible de lire les préférences enregistrées, les valeurs par défaut sont utilisées\u{a0}: {error}",
    ),
];
