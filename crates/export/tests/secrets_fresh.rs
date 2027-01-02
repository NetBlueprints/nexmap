//! Fresh 150 ordinary and 60 plain secret notes in seven languages.
#![allow(clippy::unwrap_used)]

use nexmap_model::{Care, Device, DeviceType, Document};

struct SecretNote {
    id: &'static str,
    note: &'static str,
    token: &'static str,
}

struct OrdinaryNote {
    id: &'static str,
    note: &'static str,
}

const FRESH_SECRETS: &[SecretNote] = &[
    // English (30)
    SecretNote { id: "S01", note: "Admin password: CopperMeadow74", token: "CopperMeadow74" },
    SecretNote { id: "S02", note: "Wi-Fi key = BirchLeaf2026", token: "BirchLeaf2026" },
    SecretNote { id: "S03", note: "Door code 4829#", token: "4829" },
    SecretNote { id: "S04", note: "Service PIN is 7391", token: "7391" },
    SecretNote { id: "S05", note: "API token: nmx_live_9834kLmP21", token: "nmx_live_9834kLmP21" },
    SecretNote { id: "S06", note: "Guest Wi-Fi passphrase: SunnyHarbor19", token: "SunnyHarbor19" },
    SecretNote { id: "S07", note: "Alarm code - 6154", token: "6154" },
    SecretNote { id: "S08", note: "Router pass: VelvetBridge52", token: "VelvetBridge52" },
    SecretNote { id: "S09", note: "Gate PIN=3085", token: "3085" },
    SecretNote { id: "S10", note: "Shared secret: MapleRiver419", token: "MapleRiver419" },
    SecretNote { id: "S11", note: "PSK = CedarFrost77", token: "CedarFrost77" },
    SecretNote { id: "S12", note: "Recovery code: 8420-1953", token: "8420-1953" },
    SecretNote { id: "S13", note: "Unlock key SilverPebble63", token: "SilverPebble63" },
    SecretNote { id: "S14", note: "Root password -> QuartzHollow90", token: "QuartzHollow90" },
    SecretNote { id: "S15", note: "Vault PIN (4918)", token: "4918" },
    SecretNote { id: "S16", note: "Bearer token sk_prod_7741aBcD55", token: "sk_prod_7741aBcD55" },
    SecretNote { id: "S17", note: "Wifi pass PineCone38", token: "PineCone38" },
    SecretNote { id: "S18", note: "Keypad code: 9264", token: "9264" },
    SecretNote { id: "S19", note: "Backup passphrase: AutumnAcorn14", token: "AutumnAcorn14" },
    SecretNote { id: "S20", note: "License key = K9M4-P2Q7-X8R3", token: "K9M4-P2Q7-X8R3" },
    SecretNote { id: "S21", note: "BIOS password: IronLantern81", token: "IronLantern81" },
    SecretNote { id: "S22", note: "SIP password = PebbleCreek27", token: "PebbleCreek27" },
    SecretNote { id: "S23", note: "Master code is 5702", token: "5702" },
    SecretNote { id: "S24", note: "WPA2 key: HarborWind65", token: "HarborWind65" },
    SecretNote { id: "S25", note: "Auth token: tok_8821_zXy90", token: "tok_8821_zXy90" },
    SecretNote { id: "S26", note: "Safe pin: 1649", token: "1649" },
    SecretNote { id: "S27", note: "Tunnel secret = MeadowBrook33", token: "MeadowBrook33" },
    SecretNote { id: "S28", note: "Console pass: TimberWolf46", token: "TimberWolf46" },
    SecretNote { id: "S29", note: "Lobby door PIN 8350", token: "8350" },
    SecretNote { id: "S30", note: "Private key passphrase: FoggyPier99", token: "FoggyPier99" },
    // German (5)
    SecretNote { id: "S31", note: "WLAN-Passwort: TannenWald83", token: "TannenWald83" },
    SecretNote { id: "S32", note: "Türcode = 4729", token: "4729" },
    SecretNote { id: "S33", note: "Geräte-PIN: 6084", token: "6084" },
    SecretNote { id: "S34", note: "Zugangsschlüssel = FliederBaum51", token: "FliederBaum51" },
    SecretNote { id: "S35", note: "Admin-Kennwort BirkenBlatt29", token: "BirkenBlatt29" },
    // Spanish (5)
    SecretNote { id: "S36", note: "Contraseña de administrador: MonteAzul64", token: "MonteAzul64" },
    SecretNote { id: "S37", note: "Clave Wi-Fi = BrisaMar42", token: "BrisaMar42" },
    SecretNote { id: "S38", note: "Código de puerta: 5391", token: "5391" },
    SecretNote { id: "S39", note: "PIN de alarma 8146", token: "8146" },
    SecretNote { id: "S40", note: "Secreto compartido: NubeBlanca75", token: "NubeBlanca75" },
    // French (5)
    SecretNote { id: "S41", note: "Mot de passe admin : ChêneVert88", token: "ChêneVert88" },
    SecretNote { id: "S42", note: "Clé Wi-Fi = RiviereClaire37", token: "RiviereClaire37" },
    SecretNote { id: "S43", note: "Code porte : 6294", token: "6294" },
    SecretNote { id: "S44", note: "Code PIN 7415", token: "7415" },
    SecretNote { id: "S45", note: "Jeton d'accès : jtn_5582_lune", token: "jtn_5582_lune" },
    // Dutch (5)
    SecretNote { id: "S46", note: "Wachtwoord beheer: MolenWieken44", token: "MolenWieken44" },
    SecretNote { id: "S47", note: "Wi-Fi sleutel = ZilverMeeuw62", token: "ZilverMeeuw62" },
    SecretNote { id: "S48", note: "Deurcode: 3947", token: "3947" },
    SecretNote { id: "S49", note: "Pincode alarm = 8521", token: "8521" },
    SecretNote { id: "S50", note: "Toegangstoken: nl_tok_7390vB", token: "nl_tok_7390vB" },
    // Hindi (5)
    SecretNote {
        id: "S51", note: "वाई-फाई पासवर्ड: नीलाकमल72", token: "नीलाकमल72"
    },
    SecretNote { id: "S52", note: "दरवाज़ा कोड = 4938", token: "4938" },
    SecretNote { id: "S53", note: "पिन नंबर: 6175", token: "6175" },
    SecretNote {
        id: "S54", note: "गुप्त कुंजी: सूरजमुखी84", token: "सूरजमुखी84"
    },
    SecretNote { id: "S55", note: "एक्सेस टोकन = hin_8824_key", token: "hin_8824_key" },
    // Chinese (5)
    SecretNote { id: "S56", note: "无线密码：QingShan86", token: "QingShan86" },
    SecretNote { id: "S57", note: "门禁密码 = 5827", token: "5827" },
    SecretNote { id: "S58", note: "安全PIN码：3964", token: "3964" },
    SecretNote { id: "S59", note: "访问密钥：ZhuLin45", token: "ZhuLin45" },
    SecretNote { id: "S60", note: "接口令牌 = cn_tok_6619x", token: "cn_tok_6619x" },
];

const FRESH_ORDINARY: &[OrdinaryNote] = &[
    // English (75)
    OrdinaryNote { id: "O001", note: "Keystone jack panel #4 wired to closet B" },
    OrdinaryNote { id: "O002", note: "Door contact sensor on bay 3 loading gate" },
    OrdinaryNote { id: "O003", note: "Pinout matches TIA-568B standard" },
    OrdinaryNote { id: "O004", note: "Wi-Fi survey completed Tuesday at 14:00" },
    OrdinaryNote { id: "O005", note: "Pass-through RJ45 connectors in drawer 2" },
    OrdinaryNote { id: "O006", note: "Barcode scanner sits on reception desk" },
    OrdinaryNote { id: "O007", note: "Postal code 94107 verified for site shipping" },
    OrdinaryNote { id: "O008", note: "Code 128 label printer uses 24mm tape" },
    OrdinaryNote { id: "O009", note: "Token ring legacy bridge removed 2024" },
    OrdinaryNote { id: "O010", note: "Keyed alike cabinet lock fits rack 1 and 2" },
    OrdinaryNote { id: "O011", note: "Passbook printer on USB port 3" },
    OrdinaryNote { id: "O012", note: "Pin 1 and 2 carry TX pair" },
    OrdinaryNote { id: "O013", note: "Wifi channel width set to 40 MHz on floor 2" },
    OrdinaryNote { id: "O014", note: "Keyence sensor reads crate count" },
    OrdinaryNote { id: "O015", note: "Backdoor ramp cleared for rack delivery" },
    OrdinaryNote { id: "O016", note: "Turnkey handoff scheduled Friday morning" },
    OrdinaryNote { id: "O017", note: "Keycard reader mounted 120 cm from floor" },
    OrdinaryNote { id: "O018", note: "Area code 415 shown on fax header" },
    OrdinaryNote { id: "O019", note: "Zip code mismatch in warehouse sheet" },
    OrdinaryNote { id: "O020", note: "Doorbell transformer mounted behind panel" },
    OrdinaryNote { id: "O021", note: "Passthrough grommet sealed with foam" },
    OrdinaryNote { id: "O022", note: "Pin header 10-pin left unpopulated" },
    OrdinaryNote { id: "O023", note: "Tokens allocated per VLAN: 0" },
    OrdinaryNote { id: "O024", note: "Keyswitch set to AUTO on pump panel" },
    OrdinaryNote { id: "O025", note: "Bypass jumper moved to normal position" },
    OrdinaryNote { id: "O026", note: "Lockout tag applied to breaker 14" },
    OrdinaryNote { id: "O027", note: "Unlock latch on left side of bezel" },
    OrdinaryNote { id: "O028", note: "Master clock syncs via NTP every hour" },
    OrdinaryNote { id: "O029", note: "Secretarial desk phone uses extension 204" },
    OrdinaryNote { id: "O030", note: "Private VLAN 40 isolates guest kiosks" },
    OrdinaryNote { id: "O031", note: "Credential check handled by central RADIUS" },
    OrdinaryNote { id: "O032", note: "Hardware token holder mounted beside safe" },
    OrdinaryNote { id: "O033", note: "Password reset instructions posted on intranet" },
    OrdinaryNote { id: "O034", note: "No key required for tool locker" },
    OrdinaryNote { id: "O035", note: "Code violation fixed on east riser conduit" },
    OrdinaryNote { id: "O036", note: "Color code: orange-white, orange, green-white" },
    OrdinaryNote { id: "O037", note: "Error code E-12 means paper jam" },
    OrdinaryNote { id: "O038", note: "Fault code 404 logged on proxy test" },
    OrdinaryNote { id: "O039", note: "PIN pad bracket bent, needs two M4 screws" },
    OrdinaryNote { id: "O040", note: "Rolling code remote paired to gate opener" },
    OrdinaryNote { id: "O041", note: "Pass-fail tester shows green on drop 18" },
    OrdinaryNote { id: "O042", note: "High-pass filter enabled on analog line" },
    OrdinaryNote { id: "O043", note: "Bandpass cavity tuned to 174 MHz" },
    OrdinaryNote { id: "O044", note: "Keyhole slot spaces are 180 mm apart" },
    OrdinaryNote { id: "O045", note: "Pass-by fan tray cleaned every quarter" },
    OrdinaryNote { id: "O046", note: "Pin-to-pin resistance measured 0.4 ohm" },
    OrdinaryNote { id: "O047", note: "Door closer adjusted for slow latch" },
    OrdinaryNote { id: "O048", note: "Trapdoor hatch under stage houses floor box" },
    OrdinaryNote { id: "O049", note: "Wi-Fi 6E radios enabled on 6 GHz only" },
    OrdinaryNote { id: "O050", note: "Guest Wi-Fi runs on VLAN 90, isolated" },
    OrdinaryNote { id: "O051", note: "No Wi-Fi coverage inside cold storage" },
    OrdinaryNote { id: "O052", note: "Doorstrike coil draws 12V DC 250mA" },
    OrdinaryNote { id: "O053", note: "Security camera aims at north loading door" },
    OrdinaryNote { id: "O054", note: "Key fob inventory: 12 issued, 3 spares" },
    OrdinaryNote { id: "O055", note: "Access control panel fed from UPS circuit B" },
    OrdinaryNote { id: "O056", note: "OTP clock drift checked against stratum-1" },
    OrdinaryNote { id: "O057", note: "API docs say bearer header is required" },
    OrdinaryNote { id: "O058", note: "Secretariat printer defaults to duplex" },
    OrdinaryNote { id: "O059", note: "Confidential waste bin emptied Mondays" },
    OrdinaryNote { id: "O060", note: "Login banner warns about authorized use" },
    OrdinaryNote { id: "O061", note: "Auth server migrated to rack 3 unit 14" },
    OrdinaryNote { id: "O062", note: "SSH service disabled on management port" },
    OrdinaryNote { id: "O063", note: "PSKs managed centrally, ask desk" },
    OrdinaryNote { id: "O064", note: "WPA3-Enterprise uses client certs only" },
    OrdinaryNote { id: "O065", note: "SNMPv3 privacy uses AES-128 from vault" },
    OrdinaryNote { id: "O066", note: "DIP switch 4 sets baud rate to 9600" },
    OrdinaryNote { id: "O067", note: "Latch code: mechanical thumbturn only" },
    OrdinaryNote { id: "O068", note: "Room code: B2-East-Conf" },
    OrdinaryNote { id: "O069", note: "Part code: AX-4490-REV2" },
    OrdinaryNote { id: "O070", note: "Item code 88310 replaces older bracket" },
    OrdinaryNote { id: "O071", note: "Cost code: IT-OPS-2026" },
    OrdinaryNote { id: "O072", note: "Project code: NorthWing-Phase2" },
    OrdinaryNote { id: "O073", note: "Key number stamped on brass tag: none" },
    OrdinaryNote { id: "O074", note: "Door schedule ref: D-104 fire rated" },
    OrdinaryNote { id: "O075", note: "Password manager rollout planned for May" },
    // German (13)
    OrdinaryNote { id: "O076", note: "Schlüsselschalter steht auf Automatik" },
    OrdinaryNote { id: "O077", note: "Türkontakt am Lager Ausgang prüfen" },
    OrdinaryNote { id: "O078", note: "WLAN-Ausleuchtung im Erdgeschoss abgeschlossen" },
    OrdinaryNote { id: "O079", note: "Postleitzahl 80331 für Versand hinterlegt" },
    OrdinaryNote { id: "O080", note: "Fehlercode F08 zeigt leeren Toner an" },
    OrdinaryNote { id: "O081", note: "Passfeder am Lüftermotor getauscht" },
    OrdinaryNote { id: "O082", note: "Pinbelegung nach Norm B verdrahtet" },
    OrdinaryNote { id: "O083", note: "Kennwortrichtlinie verlangt zwölf Zeichen" },
    OrdinaryNote { id: "O084", note: "Kein Schlüssel im Schrank auf Ebene 2" },
    OrdinaryNote { id: "O085", note: "Zugangsdaten liegen beim Pförtner nicht vor" },
    OrdinaryNote { id: "O086", note: "Durchgang zum Serverraum bleibt verschlossen" },
    OrdinaryNote { id: "O087", note: "Farbcode der Adern nach DIN sortiert" },
    OrdinaryNote { id: "O088", note: "Schließfach neben dem Empfang ohne Schloss" },
    // Spanish (13)
    OrdinaryNote { id: "O089", note: "Código postal 28013 en la etiqueta de envío" },
    OrdinaryNote { id: "O090", note: "Cerradura de puerta norte ajustada ayer" },
    OrdinaryNote { id: "O091", note: "Sin clave en el portal de invitados" },
    OrdinaryNote { id: "O092", note: "Llave maestra guardada en recepción" },
    OrdinaryNote { id: "O093", note: "Contraseña caducada, pedir cambio a soporte" },
    OrdinaryNote { id: "O094", note: "Código de error E04 indica bandeja vacía" },
    OrdinaryNote { id: "O095", note: "Red Wi-Fi de cortesía en sala de espera" },
    OrdinaryNote { id: "O096", note: "Conector de paso RJ45 en caja tres" },
    OrdinaryNote { id: "O097", note: "Pinza amperimétrica en el maletín azul" },
    OrdinaryNote { id: "O098", note: "Número de serie grabado en la base" },
    OrdinaryNote { id: "O099", note: "Control de acceso conectado al SAI dos" },
    OrdinaryNote { id: "O100", note: "Token de hardware pendiente de entrega" },
    OrdinaryNote { id: "O101", note: "Código de barras ilegible en paquete cuatro" },
    // French (13)
    OrdinaryNote { id: "O102", note: "Code postal 69002 indiqué sur le bon" },
    OrdinaryNote { id: "O103", note: "Clé dynamométrique rangée dans l'armoire" },
    OrdinaryNote { id: "O104", note: "Porte d'accès nord équipée d'une ventouse" },
    OrdinaryNote { id: "O105", note: "Mot de passe oublié : voir le portail interne" },
    OrdinaryNote { id: "O106", note: "Réseau Wi-Fi invité limité à dix mégas" },
    OrdinaryNote { id: "O107", note: "Broche 4 et 5 inutilisées sur ce câble" },
    OrdinaryNote { id: "O108", note: "Code erreur 503 vu pendant la coupure" },
    OrdinaryNote { id: "O109", note: "Lecteur de badge fixé à hauteur réglementaire" },
    OrdinaryNote { id: "O110", note: "Passe-câbles posé entre les baies deux et trois" },
    OrdinaryNote { id: "O111", note: "Aucun jeton disponible dans le tiroir" },
    OrdinaryNote { id: "O112", note: "Code couleur des fibres suivi du bout en bout" },
    OrdinaryNote { id: "O113", note: "Clé USB de secours vide dans la pochette" },
    OrdinaryNote { id: "O114", note: "Serrure mécanique changée au sous-sol" },
    // Dutch (12)
    OrdinaryNote { id: "O115", note: "Postcode 1012AB gebruikt voor levering" },
    OrdinaryNote { id: "O116", note: "Sleutelschakelaar in de meterkast staat uit" },
    OrdinaryNote { id: "O117", note: "Deurmagneet op de achteringang werkt weer" },
    OrdinaryNote { id: "O118", note: "Wachtwoordbeleid vraagt om zestien tekens" },
    OrdinaryNote { id: "O119", note: "Foutcode E19 wijst op volle opvangbak" },
    OrdinaryNote { id: "O120", note: "Geen pincode nodig voor de interne printer" },
    OrdinaryNote { id: "O121", note: "Doorvoertule netjes afgewerkt bij kast twee" },
    OrdinaryNote { id: "O122", note: "Wi-Fi dekking gemeten op de derde etage" },
    OrdinaryNote { id: "O123", note: "Kleurcode van de aderparen gecontroleerd" },
    OrdinaryNote { id: "O124", note: "Toegangspas moet bij vertrek worden ingeleverd" },
    OrdinaryNote { id: "O125", note: "Artikelcode 77412 staat op de pakbon" },
    OrdinaryNote { id: "O126", note: "Sleutelhangers zonder nummer in de lade" },
    // Hindi (12)
    OrdinaryNote {
        id: "O127", note: "मुख्य दरवाज़े पर नया ताला लगाया गया है"
    },
    OrdinaryNote {
        id: "O128", note: "वाई-फाई सिग्नल दूसरी मंजिल पर कमज़ोर है"
    },
    OrdinaryNote {
        id: "O129", note: "पासवर्ड रीसेट के लिए हेल्पडेस्क से संपर्क करें"
    },
    OrdinaryNote {
        id: "O130", note: "पिन नंबर एक और दो डेटा भेजते हैं"
    },
    OrdinaryNote {
        id: "O131", note: "त्रुटि कोड 404 लॉग में दिखाई दिया"
    },
    OrdinaryNote { id: "O132", note: "डाक कोड 110001 बिल पर लिखा है" },
    OrdinaryNote {
        id: "O133", note: "कुंजी पैनल अलमारी के बाईं ओर है"
    },
    OrdinaryNote {
        id: "O134", note: "टोकन मशीन रिसेप्शन के पास रखी है"
    },
    OrdinaryNote {
        id: "O135", note: "रैक की चाबी गार्ड रूम में नहीं है"
    },
    OrdinaryNote {
        id: "O136", note: "प्रवेश पास केवल कर्मचारियों के लिए है"
    },
    OrdinaryNote {
        id: "O137", note: "बारकोड स्कैनर यूएसबी पोर्ट से जुड़ा है"
    },
    OrdinaryNote {
        id: "O138", note: "दरवाज़ा सेंसर बैटरी बदलने के बाद ठीक है"
    },
    // Chinese (12)
    OrdinaryNote { id: "O139", note: "二楼走廊的无线网络覆盖良好" },
    OrdinaryNote { id: "O140", note: "机柜门锁昨天更换为机械锁" },
    OrdinaryNote { id: "O141", note: "请向管理员申请重置登录密码" },
    OrdinaryNote { id: "O142", note: "错误代码 E07 表示传感器未就绪" },
    OrdinaryNote { id: "O143", note: "邮编 200001 写在快递单上" },
    OrdinaryNote { id: "O144", note: "备用钥匙放在前台抽屉里，没有编号" },
    OrdinaryNote { id: "O145", note: "针脚定义遵循标准 B 线序" },
    OrdinaryNote { id: "O146", note: "门禁读卡器安装在门口右侧" },
    OrdinaryNote { id: "O147", note: "穿墙套管已用防火泥封堵" },
    OrdinaryNote { id: "O148", note: "条形码标签贴在设备背面" },
    OrdinaryNote { id: "O149", note: "令牌有效期在控制台设置为一天" },
    OrdinaryNote { id: "O150", note: "颜色编码按蓝橙绿棕顺序排列" },
];

fn clean_note(note: &str) -> String {
    let mut doc = Document::new("FreshCheck");
    let layer = doc.layers.at(0).unwrap().id.clone();
    let mut dev = Device::new(DeviceType::Switch, 0., 0., layer);
    dev.id = "d1".into();
    dev.name = "SW-1".into();
    dev.notes = Some(note.to_owned());
    doc.devices.insert(dev);
    doc.without_secrets(Care::Strict).devices.get("d1").unwrap().notes.clone().unwrap_or_default()
}

#[test]
fn fresh_hundred_fifty_ordinary_and_sixty_secret_notes() {
    assert_eq!(FRESH_SECRETS.len(), 60);
    assert_eq!(FRESH_ORDINARY.len(), 150);

    let leaked: Vec<_> = FRESH_SECRETS
        .iter()
        .filter_map(|c| {
            let clean = clean_note(c.note);
            clean.contains(c.token).then_some((c.id, c.note, clean))
        })
        .collect();

    let harmed: Vec<_> = FRESH_ORDINARY
        .iter()
        .filter_map(|c| {
            let clean = clean_note(c.note);
            (clean != c.note).then_some((c.id, c.note, clean))
        })
        .collect();

    assert!(
        leaked.is_empty() && harmed.is_empty(),
        "FRESH_SECRETS leaked {} of 60: {leaked:#?}\nFRESH_ORDINARY harmed {} of 150: {harmed:#?}",
        leaked.len(),
        harmed.len()
    );
}
