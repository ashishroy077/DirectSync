export type Locale = "en" | "hi" | "es" | "de" | "fr" | "ar";
export const LOCALES: { id: Locale; label: string; dir: "ltr" | "rtl" }[] = [
  { id: "en", label: "English", dir: "ltr" },
  { id: "hi", label: "हिन्दी", dir: "ltr" },
  { id: "es", label: "Español", dir: "ltr" },
  { id: "de", label: "Deutsch", dir: "ltr" },
  { id: "fr", label: "Français", dir: "ltr" },
  { id: "ar", label: "العربية", dir: "rtl" },
];
const en = {
  backup: "Back up", library: "My photos", wifi: "Send over Wi-Fi", verify: "Check backup",
  history: "History", settings: "Settings", backUpNow: "Back Up Now", noCloud: "No cloud",
  darkMode: "Dark mode", lightMode: "Light mode", language: "Language",
  titles: {
    backup: ["Back up your phone photos", "Plug in your phone, pick a folder, press Back Up. No cloud, no subscription."],
    library: ["My photos", "Everything already backed up on this PC."],
    wifi: ["Send over Wi-Fi", "No cable? Scan the QR code with your phone and send photos over your home Wi-Fi."],
    verify: ["Check my backup", "Make sure every backed-up photo is complete and undamaged."],
    history: ["History", "Every backup you have run, newest first."],
    settings: ["Settings", "Folders, automatic backup, and phone connection help."],
    about: ["About DirectSync", "Your photos, on your PC. No cloud, no subscription."],
  } as Record<string, [string, string]>,
};
export type Strings = typeof en;
export const STRINGS: Record<Locale, Strings> = {
  en,
  hi: { ...en, backup: "बैकअप", library: "मेरी फ़ोटो", wifi: "Wi-Fi से भेजें", verify: "बैकअप जाँचें", history: "इतिहास", settings: "सेटिंग्स", backUpNow: "अभी बैकअप करें", noCloud: "कोई क्लाउड नहीं", darkMode: "डार्क मोड", lightMode: "लाइट मोड", language: "भाषा",
    titles: { backup: ["अपने फ़ोन की फ़ोटो का बैकअप करें", "फ़ोन जोड़ें, फ़ोल्डर चुनें, बैकअप दबाएँ। कोई क्लाउड नहीं, कोई सब्सक्रिप्शन नहीं।"], library: ["मेरी फ़ोटो", "इस PC पर पहले से बैकअप की गई सब फ़ोटो।"], wifi: ["Wi-Fi से भेजें", "केबल नहीं? QR कोड स्कैन करें और घर के Wi-Fi से फ़ोटो भेजें।"], verify: ["मेरा बैकअप जाँचें", "सुनिश्चित करें कि हर फ़ोटो पूरी और सही है।"], history: ["इतिहास", "आपके सभी बैकअप, नए पहले।"], settings: ["सेटिंग्स", "फ़ोल्डर, ऑटोमैटिक बैकअप और कनेक्शन सहायता।"], about: ["DirectSync के बारे में", "आपकी फ़ोटो, आपके PC पर। कोई क्लाउड नहीं।"] } },
  es: { ...en, backup: "Copiar", library: "Mis fotos", wifi: "Enviar por Wi-Fi", verify: "Comprobar copia", history: "Historial", settings: "Ajustes", backUpNow: "Copiar ahora", noCloud: "Sin nube", darkMode: "Modo oscuro", lightMode: "Modo claro", language: "Idioma",
    titles: { backup: ["Copia las fotos de tu teléfono", "Conecta tu teléfono, elige una carpeta y pulsa Copiar. Sin nube ni suscripción."], library: ["Mis fotos", "Todo lo ya copiado en este PC."], wifi: ["Enviar por Wi-Fi", "¿Sin cable? Escanea el código QR y envía fotos por tu Wi-Fi."], verify: ["Comprobar mi copia", "Asegúrate de que cada foto esté completa y sin daños."], history: ["Historial", "Todas tus copias, la más reciente primero."], settings: ["Ajustes", "Carpetas, copia automática y ayuda de conexión."], about: ["Acerca de DirectSync", "Tus fotos, en tu PC. Sin nube ni suscripción."] } },
  de: { ...en, backup: "Sichern", library: "Meine Fotos", wifi: "Per WLAN senden", verify: "Sicherung prüfen", history: "Verlauf", settings: "Einstellungen", backUpNow: "Jetzt sichern", noCloud: "Keine Cloud", darkMode: "Dunkelmodus", lightMode: "Hellmodus", language: "Sprache",
    titles: { backup: ["Sichere deine Handyfotos", "Handy anschließen, Ordner wählen, Sichern drücken. Keine Cloud, kein Abo."], library: ["Meine Fotos", "Alles, was schon auf diesem PC gesichert ist."], wifi: ["Per WLAN senden", "Kein Kabel? QR-Code scannen und Fotos per Heim-WLAN senden."], verify: ["Sicherung prüfen", "Stelle sicher, dass jedes Foto vollständig und unbeschädigt ist."], history: ["Verlauf", "Alle Sicherungen, neueste zuerst."], settings: ["Einstellungen", "Ordner, automatische Sicherung und Verbindungshilfe."], about: ["Über DirectSync", "Deine Fotos, auf deinem PC. Keine Cloud, kein Abo."] } },
  fr: { ...en, backup: "Sauvegarder", library: "Mes photos", wifi: "Envoyer en Wi-Fi", verify: "Vérifier", history: "Historique", settings: "Réglages", backUpNow: "Sauvegarder", noCloud: "Sans cloud", darkMode: "Mode sombre", lightMode: "Mode clair", language: "Langue",
    titles: { backup: ["Sauvegardez vos photos", "Branchez votre téléphone, choisissez un dossier, appuyez sur Sauvegarder. Sans cloud ni abonnement."], library: ["Mes photos", "Tout ce qui est déjà sauvegardé sur ce PC."], wifi: ["Envoyer en Wi-Fi", "Pas de câble ? Scannez le QR code et envoyez vos photos en Wi-Fi."], verify: ["Vérifier ma sauvegarde", "Assurez-vous que chaque photo est complète et intacte."], history: ["Historique", "Toutes vos sauvegardes, la plus récente d'abord."], settings: ["Réglages", "Dossiers, sauvegarde automatique et aide connexion."], about: ["À propos de DirectSync", "Vos photos, sur votre PC. Sans cloud ni abonnement."] } },
  ar: { ...en, backup: "نسخ احتياطي", library: "صوري", wifi: "إرسال عبر Wi-Fi", verify: "فحص النسخة", history: "السجل", settings: "الإعدادات", backUpNow: "انسخ الآن", noCloud: "بدون سحابة", darkMode: "الوضع الداكن", lightMode: "الوضع الفاتح", language: "اللغة",
    titles: { backup: ["انسخ صور هاتفك احتياطيًا", "صِل هاتفك، اختر مجلدًا، واضغط نسخ. بدون سحابة أو اشتراك."], library: ["صوري", "كل ما تم نسخه على هذا الكمبيوتر."], wifi: ["إرسال عبر Wi-Fi", "لا كابل؟ امسح رمز QR وأرسل الصور عبر Wi-Fi المنزلي."], verify: ["فحص النسخة الاحتياطية", "تأكد أن كل صورة كاملة وسليمة."], history: ["السجل", "كل النسخ الاحتياطية، الأحدث أولًا."], settings: ["الإعدادات", "المجلدات والنسخ التلقائي ومساعدة الاتصال."], about: ["حول DirectSync", "صورك على كمبيوترك. بدون سحابة أو اشتراك."] } },
};
export function loadLocale(): Locale {
  try { const v = localStorage.getItem("directsync-locale"); if (v && v in STRINGS) return v as Locale; } catch { /* ignore */ }
  const nav = (navigator.language || "en").slice(0, 2) as Locale;
  return nav in STRINGS ? nav : "en";
}
