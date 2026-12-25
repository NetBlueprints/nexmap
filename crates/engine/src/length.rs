//! Lengths of cable, in the unit a person thinks in. Files hold feet, whatever is shown.

/// Metres in one foot.
const FOOT: f64 = 0.3048;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LengthUnit {
    #[default]
    Metres,
    Feet,
}

impl LengthUnit {
    pub const ALL: [Self; 2] = [Self::Metres, Self::Feet];

    /// What stands after a number.
    pub fn short(self) -> &'static str {
        match self {
            Self::Metres => "m",
            Self::Feet => "ft",
        }
    }

    /// The unit people use in a region, from a language tag or locale such as `en-GB` or
    /// `en_US.UTF-8`. Metres unless it is known to be otherwise.
    pub fn of_region(locale: &str) -> Self {
        let tag = locale.split(['.', '@']).next().unwrap_or_default();
        let feet = tag
            .split(['-', '_'])
            .skip(1)
            .any(|part| ["US", "LR", "MM"].iter().any(|region| part.eq_ignore_ascii_case(region)));
        if feet { Self::Feet } else { Self::Metres }
    }

    /// Feet, as a file holds them, from a length in this unit.
    pub fn to_feet(self, length: f64) -> f64 {
        match self {
            Self::Metres => length / FOOT,
            Self::Feet => length,
        }
    }

    /// A length from a file in this unit, to the hundredth.
    pub fn of_feet(self, feet: f64) -> f64 {
        let length = match self {
            Self::Metres => feet * FOOT,
            Self::Feet => feet,
        };
        (length * 100.).round() / 100.
    }

    /// The number alone: "3" or "2.13". Nothing for what is no length.
    pub fn number(self, feet: f64) -> String {
        let length = self.of_feet(feet);
        if length.is_finite() { length.to_string() } else { String::new() }
    }

    /// "3 m" or "10 ft". Nothing for what is no length.
    pub fn text(self, feet: f64) -> String {
        let number = self.number(feet);
        if number.is_empty() { number } else { format!("{number} {}", self.short()) }
    }
}

#[cfg(test)]
mod tests {
    use super::LengthUnit::{self, Feet, Metres};

    #[test]
    fn what_is_typed_in_metres_is_shown_as_typed() {
        for hundredths in 1..20_000 {
            let typed = f64::from(hundredths) / 100.;
            assert_eq!(Metres.of_feet(Metres.to_feet(typed)), typed);
            assert_eq!(Feet.of_feet(Feet.to_feet(typed)), typed);
        }
        assert_eq!((Metres.text(10.), Feet.text(10.)), ("3.05 m".into(), "10 ft".into()));
        assert_eq!(Feet.text(Metres.to_feet(3.)), "9.84 ft");
        assert_eq!((Metres.text(f64::NAN), Feet.number(f64::INFINITY)), (String::new(), String::new()));
    }

    #[test]
    fn only_regions_that_use_feet_get_them() {
        for feet in ["en-US", "en_US.UTF-8", "es-US", "my_MM", "en-Latn-US", "en_us"] {
            assert_eq!(LengthUnit::of_region(feet), Feet, "{feet}");
        }
        for metres in ["", "C", "C.UTF-8", "POSIX", "en", "en-GB", "de_DE.UTF-8", "fr-CA", "us", "sv_SE@US"] {
            assert_eq!(LengthUnit::of_region(metres), Metres, "{metres}");
        }
    }
}
