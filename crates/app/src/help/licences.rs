//! The packages the app is built from. The list is made by `examples/licences.rs`.

use std::sync::LazyLock;

const LIST: &str = include_str!("../../assets/licences.txt");

pub struct Package {
    pub name: &'static str,
    pub version: &'static str,
    /// The licence in the usual short form, such as "MIT OR Apache-2.0".
    pub licence: &'static str,
    pub authors: &'static str,
    texts: Vec<usize>,
}

static PARTS: LazyLock<Vec<&'static str>> = LazyLock::new(|| LIST.split("\n%%\n").collect());

static PACKAGES: LazyLock<Vec<Package>> = LazyLock::new(|| {
    let mut packages: Vec<Package> = PARTS
        .first()
        .into_iter()
        .flat_map(|list| list.lines())
        .filter_map(|line| {
            let mut fields = line.split('\t');
            Some(Package {
                name: fields.next()?,
                version: fields.next()?,
                licence: fields.next()?,
                authors: fields.next()?,
                texts: fields.next()?.split(' ').filter_map(|n| n.parse().ok()).collect(),
            })
        })
        .collect();
    // Not a package, but it comes with the app.
    let place = packages.partition_point(|p| p.name.to_lowercase().as_str() < "geist");
    packages.insert(
        place,
        Package {
            name: "Geist and Geist Mono",
            version: "",
            licence: "OFL-1.1",
            authors: "The Geist Project Authors",
            texts: vec![usize::MAX],
        },
    );
    packages
});

/// Every package in the app, by name.
pub fn packages() -> &'static [Package] {
    &PACKAGES
}

impl Package {
    /// Its licence in full, as the package has it.
    pub fn text(&self) -> String {
        let texts: Vec<&str> = self
            .texts
            .iter()
            .filter_map(|n| match *n {
                usize::MAX => Some(include_str!("../../assets/fonts/OFL.txt")),
                n => PARTS.get(n).copied(),
            })
            .collect();
        if texts.is_empty() {
            return format!(
                "This package names its licence, {}, without a copy of the text. By {}.",
                self.licence,
                if self.authors.is_empty() { "its contributors" } else { self.authors }
            );
        }
        texts.join("\n\n")
    }
}

#[cfg(test)]
mod tests {
    use super::packages;

    #[test]
    fn every_package_names_a_licence() {
        assert!(packages().len() > 100);
        for package in packages() {
            assert!(!package.licence.is_empty(), "{} names no licence", package.name);
            assert!(!package.text().is_empty());
        }
        assert!(packages().iter().any(|p| p.name == "gpui-kit"));
    }
}
