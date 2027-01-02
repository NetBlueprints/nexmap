//! Check E: 150 secret notes and 150 ordinary notes across all five exports.
//! All examples here are invented.

#![allow(clippy::unwrap_used)]

use std::io::{Cursor, Read};

use nexmap_export::{
    Export, csv,
    diagram::{DiagramOptions, Scope},
    document,
    onesheet::{self, SheetOptions},
    package::{self, PackageOptions},
    sheet::Paper,
};
use nexmap_model::{Care, Device, DeviceType, Document, Link, load};
use nexmap_running::typed;

struct SecretCase {
    id: &'static str,
    lang: &'static str,
    note: &'static str,
    tokens: &'static [&'static str],
}

struct OrdinaryCase {
    id: &'static str,
    lang: &'static str,
    note: &'static str,
}

const SECRETS: &[SecretCase] = &[
    SecretCase { id: "S001", lang: "en", note: "password: Traktor!94", tokens: &["Traktor!94"] },
    SecretCase { id: "S002", lang: "en", note: "pasword is MapleDesk88", tokens: &["MapleDesk88"] },
    SecretCase { id: "S003", lang: "en", note: "pos terminal pw: 482910#", tokens: &["482910#"] },
    SecretCase { id: "S004", lang: "en", note: "teacher wifi passwrod Chalk77Box", tokens: &["Chalk77Box"] },
    SecretCase { id: "S005", lang: "en", note: "router admin / CopperKettle27", tokens: &["CopperKettle27"] },
    SecretCase {
        id: "S006",
        lang: "en",
        note: "Plugged into port 4.\nWi-Fi password: PineCone_412\nCall desk 204 if offline.",
        tokens: &["PineCone_412"],
    },
    SecretCase {
        id: "S007",
        lang: "en",
        note: "Till 2 drawer\nPIN: 7391\nReceipt roll size 80mm",
        tokens: &["7391"],
    },
    SecretCase {
        id: "S008",
        lang: "en",
        note: "Smartboard in room 14, tell sub the pswd=GreenApple52 before first bell",
        tokens: &["GreenApple52"],
    },
    SecretCase {
        id: "S009",
        lang: "en",
        note: "NAS login: backup_usr / RainyDay!19",
        tokens: &["RainyDay!19"],
    },
    SecretCase {
        id: "S010",
        lang: "en",
        note: "DB_PASSWORD=VelvetHammer64\nPORT=5432",
        tokens: &["VelvetHammer64"],
    },
    SecretCase {
        id: "S011",
        lang: "en",
        note: "API_KEY=nxm_test_9918273645abcdef",
        tokens: &["nxm_test_9918273645abcdef"],
    },
    SecretCase {
        id: "S012",
        lang: "en",
        note: "AWS_SECRET_ACCESS_KEY=wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLE99",
        tokens: &["wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLE99"],
    },
    SecretCase {
        id: "S013",
        lang: "en",
        note: concat!(
            "-----BEGIN ",
            "OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAA=\n-----END OPENSSH PRIVATE KEY-----"
        ),
        tokens: &["b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAA="],
    },
    SecretCase {
        id: "S014",
        lang: "en",
        note: "connect via https://deploy:SpringFog83@10.20.30.40/hooks",
        tokens: &["SpringFog83"],
    },
    SecretCase {
        id: "S015",
        lang: "en",
        note: "postgres://svc_app:TimberWolf44@10.4.1.9:5432/inventory",
        tokens: &["TimberWolf44"],
    },
    SecretCase {
        id: "S016",
        lang: "en",
        note: "Back door alarm pin 6140, disarm within 30s",
        tokens: &["6140"],
    },
    SecretCase { id: "S017", lang: "en", note: "Library kiosk pin-code: 8520", tokens: &["8520"] },
    SecretCase {
        id: "S018",
        lang: "en",
        note: "Guest Wi-Fi: PorchLamp77\nBand: 2.4GHz only",
        tokens: &["PorchLamp77"],
    },
    SecretCase {
        id: "S019",
        lang: "en",
        note: "voicemail PIN is 3904 for reception phone",
        tokens: &["3904"],
    },
    SecretCase {
        id: "S020",
        lang: "en",
        note: "Authorization: Bearer eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.fakePayload123.fakeSig99",
        tokens: &["eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.fakePayload123.fakeSig99"],
    },
    SecretCase {
        id: "S021",
        lang: "en",
        note: concat!("GITHUB_TOKEN=ghp", "_1234567890abcdef1234567890abcdef1234"),
        tokens: &[concat!("ghp", "_1234567890abcdef1234567890abcdef1234")],
    },
    SecretCase {
        id: "S022",
        lang: "en",
        note: "SMTP_PASS=\"PaperClip!81\" for alert mailer",
        tokens: &["PaperClip!81"],
    },
    SecretCase { id: "S023", lang: "en", note: "Safe PIN = 904218 (manager only)", tokens: &["904218"] },
    SecretCase { id: "S024", lang: "en", note: "SIM PIN 5519 on LTE failover modem", tokens: &["5519"] },
    SecretCase {
        id: "S025",
        lang: "en",
        note: "Switch rack B\nConsole pwd: IronGate_31\nUplink on port 24",
        tokens: &["IronGate_31"],
    },
    SecretCase {
        id: "S026",
        lang: "en",
        note: "enable secret 5 $1$abcd$xyz9876543210",
        tokens: &["$1$abcd$xyz9876543210"],
    },
    SecretCase {
        id: "S027",
        lang: "en",
        note: "SNMP community: Pr1vateC0mm_99 (read-write)",
        tokens: &["Pr1vateC0mm_99"],
    },
    SecretCase {
        id: "S028",
        lang: "en",
        note: "Printer web panel: admin:TonerDust55",
        tokens: &["TonerDust55"],
    },
    SecretCase {
        id: "S029",
        lang: "en",
        note: "WPA2 passphrase: CoffeeBean2026!",
        tokens: &["CoffeeBean2026!"],
    },
    SecretCase {
        id: "S030",
        lang: "en",
        note: "BIOS password - QuietOwl63 - set after update",
        tokens: &["QuietOwl63"],
    },
    SecretCase {
        id: "S031",
        lang: "en",
        note: "REDIS_PASSWORD: RedBrick$72\nMax memory 2GB",
        tokens: &["RedBrick$72"],
    },
    SecretCase {
        id: "S032",
        lang: "en",
        note: "webhook secret: whsec_9182736455abcdef001122",
        tokens: &["whsec_9182736455abcdef001122"],
    },
    SecretCase {
        id: "S033",
        lang: "en",
        note: "Rack 2 UPS\nuser: monitor\npass: SurgeGuard#8",
        tokens: &["SurgeGuard#8"],
    },
    SecretCase {
        id: "S034",
        lang: "en",
        note: "changed projector pwd to BrightBeam11 yesterday",
        tokens: &["BrightBeam11"],
    },
    SecretCase { id: "S035", lang: "en", note: "wifi psk = FreshBread!22", tokens: &["FreshBread!22"] },
    SecretCase {
        id: "S036",
        lang: "en",
        note: "Line 1: Port 1-8 VLAN 10\nLine 2: TACACS key: SecretWire901\nLine 3: Replaced patch cable",
        tokens: &["SecretWire901"],
    },
    SecretCase {
        id: "S037",
        lang: "en",
        note: "Door keypad PIN: 2580*\nBattery changed Jan",
        tokens: &["2580*"],
    },
    SecretCase {
        id: "S038",
        lang: "en",
        note: "CLIENT_SECRET=cs_live_8472910482716455",
        tokens: &["cs_live_8472910482716455"],
    },
    SecretCase {
        id: "S039",
        lang: "en",
        note: "sftp://uploader:CrateLoad79@192.168.50.12/drop",
        tokens: &["CrateLoad79"],
    },
    SecretCase {
        id: "S040",
        lang: "en",
        note: concat!(
            "-----BEGIN ",
            "RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEA7fakeKeyDataHere\n-----END RSA PRIVATE KEY-----"
        ),
        tokens: &["MIIEowIBAAKCAQEA7fakeKeyDataHere"],
    },
    SecretCase { id: "S041", lang: "en", note: "staff login: cashier / TillOpen34", tokens: &["TillOpen34"] },
    SecretCase { id: "S042", lang: "en", note: "admin pin 4792 on main gate", tokens: &["4792"] },
    SecretCase { id: "S043", lang: "en", note: "TEST_PASS=MintLeaf_55", tokens: &["MintLeaf_55"] },
    SecretCase {
        id: "S044",
        lang: "en",
        note: "ssh root@10.0.1.5 pw is SilverOak88",
        tokens: &["SilverOak88"],
    },
    SecretCase {
        id: "S045",
        lang: "en",
        note: "NVR camera password: NightWatch!45",
        tokens: &["NightWatch!45"],
    },
    SecretCase {
        id: "S046",
        lang: "en",
        note: "Line A ok.\nJWT_SECRET=k9Lp2mQ8vR4xZ7nB1wT6yH3c\nLine C ok.",
        tokens: &["k9Lp2mQ8vR4xZ7nB1wT6yH3c"],
    },
    SecretCase {
        id: "S047",
        lang: "en",
        note: "barcode scanner bt pin: 0000 or 1234 -> uses 6831",
        tokens: &["6831"],
    },
    SecretCase {
        id: "S048",
        lang: "en",
        note: "VPN pre-shared key: TunnelBridge#66",
        tokens: &["TunnelBridge#66"],
    },
    SecretCase {
        id: "S049",
        lang: "en",
        note: "recovery key: A1B2-C3D4-E5F6-G7H8",
        tokens: &["A1B2-C3D4-E5F6-G7H8"],
    },
    SecretCase {
        id: "S050",
        lang: "en",
        note: "Two secrets here:\nWi-Fi password: StudyHall99\nPrinter PIN: 4182",
        tokens: &["StudyHall99", "4182"],
    },
    SecretCase { id: "S051", lang: "de", note: "Passwort: NebelBerg!42", tokens: &["NebelBerg!42"] },
    SecretCase {
        id: "S052",
        lang: "de",
        note: "Kennwort fuer Drucker: PapierStau99",
        tokens: &["PapierStau99"],
    },
    SecretCase { id: "S053", lang: "de", note: "Kasse 1 PIN: 8419\nRolle 80mm", tokens: &["8419"] },
    SecretCase {
        id: "S054",
        lang: "de",
        note: "WLAN-Schlüssel: KellerTreppe77",
        tokens: &["KellerTreppe77"],
    },
    SecretCase {
        id: "S055",
        lang: "de",
        note: "Passwrt (Tippfehler) ist WinterWald_18",
        tokens: &["WinterWald_18"],
    },
    SecretCase {
        id: "S056",
        lang: "de",
        note: "Lehrerzimmer Router\nZugang: admin / TafelKreide55\nSteht am Fenster",
        tokens: &["TafelKreide55"],
    },
    SecretCase {
        id: "S057",
        lang: "de",
        note: "Netzwerkschlüssel lautet BlaueTasse2026!",
        tokens: &["BlaueTasse2026!"],
    },
    SecretCase { id: "S058", lang: "de", note: "Alarmanlage Lager PIN-Code 3917", tokens: &["3917"] },
    SecretCase {
        id: "S059",
        lang: "de",
        note: "Gast-WLAN: GartenZaun82\nNur 5 GHz",
        tokens: &["GartenZaun82"],
    },
    SecretCase {
        id: "S060",
        lang: "de",
        note: "Router Obergeschoss, das PW ist KupferDraht!61 und danach neu starten",
        tokens: &["KupferDraht!61"],
    },
    SecretCase { id: "S061", lang: "de", note: "Geheimzahl Tresor: 502841", tokens: &["502841"] },
    SecretCase {
        id: "S062",
        lang: "de",
        note: "Tablet-Wagen\nEntsperr-PIN: 6274\nKabel 12 fehlt",
        tokens: &["6274"],
    },
    SecretCase {
        id: "S063",
        lang: "de",
        note: "NAS Benutzer backup, Kennwort=SchneeSturm#3",
        tokens: &["SchneeSturm#3"],
    },
    SecretCase { id: "S064", lang: "de", note: "EC-Terminal Admin PIN 9305", tokens: &["9305"] },
    SecretCase {
        id: "S065",
        lang: "de",
        note: "FRITZ!Box Passwort: ApfelKuchen44",
        tokens: &["ApfelKuchen44"],
    },
    SecretCase {
        id: "S066",
        lang: "de",
        note: "Zugangsdaten Switch:\nBenutzer: netadm\nPasswort: GlasFaser_90\nRack 1 HE 4",
        tokens: &["GlasFaser_90"],
    },
    SecretCase { id: "S067", lang: "de", note: "SIM-PIN für LTE Backup: 4481", tokens: &["4481"] },
    SecretCase { id: "S068", lang: "es", note: "contraseña: NubeAzul!52", tokens: &["NubeAzul!52"] },
    SecretCase {
        id: "S069",
        lang: "es",
        note: "contrasena wifi tienda: CafeConLeche88",
        tokens: &["CafeConLeche88"],
    },
    SecretCase {
        id: "S070",
        lang: "es",
        note: "clave wifi profesores: PizarraVerde77",
        tokens: &["PizarraVerde77"],
    },
    SecretCase {
        id: "S071",
        lang: "es",
        note: "Switch planta 2\nusuario: admin / PuertaHierro63\nPuerto 12",
        tokens: &["PuertaHierro63"],
    },
    SecretCase { id: "S072", lang: "es", note: "codigo PIN alarma: 7194", tokens: &["7194"] },
    SecretCase {
        id: "S073",
        lang: "es",
        note: "código pin datáfono: 3826\nImpresora USB",
        tokens: &["3826"],
    },
    SecretCase {
        id: "S074",
        lang: "es",
        note: "el router tiene contrasea (error) = MesaMadera49",
        tokens: &["MesaMadera49"],
    },
    SecretCase {
        id: "S075",
        lang: "es",
        note: "proyector aula 4, clave acceso: TizaBlanca#12",
        tokens: &["TizaBlanca#12"],
    },
    SecretCase {
        id: "S076",
        lang: "es",
        note: "Wi-Fi invitados: PatioSol21\nCanal 6",
        tokens: &["PatioSol21"],
    },
    SecretCase {
        id: "S077",
        lang: "es",
        note: "cambié la contraseña del NAS a RioClaro95 ayer",
        tokens: &["RioClaro95"],
    },
    SecretCase { id: "S078", lang: "es", note: "caja fuerte PIN 6409", tokens: &["6409"] },
    SecretCase { id: "S079", lang: "es", note: "clave de red: CableGris_33", tokens: &["CableGris_33"] },
    SecretCase {
        id: "S080",
        lang: "es",
        note: "impresora secretaria\nPIN: 5281\nTóner negro bajo",
        tokens: &["5281"],
    },
    SecretCase {
        id: "S081",
        lang: "es",
        note: "cámara garaje pass: PerroNegro!7",
        tokens: &["PerroNegro!7"],
    },
    SecretCase {
        id: "S082",
        lang: "es",
        note: "token api: tok_es_992837465102938",
        tokens: &["tok_es_992837465102938"],
    },
    SecretCase {
        id: "S083",
        lang: "es",
        note: "TPV usuario caja, clave=PanCaliente24",
        tokens: &["PanCaliente24"],
    },
    SecretCase { id: "S084", lang: "fr", note: "mot de passe: NuageGris!84", tokens: &["NuageGris!84"] },
    SecretCase { id: "S085", lang: "fr", note: "mdp routeur: PorteBleue62", tokens: &["PorteBleue62"] },
    SecretCase { id: "S086", lang: "fr", note: "code pin caisse: 4913", tokens: &["4913"] },
    SecretCase {
        id: "S087",
        lang: "fr",
        note: "clé Wi-Fi salle des profs: TableauNoir91",
        tokens: &["TableauNoir91"],
    },
    SecretCase { id: "S088", lang: "fr", note: "cle wifi maison: JardinVert#35", tokens: &["JardinVert#35"] },
    SecretCase {
        id: "S089",
        lang: "fr",
        note: "Baie B\nadmin / SourisOptique77\nPort 8 fibre",
        tokens: &["SourisOptique77"],
    },
    SecretCase {
        id: "S090",
        lang: "fr",
        note: "alarme boutique PIN 8264 (taper # après)",
        tokens: &["8264"],
    },
    SecretCase {
        id: "S091",
        lang: "fr",
        note: "le mot de pase (faute) est CahierRouge53 pour l'imprimante",
        tokens: &["CahierRouge53"],
    },
    SecretCase {
        id: "S092",
        lang: "fr",
        note: "Wi-Fi invités: CafeMatin48\nSalon RDC",
        tokens: &["CafeMatin48"],
    },
    SecretCase { id: "S093", lang: "fr", note: "code PIN téléphone accueil: 1947", tokens: &["1947"] },
    SecretCase {
        id: "S094",
        lang: "fr",
        note: "identifiant ftp: agent, mdp=ServeurFroid29",
        tokens: &["ServeurFroid29"],
    },
    SecretCase { id: "S095", lang: "fr", note: "TPE banque code pin 6058", tokens: &["6058"] },
    SecretCase {
        id: "S096",
        lang: "fr",
        note: "NAS sauvegarde\nmot de passe = PommeTerre_16\nDisque 2TB",
        tokens: &["PommeTerre_16"],
    },
    SecretCase {
        id: "S097",
        lang: "fr",
        note: "clé secrète webhook: sec_fr_7744112299aabb",
        tokens: &["sec_fr_7744112299aabb"],
    },
    SecretCase { id: "S098", lang: "fr", note: "code sim borne 4G: 7319", tokens: &["7319"] },
    SecretCase {
        id: "S099",
        lang: "fr",
        note: "passe admin switch: FibreOptique!88",
        tokens: &["FibreOptique!88"],
    },
    SecretCase { id: "S100", lang: "nl", note: "wachtwoord: BlauweFiets!47", tokens: &["BlauweFiets!47"] },
    SecretCase {
        id: "S101",
        lang: "nl",
        note: "ww router meterkast: GroeneDeur83",
        tokens: &["GroeneDeur83"],
    },
    SecretCase { id: "S102", lang: "nl", note: "kassa pincode: 5921", tokens: &["5921"] },
    SecretCase {
        id: "S103",
        lang: "nl",
        note: "wifi wachtwoord docenten: KrijtBord_66",
        tokens: &["KrijtBord_66"],
    },
    SecretCase { id: "S104", lang: "nl", note: "netwerksleutel: ZolderRaam29!", tokens: &["ZolderRaam29!"] },
    SecretCase {
        id: "S105",
        lang: "nl",
        note: "Switch patchkast\nadmin / KoffieKopje54\nPoort 16 uplink",
        tokens: &["KoffieKopje54"],
    },
    SecretCase { id: "S106", lang: "nl", note: "alarm achterdeur pin-code 3184", tokens: &["3184"] },
    SecretCase {
        id: "S107",
        lang: "nl",
        note: "nieuw wachtwrd (typo) is SchoolTas#12 voor de printer",
        tokens: &["SchoolTas#12"],
    },
    SecretCase {
        id: "S108",
        lang: "nl",
        note: "gast-wifi: TuinHuis71\nAlleen beneden",
        tokens: &["TuinHuis71"],
    },
    SecretCase { id: "S109", lang: "nl", note: "toegangscode kluis PIN: 8740", tokens: &["8740"] },
    SecretCase {
        id: "S110",
        lang: "nl",
        note: "NAS inlog: beheer, wachtwoord=StilleMolen38",
        tokens: &["StilleMolen38"],
    },
    SecretCase { id: "S111", lang: "nl", note: "pinautomaat beheer pincode 6639", tokens: &["6639"] },
    SecretCase { id: "S112", lang: "nl", note: "modem sim pin 2948", tokens: &["2948"] },
    SecretCase {
        id: "S113",
        lang: "nl",
        note: "Server 2\nWachtwoord: RegenJas_91\nVervangen in mei",
        tokens: &["RegenJas_91"],
    },
    SecretCase { id: "S114", lang: "nl", note: "beamer wachtwoord: BoekTas!45", tokens: &["BoekTas!45"] },
    SecretCase {
        id: "S115",
        lang: "nl",
        note: "geheime sleutel api: sec_nl_5566778899ccdd",
        tokens: &["sec_nl_5566778899ccdd"],
    },
    SecretCase {
        id: "S116", lang: "hi", note: "पासवर्ड: NeelaKamal!42", tokens: &["NeelaKamal!42"]
    },
    SecretCase {
        id: "S117", lang: "hi", note: "दुकान वाईफाई पासवर्ड: ChaiGaram88", tokens: &["ChaiGaram88"]
    },
    SecretCase {
        id: "S118", lang: "hi", note: "कंप्यूटर लैब पिन: 7492", tokens: &["7492"]
    },
    SecretCase {
        id: "S119",
        lang: "hi",
        note: "राउटर का पासवर्ड GharKiChhat99 है",
        tokens: &["GharKiChhat99"],
    },
    SecretCase {
        id: "S120", lang: "hi", note: "प्रिंटर एडमिन पिन कोड: 5183\nपेपर ट्रे A4", tokens: &["5183"]
    },
    SecretCase {
        id: "S121", lang: "hi", note: "बिलिंग पीसी admin / NayaDukaan55", tokens: &["NayaDukaan55"]
    },
    SecretCase {
        id: "S122",
        lang: "hi",
        note: "ऑफिस वाईफाई पासवड (typo): KitabMez_71",
        tokens: &["KitabMez_71"],
    },
    SecretCase {
        id: "S123",
        lang: "hi",
        note: "गेस्ट वाई-फाई: AanganHawa23\nपहली मंजिल",
        tokens: &["AanganHawa23"],
    },
    SecretCase {
        id: "S124",
        lang: "hi",
        note: "सर्वर लॉगिन:\nयूजर: ops\nपासवर्ड: BadalBarish#64\nरैक नंबर 3",
        tokens: &["BadalBarish#64"],
    },
    SecretCase {
        id: "S125", lang: "hi", note: "तिजोरी पिन 8361 है", tokens: &["8361"]
    },
    SecretCase {
        id: "S126", lang: "hi", note: "वाई-फाई पासवर्ड = SonaChandi19", tokens: &["SonaChandi19"]
    },
    SecretCase {
        id: "S127", lang: "hi", note: "स्मार्ट टीवी पिन: 2904", tokens: &["2904"]
    },
    SecretCase {
        id: "S128", lang: "hi", note: "कैमरा पासवर्ड: SurajMukhi!7", tokens: &["SurajMukhi!7"]
    },
    SecretCase {
        id: "S129", lang: "hi", note: "सिम कार्ड पिन कोड 6725", tokens: &["6725"]
    },
    SecretCase {
        id: "S130",
        lang: "hi",
        note: "एपीआई की: api_hi_9081726354",
        tokens: &["api_hi_9081726354"],
    },
    SecretCase {
        id: "S131", lang: "hi", note: "अलार्म पिन: 4816\nदरवाजे के पास", tokens: &["4816"]
    },
    SecretCase {
        id: "S132",
        lang: "hi",
        note: "राउटर लॉगिन पासवर्ड - PeelaPhool33",
        tokens: &["PeelaPhool33"],
    },
    SecretCase { id: "S133", lang: "zh", note: "密码：LanTian!88", tokens: &["LanTian!88"] },
    SecretCase {
        id: "S134", lang: "zh", note: "门店无线密码: BaiYunCafe99", tokens: &["BaiYunCafe99"]
    },
    SecretCase {
        id: "S135", lang: "zh", note: "机房交换机口令：HeiBanShu_52", tokens: &["HeiBanShu_52"]
    },
    SecretCase {
        id: "S136", lang: "zh", note: "路由器密码是 ShanFeng2026!", tokens: &["ShanFeng2026!"]
    },
    SecretCase { id: "S137", lang: "zh", note: "门禁PIN码：6492\n二楼东门", tokens: &["6492"] },
    SecretCase {
        id: "S138", lang: "zh", note: "收银台登录 admin / JinJuHua74", tokens: &["JinJuHua74"]
    },
    SecretCase {
        id: "S139", lang: "zh", note: "打印机管理员密码: DaYinJi#31", tokens: &["DaYinJi#31"]
    },
    SecretCase {
        id: "S140", lang: "zh", note: "访客Wi-Fi：ChaYeDan66\n客厅角落", tokens: &["ChaYeDan66"]
    },
    SecretCase {
        id: "S141",
        lang: "zh",
        note: "二层机柜\n用户名：netop\n密码：HongYeLin_47\n端口24上联",
        tokens: &["HongYeLin_47"],
    },
    SecretCase { id: "S142", lang: "zh", note: "POS机PIN: 3951", tokens: &["3951"] },
    SecretCase {
        id: "S143",
        lang: "zh",
        note: "密钥：sec_zh_1122334455aabb",
        tokens: &["sec_zh_1122334455aabb"],
    },
    SecretCase { id: "S144", lang: "zh", note: "摄像头口令=QingWa618", tokens: &["QingWa618"] },
    SecretCase { id: "S145", lang: "zh", note: "老师电脑PIN码 8027", tokens: &["8027"] },
    SecretCase {
        id: "S146",
        lang: "zh",
        note: "WIFI密码 ZhuLinXiaoWu44 请勿外传",
        tokens: &["ZhuLinXiaoWu44"],
    },
    SecretCase { id: "S147", lang: "zh", note: "保险箱密码：729403", tokens: &["729403"] },
    SecretCase { id: "S148", lang: "zh", note: "SIM卡PIN：4518", tokens: &["4518"] },
    SecretCase {
        id: "S149", lang: "zh", note: "NAS密码: ShuiHuLu!29\n4TB硬盘", tokens: &["ShuiHuLu!29"]
    },
    SecretCase {
        id: "S150",
        lang: "zh",
        note: "交换机密码：LvChaBei_93，明天记得改",
        tokens: &["LvChaBei_93"],
    },
];

const ORDINARY: &[OrdinaryCase] = &[
    OrdinaryCase { id: "O001", lang: "en", note: "PIN header 40" },
    OrdinaryCase { id: "O002", lang: "en", note: "Pin count: 24" },
    OrdinaryCase { id: "O003", lang: "en", note: "Code: 4711 see label" },
    OrdinaryCase { id: "O004", lang: "en", note: "Key size" },
    OrdinaryCase { id: "O005", lang: "es", note: "clave del mapa: edificio B" },
    OrdinaryCase { id: "O006", lang: "en", note: "sort_key: rack_u" },
    OrdinaryCase { id: "O007", lang: "en", note: "Front door: 2024" },
    OrdinaryCase { id: "O008", lang: "en", note: "Guest Wi-Fi: Floor2" },
    OrdinaryCase { id: "O009", lang: "fr", note: "cle du local technique sur le crochet 3" },
    OrdinaryCase { id: "O010", lang: "nl", note: "sleutel van het magazijn hangt aan haak 2" },
    OrdinaryCase { id: "O011", lang: "en", note: "use pin 3 on the header" },
    OrdinaryCase { id: "O012", lang: "en", note: "Article number: 482910-B" },
    OrdinaryCase { id: "O013", lang: "en", note: "Installed date: 2026-04-12" },
    OrdinaryCase { id: "O014", lang: "en", note: "Helpdesk telephone: +44 20 7946 0192" },
    OrdinaryCase { id: "O015", lang: "en", note: "Key size: 2048 bit RSA cert" },
    OrdinaryCase {
        id: "O016",
        lang: "en",
        note: "DB9 serial cable\npin 2 RX, pin 3 TX, pin 5 GND\ntested on port 1",
    },
    OrdinaryCase {
        id: "O017",
        lang: "en",
        note: "Room 204 projector\nInput: HDMI 1 / HDMI 2\nLamp hours: 412",
    },
    OrdinaryCase { id: "O018", lang: "en", note: "POS barcode scanner\nPart no: 99201-C\nShelf 4B" },
    OrdinaryCase {
        id: "O019",
        lang: "en",
        note: "Living room AP\nMounted on ceiling\nPoE from switch port 6",
    },
    OrdinaryCase {
        id: "O020",
        lang: "en",
        note: "Password policy requires 12 characters minimum, rotate every 90 days.",
    },
    OrdinaryCase { id: "O021", lang: "en", note: "Passwordless SSH enabled via hardware token only." },
    OrdinaryCase { id: "O022", lang: "en", note: "No password needed for public lobby display." },
    OrdinaryCase { id: "O023", lang: "en", note: "Ask IT desk to reset forgotten password on kiosk 2." },
    OrdinaryCase { id: "O024", lang: "en", note: "HTTP status code: 503 during lunch break backup" },
    OrdinaryCase { id: "O025", lang: "en", note: "Zip code: 90210 for west warehouse shipping" },
    OrdinaryCase { id: "O026", lang: "en", note: "Primary key: device_id, foreign key: rack_id" },
    OrdinaryCase { id: "O027", lang: "en", note: "sort_key = port_index in export table" },
    OrdinaryCase { id: "O028", lang: "en", note: "Spare house key on brass hook by kitchen door." },
    OrdinaryCase { id: "O029", lang: "en", note: "Rack key hangs inside reception cabinet." },
    OrdinaryCase { id: "O030", lang: "en", note: "8-pin modular jack T568B wiring" },
    OrdinaryCase { id: "O031", lang: "en", note: "Bent pin on slot 3, do not insert SFP." },
    OrdinaryCase { id: "O032", lang: "en", note: "Safety pin holds the paper feed cover latch." },
    OrdinaryCase { id: "O033", lang: "en", note: "Power: A / B redundant feeds, 230V" },
    OrdinaryCase { id: "O034", lang: "en", note: "Mode: read / write on shared volume" },
    OrdinaryCase { id: "O035", lang: "en", note: "Open / closed sensor on lab window" },
    OrdinaryCase { id: "O036", lang: "en", note: "Color code: RAL 7035 light grey cabinet" },
    OrdinaryCase { id: "O037", lang: "en", note: "Area code: 020, ext. 4410" },
    OrdinaryCase { id: "O038", lang: "en", note: "Call dad 555-0148 if printer jams" },
    OrdinaryCase { id: "O039", lang: "en", note: "SKU: K-4012, quantity 15 in stock" },
    OrdinaryCase {
        id: "O040",
        lang: "en",
        note: "Warranty valid until 2028-09-01\nSerial checked 2026-01-15",
    },
    OrdinaryCase {
        id: "O041",
        lang: "en",
        note: "Guest Wi-Fi: School-Open\nNo login page, throttled 10 Mbps",
    },
    OrdinaryCase { id: "O042", lang: "en", note: "Guest Wi-Fi: CafeVisitors\nVLAN 30 isolated" },
    OrdinaryCase {
        id: "O043",
        lang: "en",
        note: "GPIO header 40 pin layout\npin 1 is 3.3V\npin 6 is ground",
    },
    OrdinaryCase { id: "O044", lang: "en", note: "Admin: facilities team on 3rd floor" },
    OrdinaryCase { id: "O045", lang: "en", note: "Key takeaways from audit: label all patch cords." },
    OrdinaryCase { id: "O046", lang: "en", note: "Dress code: black polo shirt on Saturdays" },
    OrdinaryCase { id: "O047", lang: "en", note: "Room code: B-204 science wing" },
    OrdinaryCase { id: "O048", lang: "en", note: "Back door: 2025 painted white" },
    OrdinaryCase { id: "O049", lang: "en", note: "Key switch on front panel set to auto." },
    OrdinaryCase { id: "O050", lang: "en", note: "Enter key sticks on old terminal keyboard." },
    OrdinaryCase { id: "O051", lang: "de", note: "Artikelnummer: 77421-A\nLagerfach 12" },
    OrdinaryCase { id: "O052", lang: "de", note: "Telefon Empfang: +49 30 5550192" },
    OrdinaryCase { id: "O053", lang: "de", note: "Eingebaut am 14.03.2025\nGarantie bis 2028" },
    OrdinaryCase { id: "O054", lang: "de", note: "Haustür: 2024 neu gestrichen" },
    OrdinaryCase { id: "O055", lang: "de", note: "Schlüssellänge: 4096 Bit Zertifikat" },
    OrdinaryCase { id: "O056", lang: "de", note: "Schrankschlüssel hängt am Haken neben der Tür." },
    OrdinaryCase { id: "O057", lang: "de", note: "Postleitzahl 10115 auf dem Paketaufkleber" },
    OrdinaryCase { id: "O058", lang: "de", note: "Schlüsselweite 13 für die Wandhalterung" },
    OrdinaryCase { id: "O059", lang: "de", note: "Passwort vergessen? Bitte Ticket beim Service melden." },
    OrdinaryCase { id: "O060", lang: "de", note: "Kein Passwort nötig für den internen Zeitanzeiger." },
    OrdinaryCase { id: "O061", lang: "de", note: "Pin-Leiste 40-polig auf dem Bastelboard\nPin 4 ist 5V" },
    OrdinaryCase { id: "O062", lang: "de", note: "Bestellcode: 8831-04 für Etikettenrolle" },
    OrdinaryCase { id: "O063", lang: "de", note: "Gast-WLAN: Obergeschoss\nSteht am Regal" },
    OrdinaryCase { id: "O064", lang: "de", note: "Fehlercode 404 beim alten Druckserver" },
    OrdinaryCase { id: "O065", lang: "de", note: "Ein / Aus Schalter hinten rechts" },
    OrdinaryCase { id: "O066", lang: "de", note: "Stiftleiste Pin 7 ohne Kontakt, neu löten" },
    OrdinaryCase { id: "O067", lang: "de", note: "Farbcode RAL 9005 tiefschwarz" },
    OrdinaryCase { id: "O068", lang: "es", note: "clave primaria: id_dispositivo" },
    OrdinaryCase { id: "O069", lang: "es", note: "clave de ordenación: numero_puerto" },
    OrdinaryCase { id: "O070", lang: "es", note: "llave del almacén en el gancho azul" },
    OrdinaryCase { id: "O071", lang: "es", note: "código postal 28013 en etiqueta de envío" },
    OrdinaryCase { id: "O072", lang: "es", note: "Teléfono soporte: +34 91 555 0140" },
    OrdinaryCase { id: "O073", lang: "es", note: "Puerta principal: 2024 cambiada la cerradura" },
    OrdinaryCase { id: "O074", lang: "es", note: "Instalado el 2025-11-18\nRevisado por mantenimiento" },
    OrdinaryCase { id: "O075", lang: "es", note: "Artículo número 66219-M en estante 3" },
    OrdinaryCase { id: "O076", lang: "es", note: "Sin contraseña para la pantalla de bienvenida." },
    OrdinaryCase { id: "O077", lang: "es", note: "Usar pin 3 en el conector de 8 pines" },
    OrdinaryCase { id: "O078", lang: "es", note: "Wi-Fi invitados: PlantaBaja\nSolo de día" },
    OrdinaryCase { id: "O079", lang: "es", note: "Tamaño de clave: 256 bits ECDSA" },
    OrdinaryCase { id: "O080", lang: "es", note: "Código de barras: 4006381333931" },
    OrdinaryCase { id: "O081", lang: "es", note: "clave del mapa = nombre_rack" },
    OrdinaryCase { id: "O082", lang: "es", note: "Entrada / salida de audio 3.5mm" },
    OrdinaryCase { id: "O083", lang: "es", note: "La política pide cambiar la contraseña cada 6 meses." },
    OrdinaryCase { id: "O084", lang: "fr", note: "clé de l'armoire accrochée à gauche" },
    OrdinaryCase { id: "O085", lang: "fr", note: "cle de 10 pour serrer le support mural" },
    OrdinaryCase { id: "O086", lang: "fr", note: "Téléphone accueil: +33 1 55 50 12 34" },
    OrdinaryCase { id: "O087", lang: "fr", note: "Code postal: 75005 pour livraison papeterie" },
    OrdinaryCase { id: "O088", lang: "fr", note: "Porte d'entrée: 2024 peinture neuve" },
    OrdinaryCase { id: "O089", lang: "fr", note: "Taille de clé: 2048 bits" },
    OrdinaryCase { id: "O090", lang: "fr", note: "Référence article: 33410-FR" },
    OrdinaryCase { id: "O091", lang: "fr", note: "Mis en service le 05/06/2025\nBaie A niveau 2" },
    OrdinaryCase { id: "O092", lang: "fr", note: "Pas de mot de passe sur la borne du hall." },
    OrdinaryCase { id: "O093", lang: "fr", note: "Wi-Fi invités: Etage2\nRouteur blanc" },
    OrdinaryCase { id: "O094", lang: "fr", note: "Broche pin 4 sur le connecteur série" },
    OrdinaryCase { id: "O095", lang: "fr", note: "Code barre: 3760123456789" },
    OrdinaryCase { id: "O096", lang: "fr", note: "Clé primaire: id_cable dans le tableau" },
    OrdinaryCase { id: "O097", lang: "fr", note: "Marche / arrêt sur le côté droit" },
    OrdinaryCase { id: "O098", lang: "fr", note: "Code erreur 502 après coupure courant" },
    OrdinaryCase {
        id: "O099",
        lang: "fr",
        note: "Demander au support de réinitialiser le mot de passe oublié.",
    },
    OrdinaryCase { id: "O100", lang: "nl", note: "sleutel kastje receptie aan het rode label" },
    OrdinaryCase { id: "O101", lang: "nl", note: "steeksleutel 13 voor beugel" },
    OrdinaryCase { id: "O102", lang: "nl", note: "Telefoon receptie: +31 20 555 0199" },
    OrdinaryCase { id: "O103", lang: "nl", note: "Postcode 1012AB op de doos" },
    OrdinaryCase { id: "O104", lang: "nl", note: "Voordeur: 2024 nieuwe bel geplaatst" },
    OrdinaryCase { id: "O105", lang: "nl", note: "Sleutellengte: 2048 bit" },
    OrdinaryCase { id: "O106", lang: "nl", note: "Artikelnummer: 55102-NL" },
    OrdinaryCase { id: "O107", lang: "nl", note: "Geplaatst op 22-08-2025\nPatchpaneel B" },
    OrdinaryCase { id: "O108", lang: "nl", note: "Geen wachtwoord nodig voor gastenscherm." },
    OrdinaryCase { id: "O109", lang: "nl", note: "Gast-wifi: Verdieping2\nGeen kabel nodig" },
    OrdinaryCase { id: "O110", lang: "nl", note: "Pin 1 en pin 2 op de header zijn voeding." },
    OrdinaryCase { id: "O111", lang: "nl", note: "Foutcode: 404 op kassasysteem" },
    OrdinaryCase { id: "O112", lang: "nl", note: "Primaire sleutel in tabel: apparaat_id" },
    OrdinaryCase { id: "O113", lang: "nl", note: "Aan / uit knop bovenop" },
    OrdinaryCase { id: "O114", lang: "nl", note: "Wachtwoordbeleid: minstens 14 tekens" },
    OrdinaryCase { id: "O115", lang: "nl", note: "Code: 4711 zie sticker op zijkant" },
    OrdinaryCase {
        id: "O116", lang: "hi", note: "कमरे की चाबी हुक 3 पर टंगी है"
    },
    OrdinaryCase { id: "O117", lang: "hi", note: "सहायता फोन नंबर: 011-5550192" },
    OrdinaryCase { id: "O118", lang: "hi", note: "पिन कोड: 110001 डाक पता" },
    OrdinaryCase {
        id: "O119", lang: "hi", note: "मुख्य दरवाजा: 2024 में मरम्मत हुई"
    },
    OrdinaryCase {
        id: "O120", lang: "hi", note: "स्थापना तिथि: 2025-07-19\nमंजिल 2"
    },
    OrdinaryCase {
        id: "O121", lang: "hi", note: "सामान संख्या: ART-9082\nशेल्फ 5"
    },
    OrdinaryCase {
        id: "O122", lang: "hi", note: "हेडर पर पिन 3 इस्तेमाल करें"
    },
    OrdinaryCase {
        id: "O123", lang: "hi", note: "सार्वजनिक स्क्रीन पर कोई पासवर्ड नहीं है।"
    },
    OrdinaryCase {
        id: "O124", lang: "hi", note: "गेस्ट वाई-फाई: दूसरी मंजिल\nखिड़की के पास"
    },
    OrdinaryCase { id: "O125", lang: "hi", note: "त्रुटि कोड 503 जांचें" },
    OrdinaryCase {
        id: "O126", lang: "hi", note: "चालू / बंद स्विच पीछे है"
    },
    OrdinaryCase {
        id: "O127", lang: "hi", note: "रंग कोड: पीला केबल पोर्ट 8 में"
    },
    OrdinaryCase { id: "O128", lang: "hi", note: "कुंजी आकार: 2048 बिट" },
    OrdinaryCase {
        id: "O129", lang: "hi", note: "तालिका की प्राथमिक कुंजी device_id है"
    },
    OrdinaryCase { id: "O130", lang: "hi", note: "कनेक्टर पिन संख्या: 24" },
    OrdinaryCase {
        id: "O131", lang: "hi", note: "पासवर्ड भूल जाने पर आईटी डेस्क से पूछें"
    },
    OrdinaryCase {
        id: "O132", lang: "hi", note: "रैक की चाबी रिसेप्शन दराज में है"
    },
    OrdinaryCase { id: "O133", lang: "zh", note: "排针40针接口，使用第3针" },
    OrdinaryCase { id: "O134", lang: "zh", note: "货号：ART-4711 见标签" },
    OrdinaryCase { id: "O135", lang: "zh", note: "邮政编码：100084 学校收发室" },
    OrdinaryCase { id: "O136", lang: "zh", note: "前门：2024年更换门框" },
    OrdinaryCase { id: "O137", lang: "zh", note: "安装日期：2026-02-14\n三楼东侧" },
    OrdinaryCase { id: "O138", lang: "zh", note: "服务电话：010-5550188" },
    OrdinaryCase { id: "O139", lang: "zh", note: "机柜钥匙挂在门卫室3号钩上" },
    OrdinaryCase { id: "O140", lang: "zh", note: "密钥长度：2048位证书" },
    OrdinaryCase { id: "O141", lang: "zh", note: "访客Wi-Fi：二楼走廊\n只开白天" },
    OrdinaryCase { id: "O142", lang: "zh", note: "公共大屏不需要密码" },
    OrdinaryCase { id: "O143", lang: "zh", note: "错误代码：404 页面未找到" },
    OrdinaryCase { id: "O144", lang: "zh", note: "主键：device_id，排序键：sort_key" },
    OrdinaryCase { id: "O145", lang: "zh", note: "密码策略要求每90天更新一次" },
    OrdinaryCase { id: "O146", lang: "zh", note: "电源开关：开 / 关 在背面" },
    OrdinaryCase { id: "O147", lang: "zh", note: "条形码 6901234567890" },
    OrdinaryCase { id: "O148", lang: "zh", note: "引脚数量：24个" },
    OrdinaryCase { id: "O149", lang: "zh", note: "忘记密码请联系信息中心重置" },
    OrdinaryCase { id: "O150", lang: "zh", note: "型号：SW-24P\n端口1至24千兆\n保修至2029年" },
];

fn batch_doc(notes: &[(&str, &str)]) -> Document {
    let mut doc = Document::new("CheckE");
    let layer = doc.layers.at(0).unwrap().id.clone();
    let mut add = |id: &str, kind: DeviceType, x: f64, y: f64, note: Option<&str>| {
        let mut dev = Device::new(kind, x, y, layer.clone());
        dev.id = id.into();
        dev.name = id.into();
        dev.notes = note.map(str::to_owned);
        doc.devices.insert(dev);
    };
    add("isp", DeviceType::Isp, 0., 0., None);
    add("gw", DeviceType::Router, 120., 0., None);
    add("sw", DeviceType::Switch, 240., 0., None);
    let mut connect = |id: &str, a: &str, b: &str| {
        let mut link = Link::new(a.into(), b.into(), layer.clone());
        link.id = id.into();
        doc.links.insert(link);
    };
    connect("l-isp", "isp", "gw");
    connect("l-gw", "gw", "sw");
    for (idx, (id, note)) in notes.iter().enumerate() {
        add(id, DeviceType::EndUser, 360., (idx as f64) * 80., Some(note));
        connect(&format!("l-{id}"), "sw", id);
    }
    doc
}

fn parse_csv_notes(csv_text: &str) -> Vec<(String, String)> {
    let mut rows: Vec<Vec<String>> = vec![Vec::new()];
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = csv_text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cur.push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => {
                rows.last_mut().unwrap().push(std::mem::take(&mut cur));
            }
            '\r' if !quoted => {}
            '\n' if !quoted => {
                rows.last_mut().unwrap().push(std::mem::take(&mut cur));
                rows.push(Vec::new());
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() || !rows.last().unwrap().is_empty() {
        rows.last_mut().unwrap().push(cur);
    }
    let header = &rows[0];
    let name_idx = header.iter().position(|h| h == "name").unwrap();
    let notes_idx = header.iter().position(|h| h == "notes").unwrap();
    rows.iter()
        .skip(1)
        .filter(|r| r.len() > notes_idx)
        .map(|r| (r[name_idx].clone(), r[notes_idx].clone()))
        .collect()
}

fn sheet_texts(doc: &Document) -> String {
    let opts = SheetOptions { paper: Paper::A3, ..SheetOptions::default() };
    let svg = String::from_utf8(onesheet::svg(doc, &opts).bytes).unwrap();
    strip_tags(&svg)
}

fn unzip(export: &Export) -> Vec<(String, Vec<u8>)> {
    let mut zip = zip::ZipArchive::new(Cursor::new(&export.bytes)).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut file = zip.by_index(i).unwrap();
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).unwrap();
            (file.name().unwrap().into_owned(), bytes)
        })
        .collect()
}

fn strip_tags(markup: &str) -> String {
    let mut out = String::new();
    let mut in_style = false;
    let mut in_tag = false;
    let lower = markup.to_lowercase();
    let bytes = markup.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if lower[i..].starts_with("<style") {
            in_style = true;
        } else if lower[i..].starts_with("</style>") {
            in_style = false;
            i += 8;
            continue;
        }
        let ch = markup[i..].chars().next().unwrap();
        if ch == '<' {
            in_tag = true;
        } else if ch == '>' {
            in_tag = false;
            out.push(' ');
        } else if !in_tag && !in_style {
            out.push(ch);
        }
        i += ch.len_utf8();
    }
    out
}

fn doc_html_text(doc: &Document) -> String {
    let html = String::from_utf8(document::html(doc, &DiagramOptions::default()).bytes).unwrap();
    strip_tags(&html)
}

#[test]
fn check_e_audit_report() {
    let mut secret_leaks = Vec::new();
    let mut multiline_secrets = Vec::new();
    for chunk in SECRETS.chunks(5) {
        let pairs: Vec<(&str, &str)> = chunk.iter().map(|c| (c.id, c.note)).collect();
        let raw = batch_doc(&pairs);
        let clean = raw.without_secrets(Care::Strict);

        let csv_text = String::from_utf8(csv::inventory(&clean, &Scope::Whole).bytes).unwrap();
        let csv_rows = parse_csv_notes(&csv_text);
        let typed_text = typed::write(&clean);
        let sheet_text = sheet_texts(&clean);
        let html_text = doc_html_text(&clean);
        let md_text = String::from_utf8(document::markdown(&clean, "2026-01-02").bytes).unwrap();
        let pkg = package::handoff(
            &clean,
            &PackageOptions { scale: 0.1, configs: false, ..PackageOptions::default() },
        )
        .unwrap();
        let pkg_files = unzip(&pkg);
        let pkg_doc = {
            let bytes = &pkg_files.iter().find(|f| f.0 == "project.nexmap").unwrap().1;
            load(bytes).unwrap().document
        };
        let pkg_csv =
            String::from_utf8(pkg_files.iter().find(|f| f.0 == "inventory.csv").unwrap().1.clone()).unwrap();
        let pkg_csv_rows = parse_csv_notes(&pkg_csv);
        let pkg_html = {
            let bytes = &pkg_files.iter().find(|f| f.0 == "documentation.html").unwrap().1;
            let s = String::from_utf8_lossy(bytes);
            s.into_owned()
        };

        for case in chunk {
            let clean_note = clean.devices.get(case.id).unwrap().notes.clone().unwrap_or_default();
            let csv_note =
                csv_rows.iter().find(|(n, _)| n == case.id).map(|(_, v)| v.clone()).unwrap_or_default();
            let pkg_note = pkg_doc.devices.get(case.id).unwrap().notes.clone().unwrap_or_default();
            let pkg_csv_note =
                pkg_csv_rows.iter().find(|(n, _)| n == case.id).map(|(_, v)| v.clone()).unwrap_or_default();
            let typed_line = typed_text
                .lines()
                .filter(|l| l.trim_start().starts_with(case.id))
                .collect::<Vec<_>>()
                .join("\n");

            let mut where_leaked = Vec::new();
            for tok in case.tokens {
                if clean_note.contains(tok) {
                    where_leaked.push(format!("clean_note({tok})"));
                }
                if csv_note.contains(tok) {
                    where_leaked.push(format!("csv({tok})"));
                }
                if typed_line.contains(tok) {
                    where_leaked.push(format!("typed({tok})"));
                }
                if sheet_text.contains(tok) {
                    where_leaked.push(format!("sheet({tok})"));
                }
                if html_text.contains(tok) {
                    where_leaked.push(format!("doc_html({tok})"));
                }
                if md_text.contains(tok) {
                    where_leaked.push(format!("doc_md({tok})"));
                }
                if pkg_note.contains(tok) {
                    where_leaked.push(format!("pkg_json({tok})"));
                }
                if pkg_csv_note.contains(tok) {
                    where_leaked.push(format!("pkg_csv({tok})"));
                }
                if pkg_html.contains(tok) && clean_note.contains(tok) {
                    where_leaked.push(format!("pkg_html({tok})"));
                }
            }
            if case.note.contains('\n') {
                multiline_secrets.push((case.id, case.lang, case.note, clean_note.clone()));
            }
            if !where_leaked.is_empty() {
                secret_leaks.push((case.id, case.lang, case.note, clean_note, where_leaked));
            }
        }
    }

    let mut ordinary_emptied = Vec::new();
    let mut ordinary_cut = Vec::new();
    let mut export_diffs = Vec::new();
    for chunk in ORDINARY.chunks(5) {
        let pairs: Vec<(&str, &str)> = chunk.iter().map(|c| (c.id, c.note)).collect();
        let raw = batch_doc(&pairs);
        let clean = raw.without_secrets(Care::Strict);

        let raw_csv = parse_csv_notes(&String::from_utf8(csv::inventory(&raw, &Scope::Whole).bytes).unwrap());
        let clean_csv =
            parse_csv_notes(&String::from_utf8(csv::inventory(&clean, &Scope::Whole).bytes).unwrap());
        let raw_typed = typed::write(&raw);
        let clean_typed = typed::write(&clean);
        let raw_sheet = sheet_texts(&raw);
        let clean_sheet = sheet_texts(&clean);
        let raw_html = doc_html_text(&raw);
        let clean_html = doc_html_text(&clean);
        let raw_pkg = package::handoff(
            &raw,
            &PackageOptions { scale: 0.1, configs: false, ..PackageOptions::default() },
        )
        .unwrap();
        let clean_pkg = package::handoff(
            &clean,
            &PackageOptions { scale: 0.1, configs: false, ..PackageOptions::default() },
        )
        .unwrap();
        let raw_pkg_files = unzip(&raw_pkg);
        let clean_pkg_files = unzip(&clean_pkg);
        let raw_pkg_doc =
            load(&raw_pkg_files.iter().find(|f| f.0 == "project.nexmap").unwrap().1).unwrap().document;
        let clean_pkg_doc =
            load(&clean_pkg_files.iter().find(|f| f.0 == "project.nexmap").unwrap().1).unwrap().document;

        if raw_sheet != clean_sheet || raw_html != clean_html || raw_typed != clean_typed {
            let ids: Vec<_> = chunk.iter().map(|c| c.id).collect();
            export_diffs.push((
                ids,
                raw_sheet != clean_sheet,
                raw_html != clean_html,
                raw_typed != clean_typed,
            ));
        }

        for case in chunk {
            let clean_note = clean.devices.get(case.id).unwrap().notes.clone().unwrap_or_default();
            let raw_csv_n = raw_csv.iter().find(|(n, _)| n == case.id).unwrap().1.clone();
            let clean_csv_n = clean_csv.iter().find(|(n, _)| n == case.id).unwrap().1.clone();
            let pkg_note = clean_pkg_doc.devices.get(case.id).unwrap().notes.clone().unwrap_or_default();
            let raw_pkg_note = raw_pkg_doc.devices.get(case.id).unwrap().notes.clone().unwrap_or_default();

            if clean_note.trim().is_empty() {
                ordinary_emptied.push((case.id, case.lang, case.note, clean_note.clone()));
            } else if clean_note != case.note {
                ordinary_cut.push((case.id, case.lang, case.note, clean_note.clone()));
            } else {
                assert_eq!(raw_csv_n, clean_csv_n, "csv note changed for {}", case.id);
                assert_eq!(raw_pkg_note, pkg_note, "pkg note changed for {}", case.id);
            }
        }
    }

    println!("=== CHECK E SUMMARY ===");
    println!("SECRETS_TOTAL={}", SECRETS.len());
    println!("SECRETS_LEAKED={}", secret_leaks.len());
    for (id, lang, note, clean_note, where_leaked) in &secret_leaks {
        println!(
            "LEAK | {id} | {lang} | orig={note:?} | clean={clean_note:?} | where={}",
            where_leaked.join(",")
        );
    }
    println!("ORDINARY_TOTAL={}", ORDINARY.len());
    println!("ORDINARY_EMPTIED={}", ordinary_emptied.len());
    for (id, lang, note, clean_note) in &ordinary_emptied {
        println!("EMPTIED | {id} | {lang} | orig={note:?} | clean={clean_note:?}");
    }
    println!("ORDINARY_CUT={}", ordinary_cut.len());
    for (id, lang, note, clean_note) in &ordinary_cut {
        println!("CUT | {id} | {lang} | orig={note:?} | clean={clean_note:?}");
    }
    println!("EXPORT_DIFF_CHUNKS={:?}", export_diffs);
    println!("=== MULTILINE SECRETS ({}) ===", multiline_secrets.len());
    for (id, lang, orig, clean) in &multiline_secrets {
        println!("ML | {id} | {lang} | orig={orig:?} | clean={clean:?}");
    }

    // Lock in every secret currently caught (108 of 150) and every ordinary note currently intact (140 of 150).
    const KNOWN_LEAKS: &[&str] = &[
        "S002", "S004", "S016", "S019", "S024", "S034", "S042", "S049", "S055", "S057", "S058", "S064",
        "S067", "S074", "S076", "S077", "S078", "S082", "S090", "S091", "S092", "S095", "S097", "S099",
        "S101", "S103", "S104", "S106", "S107", "S111", "S112", "S115", "S119", "S120", "S122", "S125",
        "S129", "S132", "S136", "S140", "S145", "S146",
    ];
    const KNOWN_EMPTIED: &[&str] = &["O007", "O008", "O048", "O059", "O068", "O069", "O080", "O081", "O095"];
    const KNOWN_CUT: &[&str] = &["O109"];

    let new_leaks: Vec<_> = secret_leaks.iter().filter(|(id, ..)| !KNOWN_LEAKS.contains(id)).collect();
    assert!(new_leaks.is_empty(), "Unexpected secret leaks: {new_leaks:?}");

    let new_emptied: Vec<_> =
        ordinary_emptied.iter().filter(|(id, ..)| !KNOWN_EMPTIED.contains(id)).collect();
    assert!(new_emptied.is_empty(), "Unexpected ordinary notes emptied: {new_emptied:?}");

    let new_cut: Vec<_> = ordinary_cut.iter().filter(|(id, ..)| !KNOWN_CUT.contains(id)).collect();
    assert!(new_cut.is_empty(), "Unexpected ordinary notes cut: {new_cut:?}");

    for (id, expected_kept) in [
        ("S006", &["Plugged into port 4.", "Call desk 204 if offline."][..]),
        ("S007", &["Till 2 drawer", "Receipt roll size 80mm"]),
        ("S010", &["PORT=5432"]),
        ("S025", &["Switch rack B", "Uplink on port 24"]),
        ("S046", &["Line A ok.", "Line C ok."]),
        ("S066", &["Zugangsdaten Switch:", "Benutzer: netadm", "Rack 1 HE 4"]),
        ("S124", &["सर्वर लॉगिन:", "यूजर: ops", "रैक नंबर 3"]),
        ("S141", &["二层机柜", "用户名：netop", "端口24上联"]),
    ] {
        let (_, _, _, clean) = multiline_secrets.iter().find(|(mid, ..)| *mid == id).unwrap();
        for line in expected_kept {
            assert!(clean.contains(line), "{id} lost line {line:?}: {clean:?}");
        }
    }
}
