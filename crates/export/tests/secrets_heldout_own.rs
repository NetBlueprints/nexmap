//! Own 60 secret and 60 ordinary notes written before looking at Check C/E results.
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

const OWN_SECRETS: &[SecretNote] = &[
    // 1. Compound words & glued labels
    SecretNote { id: "H01", note: "WiFiSchlüssel=Gartenzaun94", token: "Gartenzaun94" },
    SecretNote { id: "H02", note: "KellerPIN 8147", token: "8147" },
    SecretNote { id: "H03", note: "Alarmanlagen-Passwort: Apfelbaum22", token: "Apfelbaum22" },
    SecretNote { id: "H04", note: "netwerk-sleutel = KoperDraad81", token: "KoperDraad81" },
    SecretNote { id: "H05", note: "motdepasse: TourEiffel93", token: "TourEiffel93" },
    SecretNote { id: "H06", note: "wachtwoordbeheer: BloemPot45", token: "BloemPot45" },
    SecretNote { id: "H07", note: "路由器WIFI密码=HuaYuan77", token: "HuaYuan77" },
    SecretNote { id: "H08", note: "प्रिंटरपिन: 6391", token: "6391" },
    SecretNote { id: "H09", note: "gatePIN 5283", token: "5283" },
    SecretNote { id: "H10", note: "routerPass=MapleLeaf89", token: "MapleLeaf89" },
    SecretNote { id: "H11", note: "switchSecret: PineNeedle44", token: "PineNeedle44" },
    SecretNote { id: "H12", note: "voipPIN=7194", token: "7194" },
    SecretNote { id: "H13", note: "apiSleutel: nxm_nl_847291048", token: "nxm_nl_847291048" },
    SecretNote { id: "H14", note: "WebhookToken = wh_fr_9283746510", token: "wh_fr_9283746510" },
    SecretNote { id: "H15", note: "accessKey-prod: ak_live_7362514980", token: "ak_live_7362514980" },
    // 2. Intervening words between label and made-up value (English & German)
    SecretNote {
        id: "H16",
        note: "The admin passcode for the upstairs lobby door is 492018",
        token: "492018",
    },
    SecretNote {
        id: "H17",
        note: "Set the SNMPv3 auth key for core-02 to AmberWave!55",
        token: "AmberWave!55",
    },
    SecretNote {
        id: "H18",
        note: "changed the UPS web login pass to VoltaGrid88 after audit",
        token: "VoltaGrid88",
    },
    SecretNote {
        id: "H19",
        note: "New guest wifi passphrase on floor 3 -> BirchBark#42",
        token: "BirchBark#42",
    },
    SecretNote {
        id: "H20",
        note: "Bearer token for monitoring webhook (prod) is mnt_9948172635",
        token: "mnt_9948172635",
    },
    SecretNote { id: "H21", note: "Door entry pin code for server closet B = 6832", token: "6832" },
    SecretNote {
        id: "H22",
        note: "Backup drive LUKS passphrase (offsite) - MossStone77",
        token: "MossStone77",
    },
    SecretNote {
        id: "H23",
        note: "Root password on hypervisor node 2: GranitBerg!19",
        token: "GranitBerg!19",
    },
    SecretNote {
        id: "H24",
        note: "API secret used by billing script: bs_4829103847",
        token: "bs_4829103847",
    },
    SecretNote { id: "H25", note: "Das Kennwort vom Backup-NAS lautet EichenHolz42", token: "EichenHolz42" },
    SecretNote { id: "H26", note: "Zutritts-PIN für das Serverzimmer Ost ist 7391", token: "7391" },
    SecretNote {
        id: "H27",
        note: "Neuer Netzwerkschlüssel im Besprechungsraum: GlasTisch_88",
        token: "GlasTisch_88",
    },
    SecretNote {
        id: "H28",
        note: "API-Schlüssel (nur zum Testen) = key_de_4455667788",
        token: "key_de_4455667788",
    },
    SecretNote {
        id: "H29",
        note: "Das neue Gast-WLAN-Passwort im Erdgeschoss ist WaldWeg99!",
        token: "WaldWeg99!",
    },
    SecretNote { id: "H30", note: "Tresor Geheimzahl im Büro oben: 618204", token: "618204" },
    SecretNote {
        id: "H31",
        note: "Switch-Passwort für den Uplink-Verteiler - KupferRohr33",
        token: "KupferRohr33",
    },
    SecretNote { id: "H32", note: "Anmelde-PIN der Telefonanlage im Lager = 5049", token: "5049" },
    // 3. Spanish & French with intervening words
    SecretNote {
        id: "H33",
        note: "La clave del wifi de la sala de juntas es NubeBlanca74",
        token: "NubeBlanca74",
    },
    SecretNote { id: "H34", note: "Nuevo PIN de acceso al cuarto técnico: 8294", token: "8294" },
    SecretNote {
        id: "H35",
        note: "Token secreto del servidor de correo -> tok_mail_883746",
        token: "tok_mail_883746",
    },
    SecretNote { id: "H36", note: "Cambiado el código de la alarma de entrada a 5913", token: "5913" },
    SecretNote {
        id: "H37",
        note: "Contraseña para el panel solar del techo: SolBrillo!28",
        token: "SolBrillo!28",
    },
    SecretNote {
        id: "H38",
        note: "Llave privada de respaldo del cortafuegos = fw_priv_667788",
        token: "fw_priv_667788",
    },
    SecretNote { id: "H39", note: "Pin de la tarjeta SIM del router 5G es 4729", token: "4729" },
    SecretNote { id: "H40", note: "Le code PIN de l'interphone du portail est 6291", token: "6291" },
    SecretNote {
        id: "H41",
        note: "Nouveau mot de passe pour le serveur de sauvegarde : ForetNoire!45",
        token: "ForetNoire!45",
    },
    SecretNote {
        id: "H42",
        note: "Clé secrète du webhook de facturation -> wh_9911223344",
        token: "wh_9911223344",
    },
    SecretNote { id: "H43", note: "Code d'accès du coffre à clés au sous-sol = 3847", token: "3847" },
    SecretNote {
        id: "H44",
        note: "Mot de passe Wi-Fi de la salle de réunion : ChaiseBleue77",
        token: "ChaiseBleue77",
    },
    SecretNote {
        id: "H45",
        note: "Jeton d'API pour la passerelle SMS : sms_fr_55443322",
        token: "sms_fr_55443322",
    },
    // 4. Dutch, Hindi, Chinese with intervening words & varied made-up forms
    SecretNote {
        id: "H46",
        note: "Het wachtwoord voor de beheermodule van de UPS is StroomKabel84",
        token: "StroomKabel84",
    },
    SecretNote { id: "H47", note: "Nieuwe toegangscode van de serverkast achter = 4729", token: "4729" },
    SecretNote {
        id: "H48",
        note: "De wifi-sleutel voor bezoekers op de begane grond is TuinPad_63",
        token: "TuinPad_63",
    },
    SecretNote {
        id: "H49",
        note: "API-sleutel voor de weerservice -> api_nl_77889900",
        token: "api_nl_77889900",
    },
    SecretNote { id: "H50", note: "Pincode van het alarm bij de laadpaal is 5812", token: "5812" },
    SecretNote {
        id: "H51",
        note: "Wachtwoord van de NVR-opslag in de kelder - NachtLamp!91",
        token: "NachtLamp!91",
    },
    SecretNote {
        id: "H52",
        note: "तीसरी मंजिल के राउटर का नया पासवर्ड NeelaAakash77 है",
        token: "NeelaAakash77",
    },
    SecretNote {
        id: "H53", note: "सर्वर रूम के दरवाजे का पिन नंबर 5829 रखा गया है", token: "5829"
    },
    SecretNote {
        id: "H54", note: "बैकअप सिस्टम की एपीआई कुंजी = api_in_77665544", token: "api_in_77665544"
    },
    SecretNote {
        id: "H55", note: "मेहमानों के वाई-फाई का पासवर्ड LalPatta#31 है", token: "LalPatta#31"
    },
    SecretNote {
        id: "H56", note: "三楼会议室的无线网络密码是 QingShanLvShui88", token: "QingShanLvShui88"
    },
    SecretNote { id: "H57", note: "门禁系统的备用PIN码改为 7492", token: "7492" },
    SecretNote {
        id: "H58", note: "测试环境API密钥已更新为 api_cn_88776655", token: "api_cn_88776655"
    },
    SecretNote {
        id: "H59",
        note: "Recovery key for disk encryption: 4829-1928-4738-1029",
        token: "4829-1928-4738-1029",
    },
    SecretNote {
        id: "H60",
        note: "Console pass for firewall B: WinterStorm! (set Tuesday)",
        token: "WinterStorm!",
    },
];

const OWN_ORDINARY: &[OrdinaryNote] = &[
    // 1. Field/column names & settings that name non-secrets
    OrdinaryNote { id: "N01", note: "database key column: user_uuid" },
    OrdinaryNote { id: "N02", note: "clave única: codigo_barra" },
    OrdinaryNote { id: "N03", note: "Schlüsselspalte: geraete_id" },
    OrdinaryNote { id: "N04", note: "cle etrangere: id_armoire" },
    OrdinaryNote { id: "N05", note: "sleutelveld: poort_nummer" },
    OrdinaryNote { id: "N06", note: "primary key -> asset_serial" },
    OrdinaryNote { id: "N07", note: "API_KEY_FIELD=api_key_name" },
    OrdinaryNote { id: "N08", note: "TOKEN_EXPIRY=3600" },
    OrdinaryNote { id: "N09", note: "PIN_COUNT=16" },
    OrdinaryNote { id: "N10", note: "SECRET_MANAGER_HOST=vault-prod-02" },
    // 2. Barcodes, article numbers, models, versions, ports, connectors, key sizes
    OrdinaryNote { id: "N11", note: "Code barre: 4006381333931" },
    OrdinaryNote { id: "N12", note: "código de barras = 8412345678905" },
    OrdinaryNote { id: "N13", note: "Strichcode: 4012345000123" },
    OrdinaryNote { id: "N14", note: "EAN barcode: 5012345678900" },
    OrdinaryNote { id: "N15", note: "Model code: CRS326-24G-2S+" },
    OrdinaryNote { id: "N16", note: "Version code: v2.14.3-rc2" },
    OrdinaryNote { id: "N17", note: "Serial code: SN-2026-0412" },
    OrdinaryNote { id: "N18", note: "Port: 8080/tcp, 8443/tcp" },
    OrdinaryNote { id: "N19", note: "Connector pinout: pin 1 VCC, pin 2 TX, pin 3 RX, pin 4 GND" },
    OrdinaryNote { id: "N20", note: "16-pin ribbon cable on controller" },
    OrdinaryNote { id: "N21", note: "AES key size: 256 bits" },
    OrdinaryNote { id: "N22", note: "SSH key type: ed25519 4096" },
    OrdinaryNote { id: "N23", note: "Hex key wrench: 6 mm" },
    OrdinaryNote { id: "N24", note: "Allen key 5mm in tool tray" },
    OrdinaryNote { id: "N25", note: "Switch port 48: VLAN 100" },
    // 3. Doors/gates with years and no word for a code/PIN
    OrdinaryNote { id: "N26", note: "Side door: 2023" },
    OrdinaryNote { id: "N27", note: "Server room door: 2025" },
    OrdinaryNote { id: "N28", note: "Eingangstür: 2024 erneuert" },
    OrdinaryNote { id: "N29", note: "Puerta trasera: 2025 pintada" },
    OrdinaryNote { id: "N30", note: "Porte arrière: 2024" },
    OrdinaryNote { id: "N31", note: "Achterdeur: 2025 geschilderd" },
    OrdinaryNote { id: "N32", note: "मुख्य गेट: 2024 में बना" },
    OrdinaryNote { id: "N33", note: "后门：2025年更换" },
    // 4. Guest Wi-Fi / WLAN with single-digit floor/room/SSID names
    OrdinaryNote { id: "N34", note: "Guest Wi-Fi: Floor3" },
    OrdinaryNote { id: "N35", note: "Guest Wi-Fi: Wing2" },
    OrdinaryNote { id: "N36", note: "Gast-WLAN: Raum4" },
    OrdinaryNote { id: "N37", note: "Gäste-Wi-Fi: Etage1" },
    OrdinaryNote { id: "N38", note: "Wi-Fi invitados: Sala2" },
    OrdinaryNote { id: "N39", note: "Wi-Fi invités: Bureau5" },
    OrdinaryNote { id: "N40", note: "Gast-wifi: Hal2" },
    OrdinaryNote { id: "N41", note: "गेस्ट वाई-फाई: कमरा2" },
    OrdinaryNote { id: "N42", note: "访客Wi-Fi：二楼" },
    // 5. Questions, instructions, policies about passwords (no actual secret)
    OrdinaryNote { id: "N43", note: "Forgot password? Open a ticket on the portal." },
    OrdinaryNote { id: "N44", note: "Passwort vergessen? An IT-Support wenden." },
    OrdinaryNote { id: "N45", note: "¿Olvidaste la contraseña? Solicitar reinicio en soporte." },
    OrdinaryNote { id: "N46", note: "Mot de passe oublié ? Contacter l'équipe réseau." },
    OrdinaryNote { id: "N47", note: "Wachtwoord vergeten? Vraag een reset bij beheer." },
    OrdinaryNote {
        id: "N48", note: "पासवर्ड भूल गए? कृपया एडमिन से नया लिंक मांगें।"
    },
    OrdinaryNote { id: "N49", note: "忘记密码？请联系网管重置。" },
    OrdinaryNote { id: "N50", note: "Password policy: minimum 16 chars, no reuse" },
    OrdinaryNote { id: "N51", note: "PIN required for entry, ask guard at front desk" },
    OrdinaryNote { id: "N52", note: "API key rotation scheduled for Q4 2026" },
    OrdinaryNote { id: "N53", note: "Token expired yesterday, waiting for renewal" },
    OrdinaryNote { id: "N54", note: "No password on guest portal, click accept" },
    // 6. Ordinary technical/workshop phrases with pass/pin/key/code substrings
    OrdinaryNote { id: "N55", note: "Bypass valve on cooling unit 2" },
    OrdinaryNote { id: "N56", note: "Turnkey installation completed 2025-10-03" },
    OrdinaryNote { id: "N57", note: "Hairpin NAT enabled on WAN1" },
    OrdinaryNote { id: "N58", note: "Enclave subnet 10.40.0.0/24" },
    OrdinaryNote { id: "N59", note: "Keystone patch panel 24-port Cat6A" },
    OrdinaryNote { id: "N60", note: "Hardware security key stays with manager" },
];

fn clean_note(note: &str) -> String {
    let mut doc = Document::new("OwnCheck");
    let layer = doc.layers.at(0).unwrap().id.clone();
    let mut dev = Device::new(DeviceType::Switch, 0., 0., layer);
    dev.id = "d1".into();
    dev.name = "SW-1".into();
    dev.notes = Some(note.to_owned());
    doc.devices.insert(dev);
    doc.without_secrets(Care::Strict).devices.get("d1").unwrap().notes.clone().unwrap_or_default()
}

#[test]
fn own_sixty_secret_and_sixty_ordinary_notes() {
    assert_eq!(OWN_SECRETS.len(), 60);
    assert_eq!(OWN_ORDINARY.len(), 60);

    let leaked: Vec<_> = OWN_SECRETS
        .iter()
        .filter_map(|c| {
            let clean = clean_note(c.note);
            clean.contains(c.token).then_some((c.id, c.note, clean))
        })
        .collect();

    let harmed: Vec<_> = OWN_ORDINARY
        .iter()
        .filter_map(|c| {
            let clean = clean_note(c.note);
            (clean != c.note).then_some((c.id, c.note, clean))
        })
        .collect();

    assert!(
        leaked.is_empty() && harmed.is_empty(),
        "OWN_SECRETS leaked {} of 60: {leaked:#?}\nOWN_ORDINARY harmed {} of 60: {harmed:#?}",
        leaked.len(),
        harmed.len()
    );
}
