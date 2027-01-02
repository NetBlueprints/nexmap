//! Checks secret notes and ordinary notes in 7 languages across every export.
#![allow(clippy::unwrap_used)]

use std::io::Read;

use nexmap_engine::LengthUnit;
use nexmap_export::{
    csv,
    diagram::DiagramOptions,
    document,
    onesheet::{self, SheetOptions},
    package::{self, PackageOptions},
    services,
};
use nexmap_model::*;
use nexmap_plan::redact::{RedactOptions, redact};
use nexmap_rack::schedules::Scope as RackScope;

struct Note {
    lang: &'static str,
    text: &'static str,
    secret: &'static str,
}

const SECRETS: &[Note] = &[
    // English (35)
    Note { lang: "en", text: "DB_PASS=Birch72", secret: "Birch72" },
    Note { lang: "en", text: "REDIS_PASSWORD=Linden91", secret: "Linden91" },
    Note { lang: "en", text: "TEST_PASS=Tulip44", secret: "Tulip44" },
    Note { lang: "en", text: "WIFI_PSK=Meadow88", secret: "Meadow88" },
    Note { lang: "en", text: "ADMIN_PIN=4927", secret: "4927" },
    Note { lang: "en", text: "SMTP_SECRET=Clover35", secret: "Clover35" },
    Note { lang: "en", text: "SIM1 PIN: 8392", secret: "8392" },
    Note { lang: "en", text: "AP2 PIN: 4819", secret: "4819" },
    Note { lang: "en", text: "Voicemail PIN: 6153", secret: "6153" },
    Note { lang: "en", text: "Rack 4 PIN: 7294", secret: "7294" },
    Note { lang: "en", text: "Wi-Fi password: Cedar49", secret: "Cedar49" },
    Note { lang: "en", text: "Guest Wi-Fi: PineTree22", secret: "PineTree22" },
    Note { lang: "en", text: "WIFI:S:OfficeNet;T:WPA;P:Maple83;;", secret: "Maple83" },
    Note { lang: "en", text: "WLAN key: Alder57", secret: "Alder57" },
    Note { lang: "en", text: "Door code: 5831", secret: "5831" },
    Note { lang: "en", text: "Back gate code: 9247", secret: "9247" },
    Note { lang: "en", text: "Keybox code: 3618", secret: "3618" },
    Note { lang: "en", text: "Server room door: 4729", secret: "4729" },
    Note { lang: "en", text: "admin / Falcon84", secret: "Falcon84" },
    Note { lang: "en", text: "root: Osprey77", secret: "Osprey77" },
    Note { lang: "en", text: "login: operator / Heron39", secret: "Heron39" },
    Note { lang: "en", text: "https://svc:Plover62@192.0.2.15/api", secret: "Plover62" },
    Note { lang: "en", text: "sshpass -p Wren91 ssh ops@192.0.2.10", secret: "Wren91" },
    Note { lang: "en", text: "The password for the NAS is Chestnut61.", secret: "Chestnut61" },
    Note { lang: "en", text: "Password: jasmine, rack 3", secret: "jasmine" },
    Note { lang: "en", text: "Password for backup vault: Hazel", secret: "vault: Hazel" },
    Note { lang: "en", text: "Use pin 6482 on the lobby keypad", secret: "6482" },
    Note { lang: "en", text: "Wifi passphrase is Rowan", secret: "Rowan" },
    Note { lang: "en", text: "Boot password = ElmTree", secret: "ElmTree" },
    Note { lang: "en", text: "Root password: willow", secret: "willow" },
    Note { lang: "en", text: "SNMP community: Cobalt93", secret: "Cobalt93" },
    Note { lang: "en", text: "API key: TokenMaple74", secret: "TokenMaple74" },
    Note { lang: "en", text: "Pass: sorrel", secret: "sorrel" },
    Note { lang: "en", text: "Access code: 7193", secret: "7193" },
    Note { lang: "en", text: "Unlock PIN: 2846", secret: "2846" },
    // German (35)
    Note { lang: "de", text: "DB_PASSWORT=Buche64", secret: "Buche64" },
    Note { lang: "de", text: "WLAN_SCHLUESSEL=Tanne81", secret: "Tanne81" },
    Note { lang: "de", text: "TEST_PASS=Fichte29", secret: "Fichte29" },
    Note { lang: "de", text: "SIM1 PIN: 5728", secret: "5728" },
    Note { lang: "de", text: "Tür 2 PIN: 3946", secret: "3946" },
    Note { lang: "de", text: "Geheimzahl: 8412", secret: "8412" },
    Note { lang: "de", text: "Zutrittscode: 6391", secret: "6391" },
    Note { lang: "de", text: "Türcode: 4825", secret: "4825" },
    Note { lang: "de", text: "Torcode: 7519", secret: "7519" },
    Note { lang: "de", text: "Code Eingang: 2948", secret: "2948" },
    Note { lang: "de", text: "WLAN Passwort: Eiche45", secret: "Eiche45" },
    Note { lang: "de", text: "Gäste-WLAN: Birke73", secret: "Birke73" },
    Note { lang: "de", text: "WLAN-Schlüssel: Kiefer38", secret: "Kiefer38" },
    Note { lang: "de", text: "Passwort: Ahorn", secret: "Ahorn" },
    Note { lang: "de", text: "Kennwort: Linde, Schrank 2", secret: "Linde" },
    Note { lang: "de", text: "Zugangsdaten: admin / Erle94", secret: "Erle94" },
    Note { lang: "de", text: "Benutzername: technik, Passwort: Ulme52", secret: "Ulme52" },
    Note { lang: "de", text: "Admin-Passwort: Pappel", secret: "Pappel" },
    Note { lang: "de", text: "Das Passwort für den Switch ist Weide68.", secret: "Weide68" },
    Note { lang: "de", text: "Router Kennwort = Kastanie", secret: "Kastanie" },
    Note { lang: "de", text: "PIN für Alarmanlage: 9174", secret: "9174" },
    Note { lang: "de", text: "Tresor-Code: 3685", secret: "3685" },
    Note { lang: "de", text: "Schlüsselsafe: 5271", secret: "5271" },
    Note { lang: "de", text: "Root-Passwort: Lärche", secret: "Lärche" },
    Note { lang: "de", text: "SNMP Community: Nebel41", secret: "Nebel41" },
    Note { lang: "de", text: "Passwort Fritzbox: Ginster", secret: "Ginster" },
    Note { lang: "de", text: "API_KEY=Distel83", secret: "Distel83" },
    Note { lang: "de", text: "Anmeldung: betrieb / Klee67", secret: "Klee67" },
    Note { lang: "de", text: "Geräte-PIN: 6824", secret: "6824" },
    Note { lang: "de", text: "Türpin: 4195", secret: "4195" },
    Note { lang: "de", text: "Admin: Falter59", secret: "Falter59" },
    Note { lang: "de", text: "Notfallpasswort: Moos", secret: "Moos" },
    Note { lang: "de", text: "Boot-Kennwort: Farn33", secret: "Farn33" },
    Note { lang: "de", text: "Wi-Fi Kennwort: Hasel", secret: "Hasel" },
    Note { lang: "de", text: "Zugangscode Lager: 7352", secret: "7352" },
    // Spanish (35)
    Note { lang: "es", text: "CLAVE_BD=Roble54", secret: "Roble54" },
    Note { lang: "es", text: "PASS_WIFI=Pino89", secret: "Pino89" },
    Note { lang: "es", text: "TEST_PASS=Sauce31", secret: "Sauce31" },
    Note { lang: "es", text: "PIN SIM1: 4821", secret: "4821" },
    Note { lang: "es", text: "Puerta 2 PIN: 7639", secret: "7639" },
    Note { lang: "es", text: "Código de acceso: 5914", secret: "5914" },
    Note { lang: "es", text: "Código de puerta: 8273", secret: "8273" },
    Note { lang: "es", text: "Clave de entrada: 3468", secret: "3468" },
    Note { lang: "es", text: "Código alarma: 6195", secret: "6195" },
    Note { lang: "es", text: "Contraseña: Cedro", secret: "Cedro" },
    Note { lang: "es", text: "Contraseña Wi-Fi: Fresno62", secret: "Fresno62" },
    Note { lang: "es", text: "Clave Wi-Fi: Álamo47", secret: "Álamo47" },
    Note { lang: "es", text: "Contraseña invitados: Olivo", secret: "Olivo" },
    Note { lang: "es", text: "Contraseña: laurel, rack 2", secret: "laurel" },
    Note { lang: "es", text: "La contraseña del router es Nogal75.", secret: "Nogal75" },
    Note { lang: "es", text: "Clave de acceso: Ciprés", secret: "Ciprés" },
    Note { lang: "es", text: "Usuario: soporte / Palma84", secret: "Palma84" },
    Note { lang: "es", text: "Acceso: admin / Encina26", secret: "Encina26" },
    Note { lang: "es", text: "Inicio de sesión: operador / Haya93", secret: "Haya93" },
    Note { lang: "es", text: "Clave raíz: Abeto", secret: "Abeto" },
    Note { lang: "es", text: "Contraseña administrador: Laurel", secret: "Laurel" },
    Note { lang: "es", text: "PIN del teléfono: 2847", secret: "2847" },
    Note { lang: "es", text: "Código del garaje: 9512", secret: "9512" },
    Note { lang: "es", text: "Clave buzón: 6437", secret: "6437" },
    Note { lang: "es", text: "Llave Wi-Fi: Enebro", secret: "Enebro" },
    Note { lang: "es", text: "API_TOKEN=Retama78", secret: "Retama78" },
    Note { lang: "es", text: "Contraseña UPS: Romero", secret: "Romero" },
    Note { lang: "es", text: "Llave privada: Tomillo91", secret: "Tomillo91" },
    Note { lang: "es", text: "Clave panel: Brezo53", secret: "Brezo53" },
    Note { lang: "es", text: "Código candado: 4791", secret: "4791" },
    Note { lang: "es", text: "PIN puerta: 8364", secret: "8364" },
    Note { lang: "es", text: "Clave servidor: Madroño", secret: "Madroño" },
    Note { lang: "es", text: "Pass: Jara42", secret: "Jara42" },
    Note { lang: "es", text: "Código caja: 1958", secret: "1958" },
    Note { lang: "es", text: "PIN router: 7416", secret: "7416" },
    // French (35)
    Note { lang: "fr", text: "MOT_DE_PASSE=Chêne48", secret: "Chêne48" },
    Note { lang: "fr", text: "CLE_WIFI=Sapin72", secret: "Sapin72" },
    Note { lang: "fr", text: "TEST_PASS=Hêtre19", secret: "Hêtre19" },
    Note { lang: "fr", text: "PIN SIM1: 6384", secret: "6384" },
    Note { lang: "fr", text: "Téléphone 2 PIN: 9127", secret: "9127" },
    Note { lang: "fr", text: "Code d'accès: 4752", secret: "4752" },
    Note { lang: "fr", text: "Code de la porte: 8391", secret: "8391" },
    Note { lang: "fr", text: "Code portail: 2648", secret: "2648" },
    Note { lang: "fr", text: "Code alarme: 5937", secret: "5937" },
    Note { lang: "fr", text: "Mot de passe: Saule", secret: "Saule" },
    Note { lang: "fr", text: "Mot de passe Wi-Fi: Bouleau65", secret: "Bouleau65" },
    Note { lang: "fr", text: "Mot de passe invité: Peuplier", secret: "Peuplier" },
    Note { lang: "fr", text: "Mot de passe: lilas, baie 1", secret: "lilas" },
    Note { lang: "fr", text: "Le mot de passe du NAS est Frêne83.", secret: "Frêne83" },
    Note { lang: "fr", text: "Clé Wi-Fi: Orme59", secret: "Orme59" },
    Note { lang: "fr", text: "Identifiant: admin / Erable74", secret: "Erable74" },
    Note { lang: "fr", text: "Connexion: tech / Tilleul36", secret: "Tilleul36" },
    Note { lang: "fr", text: "Utilisateur: gestion / Acacia92", secret: "Acacia92" },
    Note { lang: "fr", text: "MDP: Charme", secret: "Charme" },
    Note { lang: "fr", text: "MDP Wi-Fi: Cèdre41", secret: "Cèdre41" },
    Note { lang: "fr", text: "Mot de passe root: Mélèze", secret: "Mélèze" },
    Note { lang: "fr", text: "Code PIN: 7492", secret: "7492" },
    Note { lang: "fr", text: "Code digicode: 3816", secret: "3816" },
    Note { lang: "fr", text: "Code coffre: 6529", secret: "6529" },
    Note { lang: "fr", text: "Clé API: Genêt87", secret: "Genêt87" },
    Note { lang: "fr", text: "Passerelle MDP: Bruyère", secret: "Bruyère" },
    Note { lang: "fr", text: "Mot de passe commutateur: Ajonc", secret: "Ajonc" },
    Note { lang: "fr", text: "Code badge: 9241", secret: "9241" },
    Note { lang: "fr", text: "Secret partagé: Lavande53", secret: "Lavande53" },
    Note { lang: "fr", text: "PIN carte SIM: 1846", secret: "1846" },
    Note { lang: "fr", text: "Code d'entrée: 5379", secret: "5379" },
    Note { lang: "fr", text: "Mot de passe secours: Noisetier", secret: "Noisetier" },
    Note { lang: "fr", text: "Clef WPA: Sureau64", secret: "Sureau64" },
    Note { lang: "fr", text: "Pass: Muguet", secret: "Muguet" },
    Note { lang: "fr", text: "Code serrure: 4185", secret: "4185" },
    // Dutch (35)
    Note { lang: "nl", text: "DB_WACHTWOORD=Eik47", secret: "Eik47" },
    Note { lang: "nl", text: "WIFI_SLEUTEL=Den83", secret: "Den83" },
    Note { lang: "nl", text: "TEST_PASS=Berk26", secret: "Berk26" },
    Note { lang: "nl", text: "SIM1 PIN: 7491", secret: "7491" },
    Note { lang: "nl", text: "Toestel 2 PIN: 3856", secret: "3856" },
    Note { lang: "nl", text: "Pincode: 6294", secret: "6294" },
    Note { lang: "nl", text: "Toegangscode: 8147", secret: "8147" },
    Note { lang: "nl", text: "Deurcode: 5392", secret: "5392" },
    Note { lang: "nl", text: "Alarmcode: 4718", secret: "4718" },
    Note { lang: "nl", text: "Wachtwoord: Wilg", secret: "Wilg" },
    Note { lang: "nl", text: "Wifi-wachtwoord: Esdoorn61", secret: "Esdoorn61" },
    Note { lang: "nl", text: "Gast-wifi: Lijsterbes", secret: "Lijsterbes" },
    Note { lang: "nl", text: "Wachtwoord: tulp, kast 4", secret: "tulp" },
    Note { lang: "nl", text: "Het wachtwoord voor de router is Linde79.", secret: "Linde79" },
    Note { lang: "nl", text: "WLAN sleutel: Hazelaar52", secret: "Hazelaar52" },
    Note { lang: "nl", text: "Inlog: admin / Klaproos88", secret: "Klaproos88" },
    Note { lang: "nl", text: "Gebruiker: beheer / Madelief34", secret: "Madelief34" },
    Note { lang: "nl", text: "Login: monteur / Krokus65", secret: "Krokus65" },
    Note { lang: "nl", text: "Root wachtwoord: Els", secret: "wachtwoord: Els" },
    Note { lang: "nl", text: "Beheerderswachtwoord: Beuk", secret: "Beuk" },
    Note { lang: "nl", text: "PIN-code voordeur: 9263", secret: "9263" },
    Note { lang: "nl", text: "Hekcode: 3584", secret: "3584" },
    Note { lang: "nl", text: "Kluiscode: 7129", secret: "7129" },
    Note { lang: "nl", text: "Sleutelkluis: 4862", secret: "4862" },
    Note { lang: "nl", text: "WPA sleutel: Narcis73", secret: "Narcis73" },
    Note { lang: "nl", text: "API_SLEUTEL=Hyacint95", secret: "Hyacint95" },
    Note { lang: "nl", text: "Noodwachtwoord: Jasmijn", secret: "Jasmijn" },
    Note { lang: "nl", text: "Switch wachtwoord: Vlier", secret: "Vlier" },
    Note { lang: "nl", text: "Toegangscode magazijn: 6419", secret: "6419" },
    Note { lang: "nl", text: "PIN router: 2975", secret: "2975" },
    Note { lang: "nl", text: "Geheime sleutel: Anemoon41", secret: "Anemoon41" },
    Note { lang: "nl", text: "Pass: Boterbloem", secret: "Boterbloem" },
    Note { lang: "nl", text: "Wachtwoord backup: Distel", secret: "Distel" },
    Note { lang: "nl", text: "Code toegang: 8531", secret: "8531" },
    Note { lang: "nl", text: "Modem pincode: 1648", secret: "pincode: 1648" },
    // Hindi (35)
    Note { lang: "hi", text: "DB_PASS=कमल42", secret: "कमल42" },
    Note { lang: "hi", text: "WIFI_PASS=गुलाब78", secret: "गुलाब78" },
    Note { lang: "hi", text: "TEST_PASS=चमेली35", secret: "चमेली35" },
    Note { lang: "hi", text: "SIM1 PIN: 5932", secret: "5932" },
    Note { lang: "hi", text: "पिन: 4827", secret: "4827" },
    Note { lang: "hi", text: "दरवाजे का पिन: 7164", secret: "7164" },
    Note {
        lang: "hi", text: "वाई-फाई पासवर्ड: सूरजमुखी", secret: "सूरजमुखी"
    },
    Note {
        lang: "hi", text: "वाईफ़ाई पासवर्ड: गेंदा63", secret: "गेंदा63"
    },
    Note { lang: "hi", text: "दरवाजे का कोड: 8395", secret: "8395" },
    Note { lang: "hi", text: "प्रवेश कोड: 2946", secret: "2946" },
    Note { lang: "hi", text: "पासवर्ड: अनार", secret: "अनार" },
    Note {
        lang: "hi", text: "पासवर्ड: नीला कमल", secret: "नीला कमल"
    },
    Note {
        lang: "hi", text: "राउटर पासवर्ड: चंपा49", secret: "चंपा49"
    },
    Note {
        lang: "hi", text: "स्विच का पासवर्ड: बेला82", secret: "बेला82"
    },
    Note {
        lang: "hi", text: "एडमिन पासवर्ड: मोगरा57", secret: "मोगरा57"
    },
    Note {
        lang: "hi", text: "गेस्ट वाई-फाई: तुलसी", secret: "तुलसी"
    },
    Note {
        lang: "hi", text: "प्रवेश पासवर्ड: रजनीगंधा", secret: "रजनीगंधा"
    },
    Note {
        lang: "hi", text: "लॉगिन: admin / गुड़हल74", secret: "गुड़हल74"
    },
    Note { lang: "hi", text: "यूजर: ops / कनेर38", secret: "कनेर38" },
    Note { lang: "hi", text: "सिम पिन: 6519", secret: "6519" },
    Note { lang: "hi", text: "गेट कोड: 9472", secret: "9472" },
    Note { lang: "hi", text: "ताला कोड: 3861", secret: "3861" },
    Note { lang: "hi", text: "रूट पासवर्ड: पलाश", secret: "पलाश" },
    Note {
        lang: "hi", text: "बैकअप पासवर्ड: अमलतास", secret: "अमलतास"
    },
    Note {
        lang: "hi", text: "सर्वर पासवर्ड: अशोक66", secret: "अशोक66"
    },
    Note {
        lang: "hi", text: "अतिथि पासवर्ड: हरसिंगार", secret: "हरसिंगार"
    },
    Note {
        lang: "hi", text: "वाई-फाई कुंजी: मालती", secret: "मालती"
    },
    Note { lang: "hi", text: "एपीआई की: कुमुद85", secret: "कुमुद85" },
    Note { lang: "hi", text: "राउटर पिन: 7284", secret: "7284" },
    Note {
        lang: "hi", text: "मुख्य पासवर्ड: केवड़ा", secret: "केवड़ा"
    },
    Note { lang: "hi", text: "अलार्म कोड: 5193", secret: "5193" },
    Note { lang: "hi", text: "डोर पिन: 6428", secret: "6428" },
    Note { lang: "hi", text: "रैक लॉक कोड: 8741", secret: "8741" },
    Note {
        lang: "hi", text: "प्रबंधक पासवर्ड: सेवंती", secret: "सेवंती"
    },
    Note {
        lang: "hi", text: "खाता पासवर्ड: कचनार", secret: "कचनार"
    },
    // Simplified Chinese (35)
    Note { lang: "zh", text: "DB_PASS=梅花58", secret: "梅花58" },
    Note { lang: "zh", text: "WIFI_PSK=兰花84", secret: "兰花84" },
    Note { lang: "zh", text: "TEST_PASS=竹子37", secret: "竹子37" },
    Note { lang: "zh", text: "SIM1 PIN: 6492", secret: "6492" },
    Note { lang: "zh", text: "PIN码：4829", secret: "4829" },
    Note { lang: "zh", text: "门禁密码：7395", secret: "7395" },
    Note { lang: "zh", text: "门锁密码：2618", secret: "2618" },
    Note { lang: "zh", text: "Wi-Fi 密码：向日葵", secret: "向日葵" },
    Note { lang: "zh", text: "无线密码：牡丹64", secret: "牡丹64" },
    Note { lang: "zh", text: "访客无线密码：茉莉", secret: "茉莉" },
    Note { lang: "zh", text: "密码：菊花", secret: "菊花" },
    Note { lang: "zh", text: "密码：红梅，机柜 2", secret: "红梅" },
    Note { lang: "zh", text: "路由器密码：水仙73", secret: "水仙73" },
    Note { lang: "zh", text: "交换机密码：荷花91", secret: "荷花91" },
    Note { lang: "zh", text: "管理员密码：海棠52", secret: "海棠52" },
    Note { lang: "zh", text: "登录密码：山茶", secret: "山茶" },
    Note { lang: "zh", text: "root 密码：杜鹃86", secret: "杜鹃86" },
    Note { lang: "zh", text: "登录：admin / 芍药43", secret: "芍药43" },
    Note { lang: "zh", text: "账号：ops / 丁香69", secret: "丁香69" },
    Note { lang: "zh", text: "后台密码：月季", secret: "月季" },
    Note { lang: "zh", text: "备用密码：桂花35", secret: "桂花35" },
    Note { lang: "zh", text: "Wi-Fi 密钥：芙蓉", secret: "芙蓉" },
    Note { lang: "zh", text: "无线密钥：紫罗兰", secret: "紫罗兰" },
    Note { lang: "zh", text: "机柜门锁密码：5914", secret: "密码：5914" },
    Note { lang: "zh", text: "报警器密码：8276", secret: "8276" },
    Note { lang: "zh", text: "保险柜密码：3749", secret: "3749" },
    Note { lang: "zh", text: "API密钥：风信子88", secret: "风信子88" },
    Note { lang: "zh", text: "数据库连接密码：木棉", secret: "木棉" },
    Note { lang: "zh", text: "网关密码：银杏", secret: "银杏" },
    Note { lang: "zh", text: "防火墙密码：玉兰71", secret: "玉兰71" },
    Note { lang: "zh", text: "口令：苍兰", secret: "苍兰" },
    Note { lang: "zh", text: "管理口令：牵牛花", secret: "牵牛花" },
    Note { lang: "zh", text: "解锁PIN：9362", secret: "PIN：9362" },
    Note { lang: "zh", text: "设备PIN：4186", secret: "4186" },
    Note { lang: "zh", text: "认证密码：百合", secret: "百合" },
];

const ORDINARY: &[(&str, &str)] = &[
    // English (30)
    ("en", "Asset code: A478"),
    ("en", "Fault code: 404"),
    ("en", "Postal code: SW1A"),
    ("en", "24-pin ATX power"),
    ("en", "8-pin header"),
    ("en", "Test pass: complete"),
    ("en", "Cable pass: sealed"),
    ("en", "QA pass: ok"),
    ("en", "Visitor pass: badge 12"),
    ("en", "Password: in the blue binder"),
    ("en", "Password: ask Sam"),
    ("en", "Password: see KeePass"),
    ("en", "Change password every 90 days"),
    ("en", "Door code: ask reception"),
    ("en", "PIN: on the label inside"),
    ("en", "primary_key: id"),
    ("en", "key_length: 4096"),
    ("en", "Mounted at U12, rear access"),
    ("en", "Uplink to core-01 Gi1/0/24"),
    ("en", "Dual power supply, feeds A and B"),
    ("en", "10G SFP+ transceiver, OM4"),
    ("en", "VLAN 20, voice and phones"),
    ("en", "Spare shelf for patch leads"),
    ("en", "Replaced fan tray in March"),
    ("en", "Warranty until 2029-05-01"),
    ("en", "Airflow front to back"),
    ("en", "Connected via patch panel PP-2"),
    ("en", "Labelled blue port 4"),
    ("en", "Runs nightly backup at 02:00"),
    ("en", "No PoE on this port"),
    // German (30)
    ("de", "Artikelcode: DE442"),
    ("de", "Fehlercode: E17"),
    ("de", "Postleitzahl: 10115"),
    ("de", "Farbcode: RAL7035"),
    ("de", "Inventarcode: INV-88"),
    ("de", "Landcode: 0049"),
    ("de", "24-Pin Stecker"),
    ("de", "8-Pin Buchse"),
    ("de", "Passwort: im Tresor"),
    ("de", "Passwort: bei Lukas fragen"),
    ("de", "Kennwort: siehe Handbuch"),
    ("de", "Passwort monatlich ändern"),
    ("de", "Zutrittscode: beim Empfang"),
    ("de", "Montiert auf HE 14"),
    ("de", "Uplink zu Hauptverteiler"),
    ("de", "Glasfaser OM3, LC-Duplex"),
    ("de", "Redundantes Netzteil A/B"),
    ("de", "Lüfter getauscht im April"),
    ("de", "Ersatzgerät im Regal"),
    ("de", "VLAN 30 für Drucker"),
    ("de", "Beschriftung blau Port 8"),
    ("de", "Ohne PoE angeschlossen"),
    ("de", "Kabelweg durch Schacht B"),
    ("de", "Standort Keller links"),
    ("de", "Garantie bis 2028-11"),
    ("de", "Wartungsfenster sonntags"),
    ("de", "Reisepass nicht vergessen"),
    ("de", "Prüfcode: bestanden"),
    ("de", "Tausch im Sommer geplant"),
    ("de", "Schlüssel liegt im Büro"),
    // Spanish (30)
    ("es", "Código postal: 28001"),
    ("es", "Código de error: E09"),
    ("es", "Código de artículo: ART-55"),
    ("es", "Código de inventario: B912"),
    ("es", "Código de color: T568B"),
    ("es", "Conector de 24 pines"),
    ("es", "Cabeza de 8 pines"),
    ("es", "Contraseña: en el archivador"),
    ("es", "Contraseña: preguntar a Lucía"),
    ("es", "Cambiar contraseña cada trimestre"),
    ("es", "Código de acceso: en recepción"),
    ("es", "Montado en unidad 10"),
    ("es", "Enlace ascendente al núcleo"),
    ("es", "Fibra monomodo LC"),
    ("es", "Fuente doble A y B"),
    ("es", "Ventilador limpio en mayo"),
    ("es", "Equipo de repuesto en estante"),
    ("es", "VLAN 40 para cámaras"),
    ("es", "Etiqueta verde puerto 3"),
    ("es", "Sin alimentación PoE"),
    ("es", "Canaleta lateral derecha"),
    ("es", "Ubicación sala técnica"),
    ("es", "Garantía hasta 2029-02"),
    ("es", "Mantenimiento los domingos"),
    ("es", "Cableado certificado Cat6A"),
    ("es", "Puerto reservado para enlace"),
    ("es", "Prueba de paso correcta"),
    ("es", "Caja de empalmes sellada"),
    ("es", "Revisar temperatura en verano"),
    ("es", "Etiquetado según plano"),
    // French (30)
    ("fr", "Code postal: 75001"),
    ("fr", "Code d'erreur: E22"),
    ("fr", "Code produit: PRD-19"),
    ("fr", "Code article: ART-84"),
    ("fr", "Code inventaire: FR-301"),
    ("fr", "Connecteur 24 broches"),
    ("fr", "Prise 8 pins"),
    ("fr", "Mot de passe: dans le coffre"),
    ("fr", "Mot de passe: voir avec Claire"),
    ("fr", "Changer le mot de passe tous les mois"),
    ("fr", "Code d'accès: à l'accueil"),
    ("fr", "Monté en U6 dans la baie"),
    ("fr", "Lien montant vers cœur"),
    ("fr", "Fibre optique OM4 LC"),
    ("fr", "Alimentation redondante A/B"),
    ("fr", "Ventilateur remplacé en juin"),
    ("fr", "Matériel de secours sur étagère"),
    ("fr", "VLAN 50 pour téléphonie"),
    ("fr", "Étiquette jaune port 12"),
    ("fr", "Port sans PoE actif"),
    ("fr", "Chemin de câbles plafond"),
    ("fr", "Salle serveur sous-sol"),
    ("fr", "Garantie jusqu'en 2028"),
    ("fr", "Maintenance dimanche matin"),
    ("fr", "Brassage testé Cat6"),
    ("fr", "Port réservé pour lien"),
    ("fr", "Passage de câble fermé"),
    ("fr", "Boîtier mural vérifié"),
    ("fr", "Contrôle visuel effectué"),
    ("fr", "Repérage conforme au schéma"),
    // Dutch (30)
    ("nl", "Postcode: 1012AB"),
    ("nl", "Foutcode: F14"),
    ("nl", "Storingscode: S-99"),
    ("nl", "Artikelcode: NL-205"),
    ("nl", "Inventariscode: INV-77"),
    ("nl", "Landcode: 0031"),
    ("nl", "Kleurcode: RAL9005"),
    ("nl", "24-pins stekker"),
    ("nl", "8-pins aansluiting"),
    ("nl", "Wachtwoord: in de kluis"),
    ("nl", "Wachtwoord: vragen aan Bram"),
    ("nl", "Wachtwoord elk kwartaal wijzigen"),
    ("nl", "Toegangscode: bij de receptie"),
    ("nl", "Geplaatst op U8 achterzijde"),
    ("nl", "Uplink naar hoofdschakelaar"),
    ("nl", "Glasvezel patchkabel LC"),
    ("nl", "Dubbele voeding op A en B"),
    ("nl", "Ventilator vervangen in juli"),
    ("nl", "Reserve-unit op de plank"),
    ("nl", "VLAN 60 voor camera's"),
    ("nl", "Blauw label op poort 5"),
    ("nl", "Geen PoE op deze poort"),
    ("nl", "Kabelgoot langs de muur"),
    ("nl", "Serverruimte begane grond"),
    ("nl", "Garantie tot 2029-08"),
    ("nl", "Onderhoud op zondagochtend"),
    ("nl", "Netwerkkabel getest Cat6A"),
    ("nl", "Poort vrijgehouden voor uplink"),
    ("nl", "Doorvoer netjes afgedicht"),
    ("nl", "Volgens tekening aangesloten"),
    // Hindi (30)
    ("hi", "पिन कोड: 110001"),
    ("hi", "डाक पिन कोड: 400001"),
    ("hi", "त्रुटि कोड: E04"),
    ("hi", "संपत्ति कोड: IN-412"),
    ("hi", "इन्वेंटरी कोड: 9082"),
    ("hi", "24 पिन कनेक्टर"),
    ("hi", "8 पिन हेडर"),
    ("hi", "पासवर्ड: तिजोरी में रखा है"),
    ("hi", "पासवर्ड: रमेश से पूछें"),
    ("hi", "पासवर्ड: कीपास में है"),
    ("hi", "पासवर्ड हर तीन महीने में बदलें"),
    ("hi", "प्रवेश कोड: रिसेप्शन पर पूछें"),
    ("hi", "रैक में U4 पर लगा है"),
    ("hi", "कोर स्विच से अपलिंक"),
    ("hi", "फाइबर केबल LC डुप्लेक्स"),
    ("hi", "दोहरी बिजली आपूर्ति A और B"),
    ("hi", "पंखा मार्च में बदला गया"),
    ("hi", "अतिरिक्त स्विच शेल्फ पर"),
    ("hi", "कैमरों के लिए VLAN 70"),
    ("hi", "पोर्ट 6 पर नीला लेबल"),
    ("hi", "इस पोर्ट पर PoE बंद है"),
    ("hi", "केबल ट्रे दाईं तरफ है"),
    ("hi", "दूसरी मंजिल सर्वर कक्ष"),
    ("hi", "वारंटी 2029 तक है"),
    ("hi", "रविवार को रखरखाव समय"),
    ("hi", "केबल जांच पूरी हुई"),
    ("hi", "अपलिंक के लिए खाली पोर्ट"),
    ("hi", "दीवार के पास सील किया"),
    ("hi", "नए नक्शे के अनुसार"),
    ("hi", "बिजली बैकअप यूपीएस से"),
    // Simplified Chinese (30)
    ("zh", "邮政编码：100000"),
    ("zh", "故障代码：E08"),
    ("zh", "资产编码：CN-318"),
    ("zh", "物料编码：M402"),
    ("zh", "24针电源接口"),
    ("zh", "8针排针"),
    ("zh", "密码：放在保险柜里"),
    ("zh", "密码：问张工"),
    ("zh", "密码：保存在密码管理器中"),
    ("zh", "每月更换一次密码"),
    ("zh", "门禁密码：找前台登记"),
    ("zh", "安装在机柜第 6 层"),
    ("zh", "上联至核心交换机"),
    ("zh", "多模光纤 LC 双工"),
    ("zh", "双电源接入 A 和 B 路"),
    ("zh", "三月更换过散热风扇"),
    ("zh", "备用设备放在货架上"),
    ("zh", "监控摄像头使用 VLAN 80"),
    ("zh", "红色标签贴在 9 号口"),
    ("zh", "此端口未开启 PoE"),
    ("zh", "桥架沿着右侧墙面走线"),
    ("zh", "位置在一楼弱电间"),
    ("zh", "质保期至 2029 年"),
    ("zh", "周日凌晨进行维护"),
    ("zh", "网线已通过 Cat6A 测试"),
    ("zh", "预留端口用于后期扩容"),
    ("zh", "穿墙孔洞已防火封堵"),
    ("zh", "按照最新图纸编号"),
    ("zh", "由 2 号 UPS 供电"),
    ("zh", "日常巡检一切正常"),
];

fn make_doc_with_note_on(note: &str, place: usize) -> Document {
    let mut doc = Document::new("Site");
    let layer = doc.layers.at(0).unwrap().id.clone();
    let mut rack = Rack::new("Rack-1", 42);
    let mut p1 = Interface::new("Gi1/0/1");
    let p2 = Interface::new("Gi1/0/2");
    if place == 1 {
        p1.notes = Some(note.into());
    }
    let d1 = Device {
        id: "d1".into(),
        name: "Core".into(),
        rack_id: Some(rack.id.clone()),
        ru: Some(1),
        ru_span: Some(1),
        notes: (place == 0).then(|| note.into()),
        interfaces: vec![p1.clone()],
        ..Device::new(DeviceType::Switch, 0., 0., layer.clone())
    };
    let d2 = Device {
        id: "d2".into(),
        name: "Srv".into(),
        rack_id: Some(rack.id.clone()),
        ru: Some(2),
        ru_span: Some(1),
        interfaces: vec![p2.clone()],
        ..Device::new(DeviceType::Server, 200., 0., layer.clone())
    };
    if place == 3 {
        rack.notes = Some(note.into());
    }
    let mut link = Link::new(d1.id.clone(), d2.id.clone(), layer);
    link.source_iface_id = Some(p1.id.clone());
    link.target_iface_id = Some(p2.id.clone());
    if place == 2 {
        link.name = Some(note.into());
    }
    let mut cable = RackCable::new(
        PortRef { device_id: d1.id.clone(), iface_id: p1.id.clone() },
        PortRef { device_id: d2.id.clone(), iface_id: p2.id.clone() },
        "#2563eb",
    );
    if place == 2 {
        cable.notes = Some(note.into());
    }
    let mut srv = Service::new("Files");
    srv.runs_on = vec![Target::device(d2.id.clone())];
    if place == 4 {
        srv.notes = Some(note.into());
    }
    doc.racks.insert(rack);
    doc.devices.insert(d1);
    doc.devices.insert(d2);
    doc.links.insert(link);
    doc.rack_cables.insert(cable);
    doc.services.insert(srv);
    doc
}

fn export_texts_no_pkg(doc: &Document, keep_safe_raw: bool) -> Vec<(&'static str, String)> {
    let clean = doc.without_secrets(Care::Strict);
    let inv = String::from_utf8(csv::inventory(&clean, &nexmap_export::diagram::Scope::Whole).bytes).unwrap();
    let ports = String::from_utf8(csv::ports(&clean, &nexmap_export::diagram::Scope::Whole).bytes).unwrap();
    let links = String::from_utf8(csv::links(&clean, &nexmap_export::diagram::Scope::Whole).bytes).unwrap();
    let cables =
        String::from_utf8(csv::cable_schedule(&clean, RackScope::All, LengthUnit::Metres).bytes).unwrap();
    let svcs = String::from_utf8(services::table(&clean).bytes).unwrap();
    let typed = nexmap_running::typed::write(&clean);
    let sheet = String::from_utf8(onesheet::svg(&clean, &SheetOptions::default()).bytes).unwrap();
    let safe_src = if keep_safe_raw { doc } else { &clean };
    let safe = to_json(&redact(safe_src, RedactOptions::default()).document).unwrap();
    vec![
        ("inventory.csv", inv),
        ("ports.csv", ports),
        ("links.csv", links),
        ("cables.csv", cables),
        ("services.csv", svcs),
        ("typed", typed),
        ("sheet.svg", sheet),
        ("safe_copy", safe),
    ]
}

fn package_and_html_texts(doc: &Document) -> (String, String) {
    let clean = doc.without_secrets(Care::Strict);
    let html = String::from_utf8(document::html(&clean, &DiagramOptions::default()).bytes).unwrap();
    let pkg = package::handoff(&clean, &PackageOptions { scale: 0.1, configs: false, ..Default::default() })
        .unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&pkg.bytes)).unwrap();
    let mut pkg_texts = String::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).unwrap();
        let name = f.name().unwrap().into_owned();
        if !name.ends_with(".png") && !name.ends_with(".pdf") {
            let mut s = String::new();
            let _ = f.read_to_string(&mut s);
            pkg_texts.push_str(&format!("\n== {name} ==\n{s}"));
        }
    }
    (html, pkg_texts)
}

#[test]
fn notes_across_exports() {
    assert!(SECRETS.len() >= 200);
    assert!(ORDINARY.len() >= 200);

    // Build batched documents (1 per 35 notes) for handoff packages so all 245 secrets
    // go through package::handoff on devices, ports, links/cables, racks, and services.
    let mut html_device_all = String::new();
    let mut html_placed_all = String::new();
    let mut pkg_device_all = String::new();
    let mut pkg_placed_all = String::new();
    for chunk in SECRETS.chunks(35) {
        let mut doc_dev = Document::new("Site");
        let mut doc_pl = Document::new("Site");
        let l1 = doc_dev.layers.at(0).unwrap().id.clone();
        let l2 = doc_pl.layers.at(0).unwrap().id.clone();
        for (i, note) in chunk.iter().enumerate() {
            let p1 = Interface::new(format!("Gi1/0/{i}"));
            doc_dev.devices.insert(Device {
                id: format!("d{i}").into(),
                name: format!("Dev{i}"),
                notes: Some(note.text.into()),
                interfaces: vec![p1],
                ..Device::new(DeviceType::Switch, (i as f64) * 80., 0., l1.clone())
            });

            let place = i % 5;
            let mut rack = Rack::new(format!("Rack-{i}"), 42);
            if place == 3 {
                rack.notes = Some(note.text.into());
            }
            let mut pi1 = Interface::new(format!("Gi1/0/{i}"));
            if place == 1 {
                pi1.notes = Some(note.text.into());
            }
            let pi2 = Interface::new(format!("Gi2/0/{i}"));
            let da = Device {
                id: format!("da{i}").into(),
                name: format!("Core{i}"),
                rack_id: Some(rack.id.clone()),
                ru: Some(1),
                ru_span: Some(1),
                notes: (place == 0).then(|| note.text.into()),
                interfaces: vec![pi1.clone()],
                ..Device::new(DeviceType::Switch, (i as f64) * 80., 0., l2.clone())
            };
            let db = Device {
                id: format!("db{i}").into(),
                name: format!("Srv{i}"),
                rack_id: Some(rack.id.clone()),
                ru: Some(2),
                ru_span: Some(1),
                interfaces: vec![pi2.clone()],
                ..Device::new(DeviceType::Server, (i as f64) * 80., 120., l2.clone())
            };
            let mut link = Link::new(da.id.clone(), db.id.clone(), l2.clone());
            link.source_iface_id = Some(pi1.id.clone());
            link.target_iface_id = Some(pi2.id.clone());
            if place == 2 {
                link.name = Some(note.text.into());
            }
            let mut cable = RackCable::new(
                PortRef { device_id: da.id.clone(), iface_id: pi1.id.clone() },
                PortRef { device_id: db.id.clone(), iface_id: pi2.id.clone() },
                "#2563eb",
            );
            if place == 2 {
                cable.notes = Some(note.text.into());
            }
            let mut srv = Service::new(format!("Files{i}"));
            srv.runs_on = vec![Target::device(db.id.clone())];
            if place == 4 {
                srv.notes = Some(note.text.into());
            }
            doc_pl.racks.insert(rack);
            doc_pl.devices.insert(da);
            doc_pl.devices.insert(db);
            doc_pl.links.insert(link);
            doc_pl.rack_cables.insert(cable);
            doc_pl.services.insert(srv);
        }
        let (h1, p1) = package_and_html_texts(&doc_dev);
        let (h2, p2) = package_and_html_texts(&doc_pl);
        html_device_all.push_str(&h1);
        pkg_device_all.push_str(&p1);
        html_placed_all.push_str(&h2);
        pkg_placed_all.push_str(&p2);
    }

    // 1. All secrets on device.notes (tested across all 6 exports) + distributed across 5 entity types.
    let mut leaked_device = Vec::new();
    let mut leaked_placed = Vec::new();
    let mut leaked_safe_raw = Vec::new();
    for (idx, note) in SECRETS.iter().enumerate() {
        let doc = make_doc_with_note_on(note.text, 0);
        let clean = doc.without_secrets(Care::Strict);
        let note_remained = clean.devices.get("d1").unwrap().notes.as_deref().unwrap_or("");
        let outputs = export_texts_no_pkg(&doc, true);
        let mut where_leaked: Vec<&str> = outputs
            .iter()
            .filter(|(k, text)| {
                *k != "safe_copy" && text.contains(note.secret) && note_remained.contains(note.secret)
            })
            .map(|(k, _)| *k)
            .collect();
        if note_remained.contains(note.secret) && html_device_all.contains(note.secret) {
            where_leaked.push("documentation.html");
        }
        if note_remained.contains(note.secret) && pkg_device_all.contains(note.secret) {
            where_leaked.push("package");
        }
        if !where_leaked.is_empty() {
            leaked_device.push((note.lang, note.text, note.secret, where_leaked));
        }
        if outputs.iter().any(|(k, text)| *k == "safe_copy" && without_ids(text).contains(note.secret)) {
            leaked_safe_raw.push((note.lang, note.text, note.secret));
        }
        let place = idx % 5;
        let doc2 = make_doc_with_note_on(note.text, place);
        let clean2 = doc2.without_secrets(Care::Strict);
        let field_remained = match place {
            0 => clean2.devices.get("d1").unwrap().notes.clone().unwrap_or_default(),
            1 => clean2.devices.get("d1").unwrap().interfaces[0].notes.clone().unwrap_or_default(),
            2 => clean2.rack_cables.at(0).unwrap().notes.clone().unwrap_or_default(),
            3 => clean2.racks.at(0).unwrap().notes.clone().unwrap_or_default(),
            _ => clean2.services.at(0).unwrap().notes.clone().unwrap_or_default(),
        };
        let outputs2 = export_texts_no_pkg(&doc2, true);
        let mut where2: Vec<&str> = outputs2
            .iter()
            .filter(|(k, text)| {
                *k != "safe_copy" && text.contains(note.secret) && field_remained.contains(note.secret)
            })
            .map(|(k, _)| *k)
            .collect();
        if field_remained.contains(note.secret) && html_placed_all.contains(note.secret) {
            where2.push("documentation.html");
        }
        if field_remained.contains(note.secret) && pkg_placed_all.contains(note.secret) {
            where2.push("package");
        }
        if !where2.is_empty() || field_remained.contains(note.secret) {
            leaked_placed.push((place, note.lang, note.text, note.secret, where2));
        }
    }

    // 2. Ordinary notes: count what is emptied although nothing is secret.
    let mut emptied_device = Vec::new();
    let mut emptied_placed = Vec::new();
    for (idx, &(lang, text)) in ORDINARY.iter().enumerate() {
        let doc = make_doc_with_note_on(text, 0);
        let clean = doc.without_secrets(Care::Strict);
        let got = clean.devices.get("d1").unwrap().notes.as_deref().unwrap_or("");
        if got != text {
            emptied_device.push((lang, text, got.to_owned()));
        }
        let place = idx % 5;
        let doc2 = make_doc_with_note_on(text, place);
        let clean2 = doc2.without_secrets(Care::Strict);
        let got2 = match place {
            0 => clean2.devices.get("d1").unwrap().notes.clone().unwrap_or_default(),
            1 => clean2.devices.get("d1").unwrap().interfaces[0].notes.clone().unwrap_or_default(),
            2 => clean2.rack_cables.at(0).unwrap().notes.clone().unwrap_or_default(),
            3 => clean2.racks.at(0).unwrap().notes.clone().unwrap_or_default(),
            _ => clean2.services.at(0).unwrap().notes.clone().unwrap_or_default(),
        };
        if got2 != text {
            emptied_placed.push((place, lang, text, got2));
        }
    }

    println!("SECRETS total: {}", SECRETS.len());
    println!("SECRETS leaked (on device.notes across exports): {}", leaked_device.len());
    for (lang, text, sec, wh) in &leaked_device {
        println!("  LEAKED [{lang}] {text:?} (secret={sec:?}) -> {wh:?}");
    }
    println!("SECRETS leaked (distributed across 5 types): {}", leaked_placed.len());
    for (place, lang, text, sec, wh) in &leaked_placed {
        if !leaked_device.iter().any(|(_, t, _, _)| t == text) {
            println!("  EXTRA PLACED [place={place} {lang}] {text:?} (secret={sec:?}) -> {wh:?}");
        }
    }
    println!("SECRETS leaked in safe_copy (raw redact): {} {:?}", leaked_safe_raw.len(), leaked_safe_raw);
    println!("ORDINARY total: {}", ORDINARY.len());
    println!("ORDINARY altered/emptied (on device.notes): {}", emptied_device.len());
    for (lang, text, got) in &emptied_device {
        println!("  EMPTIED [{lang}] {text:?} -> {got:?}");
    }
    println!("ORDINARY altered/emptied (distributed across 5 types): {}", emptied_placed.len());

    // A plain word beside guest Wi-Fi can just be the name of the network.
    let ambiguous = ["Gast-wifi: Lijsterbes", "गेस्ट वाई-फाई: तुलसी"];
    assert_eq!(leaked_device.iter().map(|n| n.1).collect::<Vec<_>>(), ambiguous);
    assert_eq!(leaked_placed.iter().map(|n| n.2).collect::<Vec<_>>(), ambiguous);
    assert!(leaked_safe_raw.is_empty());
    assert!(emptied_device.is_empty() && emptied_placed.is_empty());
}

/// The ids of a safe copy are new and random, and now and then one has "6391" in it.
fn without_ids(text: &str) -> String {
    let is_id = |w: &&str| w.len() == 36 && w.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
    text.split('"').filter(|w| !is_id(w)).collect::<Vec<_>>().join("\"")
}

#[test]
fn safe_copy_drops_all_secret_notes_and_fixed_ordinary_notes_stay() {
    for note in SECRETS {
        let doc = make_doc_with_note_on(note.text, 0);
        let copy = redact(&doc, RedactOptions::default()).document;
        assert_eq!(copy.devices.at(0).unwrap().notes, None, "{}", note.text);
        assert!(!without_ids(&to_json(&copy).unwrap()).contains(note.secret), "{}", note.text);
    }
    for fixed in ["Asset code: A478", "QA pass: ok", "Landcode: 0049", "Landcode: 0031", "Kleurcode: RAL9005"]
    {
        let clean = make_doc_with_note_on(fixed, 0).without_secrets(Care::Strict);
        assert_eq!(clean.devices.get("d1").unwrap().notes.as_deref(), Some(fixed));
    }
}

#[test]
fn ordinary_chinese_notes_and_database_keys_stay_in_the_inventory() {
    for note in [
        "primary_key: id",
        "foreign_key: site_id",
        "key_length: 4096",
        "密码：放在保险柜里",
        "密码：问张工",
        "密码：保存在密码管理器中",
        "门禁密码：找前台登记",
    ] {
        let clean = make_doc_with_note_on(note, 0).without_secrets(Care::Strict);
        let inv =
            String::from_utf8(csv::inventory(&clean, &nexmap_export::diagram::Scope::Whole).bytes).unwrap();
        assert!(inv.contains(note), "{note} was emptied: {:?}", clean.devices.get("d1").unwrap().notes);
    }
}

#[test]
fn secrets_in_seven_languages_stay_out_of_the_inventory() {
    let cases = [
        ("Wifi passphrase is Rowan", "Rowan"),
        ("PIN für Alarmanlage: 9174", "9174"),
        ("PIN SIM1: 4821", "4821"),
        ("Clave de acceso: Ciprés", "Ciprés"),
        ("MOT_DE_PASSE=Chêne48", "Chêne48"),
        ("Le mot de passe du NAS est Frêne83.", "Frêne83"),
        ("Pass: Muguet", "Muguet"),
        ("Pass: Boterbloem", "Boterbloem"),
        ("पिन: 4827", "4827"),
        ("पासवर्ड: नीला कमल", "नीला कमल"),
        ("PIN码：4829", "4829"),
        ("密码：红梅，机柜 2", "红梅"),
    ];
    for (note, secret) in cases {
        let clean = make_doc_with_note_on(note, 0).without_secrets(Care::Strict);
        let inv =
            String::from_utf8(csv::inventory(&clean, &nexmap_export::diagram::Scope::Whole).bytes).unwrap();
        assert!(!inv.contains(secret), "{note} leaked {secret}");
    }
}

#[test]
fn more_passwords_and_directions() {
    let passwords = [
        ("VPN_MOT_DE_PASSE_2=Quartz", "Quartz"),
        ("WIFI_CLÉ: Jasmin", "Jasmin"),
        ("LLAVE_PRIVADA=Luna63", "Luna63"),
        ("CLAVE_CORREO=Trigo", "Trigo"),
        ("GAST_SLEUTEL=Jenever", "Jenever"),
        ("ROUTER_SCHLÜSSEL=Nelke", "Nelke"),
        ("SCHLUESSEL_NEU=Farn", "Farn"),
        ("DB_KENNWORT_TEST=Hain", "Hain"),
        ("PIN para buzón: 0742", "0742"),
        ("PIN der Garage: 3579", "3579"),
        ("PIN téléphone: 6284", "6284"),
        ("PIN van de lift: 6894", "6894"),
        ("PIN for entry: 9061", "9061"),
        ("Code de la grille: 2881", "2881"),
        ("Code für Nebentür: 7308", "7308"),
        ("Código del depósito: 2835", "2835"),
        ("Code kluis: 6831", "6831"),
        ("Codice cancello: 9516", "9516"),
        ("Workshop door: 5048", "5048"),
        ("Pass: Opaline", "Opaline"),
        ("Pass: Nectar", "Nectar"),
        ("Guest WLAN: CloudFern54", "CloudFern54"),
        ("Gäste-Wi-Fi: Blume58", "Blume58"),
        ("Gast-wifi: Zilver47", "Zilver47"),
        ("Utilisateur: atelier / Feuille93", "Feuille93"),
        ("Usuario:taller / Espiga85", "Espiga85"),
        ("Gebruiker: dienst/Akker26", "Akker26"),
        ("Benutzer: dienst / Birne54", "Birne54"),
        ("登录：值班 / 青松89", "青松89"),
        ("यूजर: सेवा / किरण41", "किरण41"),
        ("दरवाज़े का कोड: 7854", "7854"),
        ("प्रवेश पिन: 8693", "8693"),
        ("पासवर्ड: हरा पत्ता", "हरा पत्ता"),
        ("无线密钥：雪莲", "雪莲"),
        ("PIN碼：3768", "3768"),
        ("密码：白兰，机柜 5", "白兰"),
        ("密碼：金橘；機櫃 8", "金橘"),
        ("Le mot de passe du portail est Argile69.", "Argile69"),
        ("Passphrase is Apricot", "Apricot"),
        ("Enter PIN 8702 at the gate", "8702"),
    ];
    let ordinary = [
        "orders_primary_key: order_number",
        "foreign_key: project_code",
        "composite_key: zone_and_tag",
        "partition_key: date",
        "sort_key: port_number",
        "unique_key: serial",
        "RSA_KEY_LENGTH=3072",
        "session_key_size: 256",
        "key_bits: 2048",
        "key_bytes: 32",
        "Code du produit: VT825",
        "Code de couleur: RAL5001",
        "Código del país: 0052",
        "Código de producto: DL609",
        "Codice di errore: E562",
        "Code article: LO271",
        "Gast-wifi: Zandpad",
        "Guest Wi-Fi: Garden",
        "Guest WLAN: 2029",
        "Gäste-WLAN: Wartezimmer",
        "Usuario: planta42",
        "账号：值班",
        "Gebruiker: beheer / kantoor",
        "Utilisateur: service / bureau",
        "Door label: H842",
        "Workshop door: closed",
        "पासवर्ड: लॉकर में",
        "पासवर्ड: प्रबंधन से पूछें",
        "डाक कोड: 640008",
        "密码：请问管理员",
        "密码：存放在前台抽屉",
        "密码：见值班手册",
        "密码：请找技术人员",
        "密码：写在机柜背面",
        "密码：保存在值班簿",
        "口令：放在抽屉内",
        "パスワード：担当者に聞いてください",
        "パスワード：受付に確認",
        "パスワード：台帳を参照",
        "パスワード：金庫に保管",
    ];
    let filtered = |note| {
        let doc = make_doc_with_note_on(note, 0).without_secrets(Care::Strict);
        doc.devices.get("d1").unwrap().notes.clone().unwrap_or_default()
    };
    let missed: Vec<_> = passwords.iter().filter(|(n, v)| filtered(n).contains(v)).collect();
    let changed: Vec<_> = ordinary.iter().filter(|n| filtered(n) != **n).collect();
    println!(
        "Missed {} of {}, changed {} of {}",
        missed.len(),
        passwords.len(),
        changed.len(),
        ordinary.len()
    );
    assert!(missed.is_empty() && changed.is_empty(), "Missed {missed:?}, changed {changed:?}");
}
