//! Reading the catalogue that is built in.

use std::{collections::HashMap, sync::LazyLock};

use nexmap_model::Protocol;

const TEXT: &str = include_str!("../catalogue.txt");

macro_rules! words {
    ($(#[$meta:meta])* $name:ident { $($variant:ident = $slug:literal, $label:literal;)* }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum $name { $($variant),* }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),*];

            pub fn slug(self) -> &'static str {
                match self { $(Self::$variant => $slug),* }
            }

            /// As it is shown.
            pub fn label(self) -> &'static str {
                match self { $(Self::$variant => $label),* }
            }

            pub fn find(slug: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|g| g.slug() == slug)
            }
        }
    };
}

words! {
    /// What a service is for, broadly. Files keep the slug, so it never changes.
    Group {
        Machines = "machines-virtual", "Virtual machines";
        Containers = "containers", "Containers";
        Network = "network", "Network";
        Names = "names", "Names and addresses";
        Web = "web-front", "Websites and proxies";
        Identity = "identity", "Accounts and sign-in";
        Storage = "storage", "Storage";
        Backup = "backup", "Backup";
        Media = "media", "Films, music and books";
        Files = "photos-files", "Photos and files";
        Home = "home", "Home";
        Monitoring = "monitoring", "Monitoring";
        Databases = "databases", "Databases";
        Messaging = "messaging", "Mail and messages";
        Development = "development", "Development";
        Office = "office-work", "Office work";
        Security = "security", "Security";
        Voice = "voice", "Telephones and meetings";
        Games = "games", "Games";
        Ai = "ai", "AI";
        Other = "other", "Other";
    }
}

words! {
    /// How a service usually runs.
    How {
        Program = "program", "Program";
        Container = "container", "Container";
        System = "system", "System of its own";
        Role = "role", "Part of the system";
        Cloud = "cloud", "On the internet";
    }
}

/// A port that a service usually answers on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Port {
    pub first: u16,
    /// The last of a range, or the same.
    pub last: u16,
    pub protocol: Protocol,
    /// What it is for.
    pub what: &'static str,
}

/// What a service usually needs. Any one of these will do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Need {
    /// Slugs. A general one, such as `database`, stands for every kind of it.
    pub any_of: Vec<&'static str>,
    /// It does less without, but goes on.
    pub optional: bool,
}

/// A kind of service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kind {
    /// Never changes, because files hold it.
    pub slug: &'static str,
    /// As its makers spell it.
    pub name: &'static str,
    /// What else people type.
    pub also: Vec<&'static str>,
    pub group: Group,
    /// One plain sentence.
    pub what: &'static str,
    /// The general kinds that it is one of.
    pub is: Vec<&'static str>,
    pub ports: Vec<Port>,
    pub needs: Vec<Need>,
    /// The usual way first.
    pub runs: Vec<How>,
}

static KINDS: LazyLock<Vec<Kind>> = LazyLock::new(|| read(TEXT).0);
static BY_SLUG: LazyLock<HashMap<&'static str, usize>> =
    LazyLock::new(|| KINDS.iter().enumerate().map(|(i, k)| (k.slug, i)).collect());

/// Every kind, by group.
pub fn all() -> &'static [Kind] {
    &KINDS
}

pub fn find(slug: &str) -> Option<&'static Kind> {
    KINDS.get(*BY_SLUG.get(slug)?)
}

/// Small letters and digits only, as `home_assistant` and `homeassistant` are the same.
fn plain(text: &str) -> String {
    text.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

/// The kind that a container image is of, by its name: `postgres`, `linuxserver/jellyfin` or
/// `ghcr.io/goauthentik/server`. Only when there is no doubt.
pub fn of_image(image: &str) -> Option<&'static Kind> {
    static NAMES: LazyLock<HashMap<String, Option<usize>>> = LazyLock::new(|| {
        // A slug or a name wins over what else people type, which several may share.
        let mut names: HashMap<String, Option<usize>> = HashMap::new();
        for (i, kind) in KINDS.iter().enumerate() {
            for name in kind.also.iter().map(|a| plain(a)) {
                let seen = names.entry(name).or_insert(Some(i));
                if *seen != Some(i) {
                    *seen = None;
                }
            }
        }
        for (i, kind) in KINDS.iter().enumerate() {
            names.insert(plain(kind.name), Some(i));
            names.insert(plain(kind.slug), Some(i));
        }
        names
    });
    // Words that say nothing about what is in an image.
    const EMPTY: [&str; 14] = [
        "server",
        "app",
        "web",
        "api",
        "core",
        "proxy",
        "db",
        "database",
        "cache",
        "container",
        "files",
        "docker",
        "library",
        "photos",
    ];
    let path = image.split('@').next().unwrap_or_default();
    let mut parts: Vec<&str> = path.split('/').collect();
    // The first is where it is fetched from when it has a dot or a port.
    if parts.len() > 1 && parts.first().is_some_and(|p| p.contains(['.', ':']) || *p == "localhost") {
        parts.remove(0);
    }
    for (n, part) in parts.iter().rev().enumerate() {
        let part = part.split(':').next().unwrap_or_default().to_ascii_lowercase();
        let bare =
            ["-server", "_server", "-ce", "-docker", "-oss"].iter().find_map(|end| part.strip_suffix(end));
        for name in [Some(part.as_str()), bare].into_iter().flatten() {
            if EMPTY.contains(&name) || (n > 0 && name == "linuxserver") {
                continue;
            }
            if let Some(Some(at)) = NAMES.get(&plain(name)) {
                return KINDS.get(*at);
            }
        }
        // `immich-machine-learning` is no Immich, though it comes from there.
        if !EMPTY.contains(&part.as_str()) {
            return None;
        }
    }
    None
}

fn port(text: &'static str) -> Option<Port> {
    let (numbers, what) = text.split_once(' ')?;
    let (numbers, protocol) = numbers.split_once('/')?;
    let (first, last) = numbers.split_once('-').unwrap_or((numbers, numbers));
    let (first, last) = (first.parse().ok()?, last.parse().ok()?);
    let protocol = Protocol::from(protocol);
    let sound = first > 0 && first <= last && Protocol::ALL.contains(&protocol) && !what.trim().is_empty();
    sound.then(|| Port { first, last, protocol, what: what.trim() })
}

/// The kinds in a text, and the lines that could not be read.
fn read(text: &'static str) -> (Vec<Kind>, Vec<String>) {
    let mut kinds: Vec<Kind> = Vec::new();
    let mut odd = Vec::new();
    let mut group = Group::Other;
    for (number, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut say = || odd.push(format!("line {}: {line}", number + 1));
        if let Some(slug) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            kinds.push(Kind {
                slug,
                name: slug,
                also: Vec::new(),
                group,
                what: "",
                is: Vec::new(),
                ports: Vec::new(),
                needs: Vec::new(),
                runs: Vec::new(),
            });
            continue;
        }
        let Some((field, value)) = line.split_once('=').map(|(f, v)| (f.trim(), v.trim())) else {
            say();
            continue;
        };
        if field == "group" {
            match Group::find(value) {
                Some(found) => group = found,
                None => say(),
            }
            continue;
        }
        let Some(kind) = kinds.last_mut() else {
            say();
            continue;
        };
        let list = |by: char| value.split(by).map(str::trim).filter(|w| !w.is_empty());
        match field {
            "name" => kind.name = value,
            "what" => kind.what = value,
            "also" => kind.also.extend(list(',')),
            "is" => kind.is.extend(list(',')),
            "port" => match port(value) {
                Some(port) => kind.ports.push(port),
                None => say(),
            },
            "needs" | "likes" => {
                kind.needs.push(Need { any_of: list('|').collect(), optional: field == "likes" });
            }
            "runs" => {
                let read: Vec<_> = list(',').map(How::find).collect();
                if read.contains(&None) {
                    say();
                }
                kind.runs.extend(read.into_iter().flatten());
            }
            _ => say(),
        }
    }
    (kinds, odd)
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet, HashSet};

    use super::*;

    #[test]
    fn every_line_of_the_catalogue_is_read() {
        let (kinds, odd) = read(TEXT);
        assert_eq!(odd, Vec::<String>::new());
        assert!(kinds.len() >= 200);
        let mut seen = HashSet::new();
        for kind in &kinds {
            let slug = kind.slug;
            assert!(seen.insert(slug), "{slug} is there twice");
            let sound = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
            assert!(slug.chars().all(sound) && slug.len() <= 64, "{slug}");
            assert!(!kind.name.is_empty(), "{slug}");
            assert!(kind.what.ends_with('.') && kind.what.len() <= 120, "{slug}: {}", kind.what);
            assert!(!kind.what.trim_end_matches('.').contains(". "), "{slug} says more than one sentence");
        }
        for group in Group::ALL {
            assert!(kinds.iter().any(|k| k.group == *group), "{group:?} is empty");
        }
    }

    #[test]
    fn what_a_kind_needs_or_is_can_be_found() {
        for kind in all() {
            for slug in kind.is.iter().chain(kind.needs.iter().flat_map(|n| &n.any_of)) {
                assert!(find(slug).is_some(), "{} names {slug}, which is not there", kind.slug);
                assert_ne!(*slug, kind.slug);
            }
            for need in &kind.needs {
                assert!(!need.any_of.is_empty(), "{}", kind.slug);
            }
        }
    }

    #[test]
    fn an_image_is_known_by_its_name_and_only_when_it_is_certain() {
        for (image, slug) in [
            ("postgres:16-alpine", Some("postgresql")),
            ("docker.io/library/redis", Some("redis")),
            ("lscr.io/linuxserver/jellyfin:latest", Some("jellyfin")),
            ("ghcr.io/home-assistant/home-assistant:stable", Some("home-assistant")),
            ("ghcr.io/goauthentik/server:2026.1", Some("authentik")),
            ("ghcr.io/immich-app/immich-server:release", Some("immich")),
            ("ghcr.io/immich-app/immich-machine-learning:release", None),
            ("vaultwarden/server@sha256:00ff", Some("vaultwarden")),
            ("eclipse-mosquitto:2", Some("mosquitto")),
            ("pihole/pihole", Some("pi-hole")),
            ("jc21/nginx-proxy-manager:2", Some("nginx-proxy-manager")),
            ("grafana/loki", Some("loki")),
            ("registry.example.net:5000/shop/web:3", None),
            ("example/dashboard", None),
            ("", None),
            ("///", None),
        ] {
            assert_eq!(of_image(image).map(|k| k.slug), slug, "{image}");
        }
    }

    /// Where each fact was read. Not in the app: it is for whoever looks after the list.
    const SOURCES: &str = include_str!("../sources.txt");

    #[test]
    fn every_fact_names_the_page_it_is_from() {
        let mut from: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for line in SOURCES.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let fields: Vec<&str> = line.split('\t').collect();
            let [slug, fact, page] = fields[..] else { panic!("{line}") };
            assert!(find(slug).is_some(), "{slug} is not in the catalogue");
            assert!(["ports", "needs", "runs"].contains(&fact), "{line}");
            assert!(page.starts_with("https://") && !page.contains(' '), "{line}");
            from.entry(slug).or_default().insert(fact);
        }
        for kind in all() {
            let named = |fact: &str| from.get(kind.slug).is_some_and(|f| f.contains(fact));
            for (fact, there) in [
                ("ports", !kind.ports.is_empty()),
                ("needs", !kind.needs.is_empty()),
                ("runs", !kind.runs.is_empty()),
            ] {
                assert!(!there || named(fact), "{} has {fact}, and no page for them", kind.slug);
            }
        }
    }

    /// Files hold these words. One that has been released stays for good: add to the list,
    /// and never take away from it.
    #[test]
    fn no_slug_is_ever_lost() {
        for slug in include_str!("../slugs.txt").lines() {
            assert!(find(slug).is_some(), "{slug} is gone, and files may hold it");
        }
        let known: HashSet<&str> = include_str!("../slugs.txt").lines().collect();
        let new: Vec<_> = all().iter().map(|k| k.slug).filter(|s| !known.contains(s)).collect();
        assert!(new.is_empty(), "add these to crates/services/slugs.txt: {new:?}");
    }
}
