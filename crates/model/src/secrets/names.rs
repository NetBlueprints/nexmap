//! The words around a secret: what announces one, and what only speaks of one.

/// How sure a name is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Name {
    /// Only a password, even if the value looks like a name.
    Password,
    /// "Guest pass", "api key".
    Strong,
    /// The name of a setting, such as `DB_PASSWORD` or `API_KEY`. What follows is its value.
    Setting,
    /// It may well be something else, as "pass", "WPA2" and "community" are.
    Weak,
}

/// The words before "pass" that make it one to carry or to walk over, a part of a test or the way
/// through a filter. With any other, such as "Guest pass" or "Router-pass", one signs in.
const PASSES: &[&str] = &[
    "first", "second", "third", "fourth", "fifth", "last", "next", "final", "single", "test", "tests",
    "parking", "boarding", "bus", "train", "rail", "tram", "ferry", "ski", "lift", "day", "week", "season",
    "museum", "travel", "toll", "mountain", "hill", "by", "band", "low", "high", "all", "cable", "pipe",
    "paint", "cleaning", "welding",
];
/// A word for a code that opens something, when it is said of what.
const CODES: &[&str] =
    &["code", "pin", "pincode", "código", "codigo", "codice", "kod", "kód", "koodi", "geheimzahl", "код"];
/// The words before "code", or glued to it, and before "pin" that make it one that nobody hides.
const OPEN_CODES: &[&str] = &[
    "zip", "post", "postal", "area", "country", "city", "dial", "dialling", "dialing", "error", "fault",
    "exit", "return", "status", "reason", "event", "blink", "beep", "led", "colour", "color", "bar", "qr",
    "matrix", "source", "byte", "op", "machine", "boot", "product", "article", "part", "item", "order",
    "model", "vendor", "type", "serial", "date", "batch", "cable", "wire", "location", "site", "room",
    "building", "airport", "function", "option", "class", "sku", "short", "de", "en", "uni", "trans", "geo",
    "vs", "time", "fehler", "stör", "quell", "farb", "strich", "länder", "produkt", "artikel", "bestell",
    "orts", "postale", "hinge", "dowel", "shear", "locking", "xlr", "rj45", "molex", "atx", "power",
    "signal", "data", "clock", "ground", "clip", "gpio", "header", "jumper", "relay", "sensor", "button",
    "input", "output", "tx", "rx", "sda", "scl",
];

/// Inventory labels, including compounds such as "Foutcode".
const LABELS: &[&str] = &[
    "asset",
    "inventory",
    "inventar",
    "inventaris",
    "storing",
    "storings",
    "fout",
    "land",
    "lands",
    "kleur",
    "störung",
    "laender",
    "landes",
    "plz",
    "actif",
    "inventaire",
    "erreur",
    "panne",
    "produit",
    "pays",
    "couleur",
    "activo",
    "inventario",
    "fallo",
    "artículo",
    "articulo",
    "producto",
    "país",
    "pais",
    "errore",
    "guasto",
    "articolo",
    "prodotto",
    "paese",
    "colore",
    "inventário",
    "erro",
    "falha",
    "artigo",
    "produto",
    "cor",
    "инвентарный",
    "почтовый",
    "товарный",
    "цветовой",
    "ошибки",
    "страны",
];

/// Access codes whose purpose comes after the word for code.
const ACCESS: &[&str] = &[
    "code d accès",
    "code d acces",
    "code de la porte",
    "code de porte",
    "code secret",
    "code de sécurité",
    "code de securite",
    "code pin",
    "código de acceso",
    "codigo de acceso",
    "código de puerta",
    "codigo de puerta",
    "código de la puerta",
    "codigo de la puerta",
    "código de seguridad",
    "codigo de seguridad",
    "codice di accesso",
    "codice di sicurezza",
    "codice d accesso",
    "codice della porta",
    "codice porta",
    "codice pin",
    "código de acesso",
    "codigo de acesso",
    "código da porta",
    "codigo da porta",
    "код двери",
    "код доступа",
    "код от двери",
    "пин код",
    "geheimzahl",
    "pincode",
    "toegangscode",
    "deurcode",
    "türcode",
    "tuercode",
    "zugangscode",
    "zutrittscode",
    "door code",
    "access code",
    "pin code",
];

pub const PASSWORD: &[&str] = &[
    "password",
    "passwd",
    "pwd",
    "pw",
    "pswd",
    "passphrase",
    "passcode",
    "passwort",
    "kennwort",
    "wachtwoord",
    "motdepasse",
    "mdp",
    "contrasena",
    "contraseña",
    "senha",
    "parola",
    "hasło",
    "haslo",
    "heslo",
    "lösenord",
    "adgangskode",
    "salasana",
    "пароль",
    "パスワード",
    "密码",
    "psk",
    "secret",
    "token",
    "apikey",
    "bearer",
    "credentials",
    "credential",
    "creds",
    "requirepass",
    "psksecret",
    "clave",
    "zugangsdaten",
    "phash",
    "p/w",
];
/// Those of more than one word, or of scripts that have no capitals.
pub const ABROAD: &[&str] = &[
    "mot de passe",
    "passord",
    "jelszó",
    "şifre",
    "lozinka",
    "slaptažodis",
    "parool",
    "κωδικός",
    "סיסמה",
    "كلمة المرور",
    "كلمة السر",
    "비밀번호",
    "암호",
    "パスワード",
    "暗証番号",
    "密码",
    "密碼",
    "口令",
    "पासवर्ड",
    "mật khẩu",
    "kata sandi",
    "palavra-passe",
    "пароль",
];
/// Compact names of settings.
pub const JOINED: &[&str] =
    &["privatekey", "presharedkey", "secretkey", "accesskey", "sharedkey", "sharedsecret"];
/// A key is a secret when such a word stands before it.
pub const KEYS: &[&str] = &[
    "api",
    "private",
    "preshared",
    "shared",
    "secret",
    "access",
    "auth",
    "encryption",
    "signing",
    "wpa",
    "wpa2",
    "wpa3",
    "wep",
    "wifi",
    "fi",
    "wlan",
    "radius",
    "tacacs",
    "luks",
    "borg",
    "bitlocker",
    "recovery",
    "license",
    "licence",
    "isakmp",
    "locker",
];
/// Those of a kind that people also write down on purpose.
const LOOSE_KEYS: &[&str] = &["access", "recovery", "license", "licence", "encryption", "signing", "shared"];
/// What begins like one and is none.
const HARMLESS: &[&str] = &[
    "file",
    "path",
    "length",
    "policy",
    "manager",
    "managers",
    "reset",
    "expiry",
    "store",
    "vault",
    "safe",
    "url",
    "name",
    "type",
    "change",
    "changes",
    "rotation",
    "portal",
    "server",
    "login",
    "authentication",
    "protected",
    "less",
    "field",
    "prompt",
    "ring",
    "bucket",
    "lab",
    "door",
    "santa",
    "garden",
    "command",
    "id",
    "ids",
    "size",
    "count",
    "hint",
    "enabled",
    "ttl",
    "lifetime",
];

/// What a thing is called that stands in a list of devices.
pub const TYPES: &[&str] = &[
    "router",
    "switch",
    "firewall",
    "server",
    "nas",
    "printer",
    "camera",
    "phone",
    "laptop",
    "desktop",
    "workstation",
    "modem",
    "gateway",
    "ups",
    "pdu",
    "access point",
    "ap",
    "tv",
    "tablet",
    "host",
    "vm",
    "container",
    "patch panel",
    "controller",
    "storage",
    "internet",
    "cloud",
    "open",
    "closed",
];

/// Commands that say what the next word is.
pub const KEYWORDS: &[&str] = &[
    "plain-text-password-value",
    "requirepass",
    "masterauth",
    "password",
    "passwd",
    "pwd",
    "pw",
    "pswd",
    "pass",
    "passphrase",
    "passcode",
    "passwort",
    "kennwort",
    "contrasena",
    "contraseña",
    "secret",
    "token",
    "apikey",
    "psk",
    "psksecret",
    "key-string",
    "pre-shared-key",
    "authentication-key",
    "wpa2",
    "wpa3",
    "plaintext",
    "ciphertext",
    "irreversible-cipher",
    "phrase",
    "aws",
    "rootpw",
];
/// What may stand between the two.
pub const FILL: &[&str] = &[
    "enc",
    "sha",
    "sha1",
    "sha256",
    "md5",
    "aes",
    "ascii",
    "ascii-text",
    "cipher",
    "ciphertext",
    "simple",
    "plaintext",
    "irreversible-cipher",
    "read",
    "local",
    "hash",
    "priv",
    "word",
    "for",
    "the",
    "root",
    "nas",
    "authentication",
];
/// First words of lines in the configuration of a switch, a router or a firewall.
const CONFIG: &[&str] = &[
    "enable",
    "username",
    "snmp-server",
    "snmp-agent",
    "set",
    "neighbor",
    "line",
    "vtp",
    "crypto",
    "radius-server",
    "tacacs-server",
    "radius",
    "tacacs",
    "ntp",
    "ip",
    "standby",
    "local-user",
    "key-string",
    "pre-shared-key",
    "ikev1",
    "wpa-psk",
    "wpa-passphrase",
    "encrypted-password",
    "rootpw",
    "authentication-key",
    "user",
    "no",
];
const CONFIG_WORDS: &[&str] = &[
    "ro",
    "rw",
    "any",
    "all",
    "algorithm",
    "name",
    "address",
    "level",
    "privilege",
    "config",
    "chain",
    "manager",
    "generate",
    "encryption",
    "admin",
    "version",
    "server",
    "on",
    "off",
    "enable",
    "none",
    "traps",
    "community",
];

pub fn is_key_kind(word: &str) -> bool {
    KEYS.contains(&word) && !matches!(word, "access" | "shared" | "encryption" | "signing")
        || matches!(word, "wi-fi" | "pre-shared" | "access" | "encryption")
}

pub fn is_config(line: &str) -> bool {
    let mut words = line.split_whitespace();
    let first = words.next().unwrap_or_default();
    let second = words.next().unwrap_or_default();
    if matches!(first, "user" | "ip" | "line" | "set" | "no" | "radius") {
        // These begin a sentence as well.
        return matches!(
            second,
            "snmp"
                | "system"
                | "security"
                | "password"
                | "passwd"
                | "passphrase"
                | "psksecret"
                | "secret"
                | "auth-pwd"
                | "private-key"
                | "ospf"
                | "mgtuser"
                | "shared"
                | "vty"
                | "admin"
                | "enable"
        );
    }
    first == "password" && second == "manager"
        || CONFIG.contains(&first) && !second.ends_with([':', ',', '.'])
}

pub fn is_config_word(word: &str) -> bool {
    CONFIG_WORDS.contains(&word)
}

pub fn has_words(text: &str) -> bool {
    text.chars().any(char::is_alphanumeric)
}

/// The words of a name, as `dbPassword`, `DB_PASSWORD` and "db password" have the same two.
fn words(name: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut small = false;
    for c in name.chars().take(120) {
        if !c.is_alphanumeric() {
            out.push(String::new());
            small = false;
            continue;
        }
        if c.is_uppercase() && small {
            out.push(String::new());
        }
        small = c.is_lowercase();
        if let Some(last) = out.last_mut() {
            last.extend(c.to_lowercase());
        }
    }
    out.retain(|w| !w.is_empty());
    out
}

/// Whether a text may announce something: each name and each command that does has one of these in
/// it, by its first three letters. Few names have, and there are many of them. Of letters that
/// are not in ASCII it says nothing.
pub fn may_announce(name: &str) -> bool {
    let mut last = [0; 3];
    for c in name.bytes() {
        last = [last[1], last[2], c.to_ascii_lowercase()];
        let known = matches!(
            &last,
            b"adg"
                | b"aut"
                | b"aws"
                | b"bas"
                | b"bea"
                | b"cip"
                | b"cla"
                | b"cle"
                | b"lla"
                | b"sch"
                | b"sle"
                | b"cod"
                | b"com"
                | b"con"
                | b"coo"
                | b"cre"
                | b"has"
                | b"hes"
                | b"geh"
                | b"kat"
                | b"ken"
                | b"key"
                | b"kod"
                | b"koo"
                | b"loz"
                | b"luk"
                | b"mdp"
                | b"p/w"
                | b"par"
                | b"pas"
                | b"phr"
                | b"pin"
                | b"psk"
                | b"psw"
                | b"sal"
                | b"sec"
                | b"sen"
                | b"snm"
                | b"tex"
                | b"tok"
                | b"wac"
                | b"wep"
                | b"wpa"
                | b"zug"
        );
        if known || last[1..] == *b"pw" {
            return true;
        }
    }
    false
}

/// A setting can have more words after the one that names the secret, as in TEST_PASS_2.
pub fn secret_setting(name: &str, assigned: bool) -> bool {
    if !(assigned || name.contains('_'))
        || name.contains([':', '=', '：'])
        || name.contains(char::is_whitespace)
    {
        return false;
    }
    let parts = words(name);
    if parts.windows(3).any(|part| part == ["mot", "de", "passe"]) {
        return true;
    }
    let at = |i| parts.get(i).map(String::as_str).unwrap_or_default();
    parts.iter().enumerate().any(|(i, part)| {
        let previous = i.checked_sub(1).map(at).unwrap_or_default();
        match part.trim_end_matches(|c: char| c.is_ascii_digit()) {
            // The column a row is found by, or the number of bits, is not the key itself.
            "key" => !database_key(previous) && !matches!(at(i + 1), "length" | "size" | "bits" | "bytes"),
            "pass" | "password" | "pwd" | "pin" | "secret" | "passwort" | "kennwort" | "wachtwoord"
            | "contraseña" | "contrasena" | "senha" | "mdp" => true,
            word if key_word(word) => !matches!(at(i + 1), "length" | "size" | "bits" | "bytes"),
            _ => false,
        }
    })
}

fn database_key(before: &str) -> bool {
    matches!(before, "primary" | "foreign" | "sort" | "partition" | "row" | "unique" | "composite")
}

fn key_word(word: &str) -> bool {
    matches!(word, "clave" | "llave" | "cle" | "clé" | "clef" | "sleutel" | "schlüssel" | "schluessel")
}

/// A description of a PIN or an access code. "Code postal" and "code d'erreur"
/// put the words that make it public after the label.
fn described_code(parts: &[String]) -> bool {
    let Some((label, rest)) = parts.split_first() else { return false };
    if rest.is_empty() || rest.len() > 5 || !CODES.contains(&label.as_str()) {
        return false;
    }
    if matches!(label.as_str(), "pin" | "pincode" | "geheimzahl") {
        return true;
    }
    let mut words = rest
        .iter()
        .map(String::as_str)
        .filter(|w| !matches!(*w, "d" | "di" | "de" | "del" | "du" | "la" | "le" | "da"));
    words.clone().next().is_some() && !words.any(|w| OPEN_CODES.contains(&w) || LABELS.contains(&w))
}

/// A door can have a number and a guest network can have a name. Only a PIN-sized
/// number or a mixture of letters and numbers, respectively, suggests a secret.
pub fn access_value(label: &str, value: &str) -> bool {
    let label = label.to_lowercase();
    if label.ends_with(" door") {
        return (4..=8).contains(&value.len()) && value.bytes().all(|c| c.is_ascii_digit());
    }
    let mut parts = label.split([' ', '-']);
    matches!(parts.next(), Some("guest" | "gast" | "gäste" | "gaeste" | "invité" | "invitados" | "गेस्ट"))
        && matches!(parts.collect::<String>().as_str(), "wifi" | "wlan" | "वाईफाई")
        && value.chars().any(char::is_alphabetic)
        && value.chars().any(char::is_numeric)
}

pub fn sign_in_label(lower: &str) -> bool {
    matches!(account(lower), Some(Account::Field | Account::Verb))
        || matches!(
            lower,
            "connexion"
                | "identifiant"
                | "sesión"
                | "inlog"
                | "acceso"
                | "账号"
                | "帳號"
                | "登录"
                | "登入"
                | "用户"
                | "लॉगिन"
                | "यूजर"
                | "उपयोगकर्ता"
        )
}

/// What a name announces, if it announces a secret.
pub fn name_of(name: &str) -> Option<Name> {
    if name.is_ascii() && !may_announce(name) { None } else { judge(name) }
}

fn judge(name: &str) -> Option<Name> {
    let name = name.trim().trim_matches(['"', '\'', '`', '*', '[', '{', '(', '<', '-', '•', '#']);
    if name.is_empty() || name.len() > 400 {
        return None;
    }
    // "password (admin)", "password[root]"
    let name = match name.find(['(', '[']) {
        Some(at) if at > 0 => name[..at].trim_end(),
        _ => name,
    };
    // "Password for the NAS upstairs"
    let lower = name.to_lowercase();
    let name = match lower.find(" for ").or_else(|| lower.find(" of ")) {
        Some(at) if name.is_char_boundary(at) => &name[..at],
        _ => name,
    };
    if lower == "p/w" {
        return Some(Name::Password);
    }
    // "Mot de passe wifi" and "Passwort Fritzbox": the word, and then what it is for.
    if let Some((word, at)) = ABROAD.iter().find_map(|w| Some((w, lower.find(w)?))) {
        let more = lower[at + word.len()..].split_whitespace().count();
        let own = lower[..at].chars().next_back().is_none_or(|c| !c.is_alphanumeric() || is_other_script(c));
        return (own && more <= 6).then_some(Name::Password);
    }
    // Preserve vowel marks in scripts where splitting at punctuation would lose them.
    if lower.ends_with("密钥")
        || lower.ends_with("密鑰")
        || lower.ends_with("कुंजी")
        || lower.ends_with("एपीआई की")
    {
        return Some(Name::Password);
    }
    if lower.ends_with("पिन")
        || lower.ends_with("pin码")
        || lower.ends_with("pin碼")
        || lower.strip_suffix("कोड").is_some_and(|prefix| {
            prefix.split_whitespace().any(|word| {
                matches!(
                    word,
                    "दरवाजे"
                        | "दरवाज़े"
                        | "दरवाजा"
                        | "प्रवेश"
                        | "गेट"
                        | "डोर"
                        | "ताला"
                        | "लॉक"
                        | "अलार्म"
                )
            })
        })
    {
        return Some(Name::Weak);
    }
    let spaced = name.contains(char::is_whitespace);
    let setting = !spaced
        && (name.contains(['_', '-', '.'])
            || name.chars().any(char::is_lowercase) && name.chars().skip(1).any(char::is_uppercase));
    let mut all = words(name);
    // Split at apostrophes too, so d’accès and d'accès have the same spelling here.
    // Only a known purpose makes "code" a password when the description follows.
    if all.len() <= 9 {
        let phrase = all.join(" ");
        if ACCESS
            .iter()
            .any(|label| phrase.strip_prefix(label).is_some_and(|s| s.is_empty() || s.starts_with(' ')))
        {
            return Some(Name::Weak);
        }
    }
    if described_code(&all) {
        return Some(Name::Weak);
    }
    // `DB_PASS1`, `password2` and `SESSION_SECRET_1`
    if all.len() > 1
        && all.last().is_some_and(|w| w.chars().all(|c| c.is_ascii_digit()))
        && setting
        && name.contains('_')
    {
        all.pop();
    }
    let last = all.last()?.clone();
    let trimmed = last.trim_end_matches(|c: char| c.is_ascii_digit());
    let last = if last.starts_with("wpa") || trimmed.len() < 4 { last.as_str() } else { trimmed };
    if HARMLESS.contains(&last) && !(setting && last == "hash") {
        return None;
    }
    let before = all.len().checked_sub(2).map(|i| all[i].as_str()).unwrap_or_default();
    let upper = setting && name.contains('_');
    if last == "authorization" || last == "cookie" && !spaced {
        return Some(Name::Weak);
    }
    // "Change the password: Robin" and "First pass: done" speak of something else.
    let first = all.first().map(String::as_str).unwrap_or_default();
    if spaced
        && matches!(
            first,
            "change"
                | "changed"
                | "rotate"
                | "renew"
                | "reset"
                | "forgot"
                | "ask"
                | "new"
                | "old"
                | "no"
                | "without"
                | "move"
        )
    {
        return None;
    }
    if matches!(last, "schlüsselsafe" | "schluesselsafe" | "sleutelkluis" | "keybox" | "keysafe") {
        return Some(Name::Weak);
    }
    if (2..=6).contains(&all.len()) && (key_word(first) || key_word(last)) {
        let technical = all.iter().any(|w| {
            KEYS.contains(&w.as_str())
                || matches!(
                    w.as_str(),
                    "privada" | "privée" | "geheime" | "geheim" | "acceso" | "entrada" | "raíz"
                )
        });
        if technical || first == "clave" && !all.iter().any(|w| LABELS.contains(&w.as_str())) {
            return Some(Name::Password);
        }
    }
    if first == "secret" && matches!(last, "partagé" | "partage" | "compartido") {
        return Some(Name::Strong);
    }
    if PASSWORD.contains(&last)
        || last.len() > 8
            && ["password", "passwd", "passwort", "kennwort", "wachtwoord"].iter().any(|w| last.ends_with(w))
    {
        let vague = matches!(
            last,
            "secret"
                | "token"
                | "bearer"
                | "clave"
                | "parola"
                | "credentials"
                | "credential"
                | "creds"
                | "zugangsdaten"
        );
        // "Hardware token: YubiKey5" and "Client secret rotated"
        if matches!(last, "token" | "bearer")
            && matches!(before, "hardware" | "rsa" | "security" | "access" | "backhaul")
            && !setting
        {
            return Some(Name::Weak);
        }
        return Some(match (setting, vague) {
            (true, _) if name.contains('_') || vague => Name::Setting,
            (_, true) if last == "bearer" => Name::Weak,
            (_, true) => Name::Strong,
            _ if matches!(last, "phash" | "apikey" | "psk" | "psksecret" | "pw") => Name::Strong,
            _ => Name::Password,
        });
    }
    if JOINED.contains(&last) || setting && last == "key" && before == "account" {
        return Some(Name::Setting);
    }
    if last == "pass" {
        let known = matches!(before, "db" | "user" | "root" | "admin" | "auth" | "smtp");
        return match before {
            "" => Some(Name::Weak),
            "inspection" | "qa" | "visitor" => None,
            _ if PASSES.iter().any(|p| {
                before.trim_start_matches(|c: char| c.is_ascii_digit()) == *p
                    || (p.len() > 4 || *p == "bus" || matches!(*p, "low" | "by") && lower.ends_with("-pass"))
                        && before.ends_with(p)
            }) || name.split_whitespace().next_back().is_some_and(is_keeper) =>
            {
                None
            }
            _ if setting && (known || upper) => Some(Name::Setting),
            _ => Some(Name::Strong),
        };
    }
    // "Door code: 4711", "Türcode: 4711" and "PIN: 4711". A "Code: 4711" may be any.
    let of = if CODES.contains(&last) { Some(before) } else { last.strip_suffix("code") };
    if let Some(of) = of {
        // "LobbyPIN" is a word that another ran into, and is parted elsewhere.
        let is_open = setting && !name.contains(['-', '_', '.'])
            || of.is_empty() && last != "pin"
            || OPEN_CODES.contains(&of)
            || last != "pin" && LABELS.contains(&of);
        return (!is_open).then_some(Name::Weak);
    }
    if matches!(last, "key" | "keys") && last == "key" {
        if upper {
            let harmless = database_key(before) || matches!(before, "public" | "host" | "cache");
            return (!harmless).then_some(Name::Setting);
        }
        if KEYS.contains(&before) {
            let is_pre = lower.contains("pre-shared") || lower.contains("bitlocker") && before == "locker";
            let loose = !is_pre
                && LOOSE_KEYS.contains(&before)
                && !setting
                && !(before == "access" && all.iter().any(|w| w == "secret"));
            return Some(if loose { Name::Weak } else { Name::Strong });
        }
        return None;
    }
    if last == "schlüssel" {
        return Some(Name::Strong);
    }
    if last == "community" {
        return (before == "snmp" || all.len() == 1).then_some(Name::Weak);
    }
    if matches!(last, "wpa" | "wpa2" | "wpa3" | "wep" | "luks" | "snmp") && all.len() == 1 {
        return Some(Name::Weak);
    }
    // "Passwort Fritzbox" and "password router upstairs"
    let article = |w: &str| {
        matches!(
            w,
            "de" | "la"
                | "le"
                | "les"
                | "el"
                | "del"
                | "du"
                | "des"
                | "der"
                | "den"
                | "dem"
                | "die"
                | "das"
                | "für"
                | "fur"
                | "van"
                | "het"
                | "do"
                | "da"
                | "di"
                | "per"
                | "il"
                | "pour"
                | "para"
        )
    };
    let speaks = |w: &String| {
        !article(w)
            && (HARMLESS.contains(&w.as_str())
                || is_about(w)
                || says_where(w)
                || w.len() > 4 && w.ends_with("ed"))
    };
    if spaced && (2..=6).contains(&all.len()) && !setting && !all.iter().skip(1).any(speaks) {
        let first = all[0].as_str();
        if matches!(
            first,
            "password"
                | "passwort"
                | "kennwort"
                | "wachtwoord"
                | "contraseña"
                | "contrasena"
                | "senha"
                | "parola"
                | "mdp"
                | "lösenord"
                | "hasło"
                | "heslo"
                | "pw"
                | "pwd"
                | "passwd"
        ) {
            return Some(Name::Password);
        }
    }
    if matches!(last, "phrase" | "codes") && matches!(before, "seed" | "recovery" | "backup") {
        return Some(Name::Weak);
    }
    if upper
        && (last == "auth"
            || last == "salt"
            || last == "base" && before == "key"
            || last == "hash" && before == "password")
        || setting && last == "hash" && before == "password"
    {
        return Some(Name::Setting);
    }
    if setting && last == "auth" && name.starts_with(['X', 'x']) || last == "pwd" {
        return Some(Name::Setting);
    }
    None
}

/// Whether a word is none that people say: letters and digits mixed, or signs in it.
pub fn is_odd(word: &str) -> bool {
    // Cells of a row that stand close together.
    if word.contains(';') {
        return word.split(';').any(is_odd);
    }
    let word = word.trim_matches(['"', '\'', '`', ',', ';', '(', ')', '.', '*']);
    let count = word.chars().take(200).count();
    if count < 4 {
        return false;
    }
    // "Q3/2026", "12/2025"
    let bare = word.trim_start_matches(['Q', 'H', 'W']);
    if word.contains('/') && bare.chars().all(|c| c.is_ascii_digit() || c == '/') {
        return false;
    }
    let digits = word.chars().filter(char::is_ascii_digit).count();
    let letters = word.chars().filter(|c| c.is_alphabetic()).count();
    let signs = word
        .chars()
        .filter(|c| !c.is_alphanumeric() && !matches!(c, '-' | '/' | '\'' | '’' | '.' | ',' | ':' | '_'))
        .count();
    if signs > 0 {
        return !word.contains("://")
            && !(word.contains('@') && word.contains('.') && digits == 0)
            && !word.starts_with(['+', '#'])
            && letters + digits > 0;
    }
    if digits == 0 {
        return false;
    }
    if letters == 0 {
        // 4711 is one, and 2025-12-01, 10.0.0.1 and 5 are none.
        return digits >= 4 && !word.contains(['-', '.', ':', '/', ',']);
    }
    let lower = word.to_lowercase();
    // "vault-01", "5GHz", "802.1X", "KeePass2" and "SHA256:"
    let known = [
        "1password",
        "keepass",
        "yubikey",
        "sha256",
        "sha512",
        "sha1",
        "sha2",
        "md5",
        "ed25519",
        "rsa",
        "wpa",
        "802.",
        "vault",
        "ldap",
        "eap",
        "v1",
        "v2c",
        "v3",
        "ipsec",
        "aes",
        "8-psk",
        "wlan",
        "x509",
        "gpio",
        "radius",
    ];
    if known.iter().any(|k| lower.starts_with(k)) {
        return false;
    }
    let lead =
        word.trim_start_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '×' | 'x'));
    if lead.len() < word.len() && lead.len() <= 7 && lead.chars().all(|c| c.is_alphabetic() || c == '/') {
        return false;
    }
    // A name and a number, as machines and places have.
    let tail = word.trim_end_matches(|c: char| c.is_ascii_digit());
    if let Some(name) = tail.strip_suffix(['-', '_'])
        && word.len() - tail.len() <= 3
        && name.chars().all(|c| c.is_alphabetic())
    {
        return false;
    }
    // Parts with strokes between them, as a licence or a circuit has.
    let parts: Vec<&str> = word.split('-').collect();
    if parts.len() >= 3
        && parts
            .iter()
            .all(|p| p.len() <= 6 && p.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()))
    {
        return false;
    }
    // "1a:2b:3c" is an address of a card.
    word.split([':', '-']).any(|p| p.len() != 2) || word.len() < 14
}

/// What a word says about signing in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Account {
    /// Whoever looks after something: what follows is no name any more.
    Who,
    /// What follows may be the name of somebody.
    Field,
    /// The same, and the name may stand right after it, as in "login mira:x".
    Verb,
}

/// Whether a word ends with one that `admin/x` begins with.
pub fn account_ends(word: &str) -> bool {
    let word = word.as_bytes();
    ["admin", "root", "administrator"].iter().any(|w| {
        word.len().checked_sub(w.len()).is_some_and(|at| word[at..].eq_ignore_ascii_case(w.as_bytes()))
    })
}

pub fn account(word: &str) -> Option<Account> {
    let word = word.trim_end_matches([':', '/']);
    // Most words are longer or shorter than these, which costs nothing to see.
    if !(4..=14).contains(&word.len()) {
        return None;
    }
    match word.to_lowercase().as_str() {
        "admin" | "root" | "administrator" | "administrador" | "administrateur" | "amministratore"
        | "beheerder" | "superuser" | "sysadmin" => Some(Account::Who),
        "user" | "username" | "account" | "benutzer" | "benutzername" | "nutzer" | "usuario" | "usuário"
        | "utilisateur" | "utente" | "gebruiker" | "konto" => Some(Account::Field),
        "login" | "log-in" | "sign-in" | "signin" => Some(Account::Verb),
        _ => None,
    }
}

/// Whether the one word after an account is more than a word, and no address, port, path,
/// version or date. `sure` asks for more: capitals and figures, or a sign that no name has.
pub fn is_told(value: &str, sure: bool) -> bool {
    let has = |of: fn(char) -> bool| value.chars().any(of);
    let is_sign = |c: char| !c.is_alphanumeric() && !matches!(c, '-' | '_' | '.' | ',' | '@' | '\'' | '’');
    if !is_odd(value) || !has(char::is_alphabetic) || has(|c| matches!(c, '/' | '\\' | '<' | '>' | '|')) {
        return false;
    }
    if sure && !(has(char::is_uppercase) && has(char::is_lowercase) && has(char::is_numeric) || has(is_sign))
    {
        return false;
    }
    let figure = |c: char| c.is_ascii_digit();
    // "nas:8080", "fe80::1"
    if value.rsplit_once(':').is_some_and(|(_, port)| !port.is_empty() && port.chars().all(figure))
        || value.parse::<std::net::Ipv6Addr>().is_ok()
    {
        return false;
    }
    // "robin2@mail.example", "nas2.lan"
    let place = value.rsplit_once('@').map_or(value, |(_, place)| place);
    if let Some((first, last)) = place.rsplit_once('.')
        && last.len() > 1
        && last.chars().all(|c| c.is_ascii_lowercase())
        && !first.is_empty()
        && first.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
    {
        return false;
    }
    // "v2.4b1", "7.4.2-rc1"
    let bare = value.trim_start_matches(['v', 'V']);
    if bare.starts_with(figure) && bare.contains('.') && !has(is_sign) {
        return false;
    }
    // "27Dec2026", and "server2", "vlan10" or "sda1", as things are called
    let word = value.trim_matches(|c: char| figure(c) || matches!(c, '-' | '.')).to_lowercase();
    let count = value.chars().filter(|c| figure(*c)).count();
    let is_month = count >= 4
        && word.len() >= 3
        && ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec", "okt", "dez"]
            .iter()
            .any(|m| word.starts_with(m))
        && word.len() <= 9
        && bare.starts_with(figure);
    let is_thing = count <= 4
        && value.ends_with(figure)
        && (THINGS.contains(&word.as_str()) || word.len() == 3 && word.starts_with("sd"));
    !is_month && !is_thing
}

/// What is called by a word and a number.
const THINGS: [&str; 44] = [
    "vlan", "port", "lan", "wan", "eth", "ens", "eno", "enp", "bond", "sw", "switch", "ap", "pc", "nas",
    "srv", "server", "host", "node", "rack", "room", "floor", "level", "tier", "stage", "team", "group",
    "web", "db", "vm", "ct", "lxc", "win", "windows", "debian", "ubuntu", "ipv", "iso", "raid", "tls",
    "http", "smb", "nfs", "user", "admin",
];

/// Names of one word that are plain enough with a word after them that nobody says.
pub fn is_plain_weak(name: &str) -> bool {
    matches!(name.to_lowercase().as_str(), "pass" | "authorization" | "cookie")
}

/// One word that says nothing about where a secret is or who has it.
pub fn is_lone(value: &str) -> bool {
    !value.contains(char::is_whitespace)
        && value.chars().take(5).count() > 4
        && value.chars().next().is_some_and(char::is_lowercase)
        && !is_harmless_value(value)
        && !is_keeper(value)
        && !value.contains(['.', '/', ':'])
}

/// Capitals in the middle of a word, as nobody writes them.
pub fn is_mixed(word: &str) -> bool {
    let letters = word.chars().all(char::is_alphabetic) && word.chars().take(60).count() > 5;
    let capitals = word.chars().filter(|c| c.is_uppercase()).count();
    letters && capitals > 1 && capitals < word.chars().count() && !is_keeper(word)
}

/// Words of a sentence about a password that somebody has to do something with.
pub fn is_about(word: &str) -> bool {
    matches!(
        word.to_lowercase().as_str(),
        "change"
            | "changed"
            | "rotate"
            | "rotated"
            | "renew"
            | "reset"
            | "forgot"
            | "ask"
            | "move"
            | "set"
            | "check"
    )
}

/// Letters of a script where words have neither capitals nor, often, spaces.
pub fn is_other_script(c: char) -> bool {
    c.is_alphabetic() && !c.is_lowercase() && !c.is_uppercase()
}

/// A line as the middle of a key has it.
pub fn is_key_data(line: &str) -> bool {
    let of = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=');
    // A long word that somebody wrote has no figures and capitals mixed.
    let mixed = line.chars().any(|c| c.is_ascii_digit() || matches!(c, '+' | '/'))
        && line.chars().any(|c| c.is_ascii_uppercase())
        && line.chars().any(|c| c.is_ascii_lowercase());
    line.len() >= 16 && (mixed || line.len() >= 48) && line.chars().all(of)
        || line.ends_with('=') && line.len() >= 4 && line.chars().all(of)
        || line.starts_with("Proc-Type:")
        || line.starts_with("DEK-Info:")
}

/// What stands before the name of something else in one word, as in "zebrafinchUplink:". A line break
/// was lost there.
pub fn before_label(word: &str) -> Option<&str> {
    let name = word.strip_suffix(':')?;
    let lower = clip(name, 12).to_lowercase();
    if is_keeper(&lower) || ["bitlocker", "yubikey"].iter().any(|w| lower.starts_with(w)) {
        return None;
    }
    // A quote ends before the name.
    if let Some(at) = name.rfind(['"', '\''])
        && name[at + 1..].starts_with(char::is_alphabetic)
        && at > 0
    {
        return Some(&name[..=at]);
    }
    let (mut last, mut joint) = (' ', None);
    for (at, c) in name.char_indices().take(200) {
        if c.is_uppercase() && (last.is_lowercase() || last.is_ascii_digit()) {
            joint = Some(at);
        }
        last = c;
    }
    let part = joint.map(|at| &name[..at]);
    // With capitals, small letters and figures mixed it is no word that somebody says, wherever the
    // name in small letters begins: "Zq7markchroot:". "5GHzTokens:" is one.
    let is_mixed = || !name.starts_with(|c: char| c.is_ascii_digit()) && is_told(name, true);
    if !part.is_some_and(is_odd) && is_mixed() && !name.contains([':', '=']) && name_of(name).is_none() {
        return Some(name);
    }
    part
}

fn clip(text: &str, count: usize) -> &str {
    text.char_indices().nth(count).map_or(text, |(at, _)| &text[..at])
}

/// Programs that keep passwords.
pub fn is_keeper(word: &str) -> bool {
    keeper(word) > 0
}

/// How long the name of such a program is that a word begins with, or 0.
pub fn keeper(word: &str) -> usize {
    ["1password", "keepass", "lastpass", "enpass", "nordpass", "passbolt", "proton", "vault", "bitwarden"]
        .iter()
        .find(|k| word.as_bytes().get(..k.len()).is_some_and(|w| w.eq_ignore_ascii_case(k.as_bytes())))
        .map_or(0, |k| k.len())
}

/// What stands for a secret or says that there is none.
pub fn is_harmless_value(value: &str) -> bool {
    let bare = value.trim().trim_matches(['"', '\'', '`', '.', ',', ';', '(', ')', '[', ']', '{', '}']);
    const NOTHING: &[&str] = &[
        "none",
        "no",
        "yes",
        "true",
        "false",
        "null",
        "unknown",
        "unbekannt",
        "inconnu",
        "desconocida",
        "required",
        "changed",
        "unchanged",
        "default",
        "tbd",
        "todo",
        "n/a",
        "ask",
        "unset",
        "empty",
        "blank",
        "removed",
        "hidden",
        "redacted",
        "disabled",
        "enabled",
        "off",
        "on",
        "secret",
        "password",
        "public",
        "private",
        "optional",
        "same",
        "not",
        "done",
    ];
    bare.is_empty()
        || bare.chars().all(|c| matches!(c, '*' | '•' | '…' | '.' | 'x' | 'X' | '?' | '-' | '_'))
        || NOTHING.contains(&bare.to_lowercase().as_str())
        || is_reference_value(value)
}

/// A reference to a value kept somewhere else, rather than the value itself.
pub fn is_reference_value(value: &str) -> bool {
    let bare = value.trim_matches(['"', '\'']);
    value.contains("${")
        || value.contains("{{")
        || bare.starts_with('$')
            && value.trim_matches(['"', '\'', '$']).chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !value.trim_matches(['"', '\'', '$']).is_empty()
        || bare.starts_with('!')
            && value.trim_start_matches(['"', '\'', '!']).chars().all(|c| c.is_ascii_lowercase())
        || value.trim().starts_with('<') && value.trim().ends_with('>')
        || bare.starts_with("/run/")
        || bare.starts_with("/etc/")
}

/// A short Hindi passphrase can be two words. A postposition usually tells where
/// it is or whom to ask instead.
pub fn hindi_pair(first: &str, second: &str) -> bool {
    let word = |s: &str| !s.is_empty() && s.chars().all(|c| ('\u{0900}'..='\u{097f}').contains(&c));
    word(first) && word(second) && !matches!(second, "में" | "से" | "पर" | "है" | "पूछें" | "देखें" | "करें")
}

/// Directions in scripts that often have no spaces. Chinese puts the action first,
/// Japanese often ends with the action or with a particle saying where.
pub fn directions(value: &str) -> bool {
    let value = value.trim_start_matches(['请', '請']);
    [
        "放在",
        "保存在",
        "存放在",
        "存在",
        "写在",
        "貼在",
        "贴在",
        "问",
        "詢問",
        "询问",
        "找",
        "见",
        "見",
        "参见",
        "查看",
        "咨询",
        "联系",
    ]
    .iter()
    .any(|verb| value.strip_prefix(verb).is_some_and(|rest| !rest.is_empty()))
        || value.starts_with('在') && value.ends_with(['里', '裡', '中', '上', '内'])
        || [
            "の中",
            "に保管",
            "に保存",
            "にあります",
            "に聞く",
            "に聞いて",
            "に確認",
            "を参照",
            "に記載",
            "に問い合わせ",
        ]
        .iter()
        .any(|end| value.ends_with(end) || value.strip_suffix("ください").is_some_and(|s| s.ends_with(end)))
}

/// Whether what follows says where a secret is, who has it, or what is to be done.
pub fn says_where(first: &str) -> bool {
    const WHERE: &[&str] = &[
        "in", "see", "ask", "at", "on", "is", "are", "kept", "stored", "under", "from", "with", "the",
        "same", "not", "never", "behind", "only", "by", "for", "known", "written", "every", "changes",
        "rotated", "expires", "no", "none", "bei", "im", "siehe", "steht", "beim", "en", "de", "letter",
    ];
    WHERE.contains(&first.to_lowercase().as_str())
}

/// The same where something without a space follows that cannot belong to it, such as "Schlüssel".
pub fn begins_shape(word: &str) -> Option<&'static str> {
    is_shape(word).or_else(|| {
        let of = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
        let to = word.find(|c| !of(c))?;
        is_shape(&word[..to])
    })
}

/// Tokens that say by their form what they are, and how they begin.
pub fn is_shape(word: &str) -> Option<&'static str> {
    if word.len() < 12 {
        return None;
    }
    let of = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
    const HEADS: &[(&str, usize, &str)] = &[
        ("ghp_", 20, "ghp_…"),
        ("gho_", 20, "gho_…"),
        ("ghu_", 20, "ghu_…"),
        ("ghs_", 20, "ghs_…"),
        ("ghr_", 20, "ghr_…"),
        ("github_pat_", 20, "github_pat_…"),
        ("glpat-", 16, "glpat-…"),
        ("glrt-", 16, "glrt-…"),
        ("sk_live_", 16, "sk_live_…"),
        ("rk_live_", 16, "rk_live_…"),
        ("npm_", 20, "npm_…"),
        ("AIza", 28, "AIza…"),
        ("hf_", 20, "hf_…"),
        ("dckr_pat_", 16, "dckr_pat_…"),
        ("SG.", 30, "SG.…"),
        ("hvs.", 20, "hvs.…"),
        ("tskey-", 12, "tskey-…"),
        ("AGE-SECRET-KEY-", 20, "AGE-SECRET-KEY-…"),
        ("xoxa-", 16, "xoxa-…"),
        ("xoxb-", 16, "xoxb-…"),
        ("xoxp-", 16, "xoxp-…"),
        ("xoxr-", 16, "xoxr-…"),
        ("xoxs-", 16, "xoxs-…"),
    ];
    for (head, least, begins) in HEADS {
        if let Some(rest) = word.strip_prefix(head)
            && rest.len() >= *least
            && rest.chars().all(of)
        {
            return Some(begins);
        }
    }
    let mixed = |t: &str| t.chars().any(|c| c.is_ascii_digit()) && t.chars().any(|c| c.is_ascii_alphabetic());
    if let Some(rest) = word.strip_prefix("sk-")
        && rest.chars().all(of)
        && rest.split('-').any(|p| p.len() >= 16 && mixed(p))
    {
        return Some("sk-…");
    }
    if word.len() == 20
        && word.starts_with("AKIA")
        && word.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    {
        return Some("AKIA…");
    }
    if word.starts_with("eyJ") && word.len() > 33 && word.matches('.').count() >= 2 && word.chars().all(of) {
        return Some("eyJ…");
    }
    for (head, begins) in [
        ("$2y$", "$2y$…"),
        ("$2a$", "$2a$…"),
        ("$2b$", "$2b$…"),
        ("$1$", "$1$…"),
        ("$6$", "$6$…"),
        ("$5$", "$5$…"),
        ("$9$", "$9$…"),
        ("$argon2", "$argon2…"),
    ] {
        if word.starts_with(head) {
            return Some(begins);
        }
    }
    // The bots of a messenger: a number, and a long word that begins with AA.
    if let Some((number, rest)) = word.split_once(':')
        && !number.is_empty()
        && number.chars().all(|c| c.is_ascii_digit())
        && rest.starts_with("AA")
        && rest.len() >= 24
        && rest.chars().all(of)
    {
        return Some("a token, …");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The quick answer is never another one than the slow one.
    #[test]
    fn a_quick_no_is_a_no() {
        assert!(KEYWORDS.iter().all(|w| !w.is_ascii() || may_announce(w)));
        let lists = [PASSWORD, ABROAD, JOINED, KEYS, LOOSE_KEYS, HARMLESS, KEYWORDS, FILL, CONFIG];
        let mut parts: Vec<&str> = lists.into_iter().flatten().copied().collect();
        parts.extend(["authorization", "cookie", "account", "community", "wpa", "wep", "luks", "snmp"]);
        parts.extend(["pin", "phrase", "codes", "seed", "recovery", "backup", "auth", "salt", "base"]);
        parts.extend(["hash", "schl\u{fc}ssel", "core", "Gi1/0/12", "host", "7", "p", "w", "X", "Key", "PW"]);
        let signs = ["", " ", "_", "-", ".", "/", " for ", " of ", "(", "2"];
        let (mut seen, mut turn) = (0, 0);
        let mut check = |name: &str| {
            assert_eq!(name_of(name), judge(name), "{name}");
            seen += usize::from(name_of(name).is_some());
        };
        for a in &parts {
            check(a);
            check(&a.to_uppercase());
            for b in &parts {
                turn += 1;
                check(&format!("{a}{}{b}", signs[turn % signs.len()]));
            }
        }
        // Two and three letters of any kind.
        let all = "abcdefghijklmnopqrstuvwxyzPWKEY/_- 2";
        for a in all.chars() {
            for b in all.chars() {
                for c in all.chars() {
                    check(&String::from_iter([a, b, c]));
                }
            }
        }
        assert!(seen > 3_000, "{seen}");
    }
}
