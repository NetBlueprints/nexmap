//! What a line says beyond what was made of it.

use super::{AMPS, HEIGHT, Line, PORTS, THREE_PHASE, VOLTS, cells, fitting, plain, watt_spans};

/// Words that say what kind of gear it is, or nothing more than that it is gear. In the singular.
const KNOWN: &str = "a an the and or of for with in to by x item unit device rack rackmount rackmounted mount \
    mounted port u ru slot bay outlet socket way drive channel phase ph automatic transfer switch ats finger \
    wire duct lacing lacer bar external battery pack module rectifier breaker fuse panel fan tray packet \
    broker media converter time server nvr dvr video recorder waf web application app firewall sd wan sdwan \
    dslam olt cable manager management mgr mgmt organiser organizer horizontal vertical patch angled fibre \
    fiber lc sc mpo vented blank blanking filler brush shelf shelve sliding pdu power strip distribution full \
    half height ups uninterruptible supply psu kvm console terminal fw ngfw utm load balancer adc wireless lan \
    controller wlc router gateway blade chassi tape lto nas san storage disk array core spine leaf 10g 25g \
    40g 100g 10gb 10gbe 10gbit gpu hypervisor compute node host";

fn is_known(word: &str, label: &str) -> bool {
    let word = plain(word);
    // The width every rack has.
    if word.starts_with("19\"") || word == "19-inch" {
        return true;
    }
    // "3000VA" says the same as "3 kVA".
    let kilos = word.strip_suffix("000va").or_else(|| word.strip_suffix("kva"));
    if kilos.is_some_and(|k| label.contains(&format!(" {k} kva"))) {
        return true;
    }
    let mut parts = word.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty());
    parts.all(|part| {
        let one = part.strip_suffix('s');
        let one_es = part.strip_suffix("es");
        let matches = |w: &str| w == part || one == Some(w) || one_es == Some(w);
        KNOWN.split_whitespace().any(matches) || label.split(|c: char| !c.is_alphanumeric()).any(matches)
    })
}

/// What nothing was made of: words among those that name the gear, and whole cells beside them.
pub(super) fn words(name: &str, beside: &[String], line: &Line) -> Vec<String> {
    let Some(gear) = line.gear else { return Vec::new() };
    let label = plain(&line.label);
    let mut out = Vec::new();
    for (i, text) in std::iter::once(name).chain(beside.iter().map(String::as_str)).enumerate() {
        // Figures that were taken, each only where it says the same as the gear.
        let mut left = PORTS.replace_all(text, |c: &regex::Captures| {
            if c[1].parse().is_ok_and(|n| fitting::has_ports(gear, n)) {
                " ".to_owned()
            } else {
                c[0].to_owned()
            }
        });
        if gear.key.starts_with("pdu") {
            left = fitting::OUTLETS
                .replace_all(&left, |c: &regex::Captures| {
                    if c[1].parse().is_ok_and(|n| fitting::has_ports(gear, n)) {
                        " ".to_owned()
                    } else {
                        c[0].to_owned()
                    }
                })
                .into_owned()
                .into();
        }
        if gear.key.starts_with("nas") {
            left = fitting::BAYS
                .replace_all(&left, |c: &regex::Captures| {
                    if c[1].parse().is_ok_and(|n| fitting::has_bays(gear, n)) {
                        " ".to_owned()
                    } else {
                        c[0].to_owned()
                    }
                })
                .into_owned()
                .into();
        }
        let mut take = |pattern: &regex::Regex| left = pattern.replace_all(&left, " ").into_owned().into();
        if HEIGHT.captures(text).is_some_and(|c| c[1].parse() == Ok(line.span)) {
            take(&HEIGHT);
        }
        // "10000 VA" and "10.0kVA" say the same as "10 kVA".
        if fitting::kva(text).is_some_and(|own| fitting::kva(&line.label) == Some(own)) {
            take(&fitting::VA);
        }
        if line.rating.is_some() {
            [&*THREE_PHASE, &*AMPS, &*VOLTS].into_iter().for_each(&mut take);
        }
        if line.output_watts.is_some() {
            let mut stripped = left.into_owned();
            for (span, _) in watt_spans(&stripped).into_iter().rev() {
                stripped.replace_range(span, " ");
            }
            left = stripped.into();
        }
        let words: Vec<&str> = left.split([' ', '\t', ';', '|']).filter(|w| !w.is_empty()).collect();
        // "Patch panel, 24" gives its ports. A cell with only a number in it does not.
        let is_ports = |w: &str| w.parse().is_ok_and(|n| fitting::has_ports(gear, n));
        // An "x" is a times sign beside a number, and says something of its own without one.
        let is_mark = |w: &str| w.eq_ignore_ascii_case("x") && !is_times(text);
        let is_unknown = |w: &&str| {
            w.contains(char::is_alphanumeric) && (is_mark(w) || !is_known(w, &label)) && !is_ports(w)
        };
        if i > 0 {
            if cells::count(text).is_some() || words.iter().any(is_unknown) {
                out.push(trim(text));
            }
            continue;
        }
        let runs = words.split(|w| !is_unknown(w)).filter(|run| !run.is_empty());
        out.extend(runs.map(|run| trim(&run.join(" "))));
    }
    out
}

/// Whether an "x" stands for times: after a figure, or before a number. In "X 24-port switch" it
/// is a word.
fn is_times(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    let digit = |c: char| c.is_ascii_digit();
    let is_number = |w: &str| w.trim_end_matches([',', ';', '.']).chars().all(digit) && w.starts_with(digit);
    (0..words.len()).filter(|&i| words[i].eq_ignore_ascii_case("x")).any(|i| {
        i > 0 && words[i - 1].starts_with(digit) || words.get(i + 1).is_some_and(|next| is_number(next))
    })
}

fn trim(text: &str) -> String {
    text.trim_matches(|c: char| c.is_whitespace() || ",;:".contains(c)).to_owned()
}
