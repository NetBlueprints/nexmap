//! The list of sounds and how each one is allowed to behave.

/// How many distinct pitches [`Sound::NodePing`] has before it turns back down the scale.
pub const NODE_PINGS: u8 = 10;

/// Every sound the app can make. All pitched parts are in D major.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sound {
    /// The pointer resting on something: a barely audible tick.
    Hover,
    /// A button going down.
    Press,
    /// Something becoming selected.
    Select,
    /// A device being set down on the canvas.
    Place,
    /// A lead seating in its port, then a faint ping. The signature sound.
    Connect,
    /// A lead being released and pulled.
    Disconnect,
    /// Something being removed.
    Delete,
    /// One step back: two ticks, falling.
    Undo,
    /// One step forward: two ticks, rising.
    Redo,
    /// Something catching on a guide or grid line.
    Snap,
    /// A switch rocking over.
    Toggle,
    /// A panel or drawer sliding open.
    Open,
    /// A panel or drawer sliding shut.
    Close,
    /// The design being written to disk.
    Save,
    /// Something finished well.
    Success,
    /// Something needs a look.
    Warning,
    /// Something was refused.
    Error,
    /// A device going down in a stress test.
    Fail,
    /// A device coming back in a stress test.
    Recover,
    /// A cat settling down on something that was in use.
    Purr,
    /// A bucket going into the ground, and through what was in it.
    Dig,
    /// A battery saying how long it still has.
    LowBattery,
    /// First launch: the low bed that swells underneath.
    IntroBed,
    /// First launch: one node lighting up. The number climbs a five-note scale and turns back at the top.
    NodePing(u8),
    /// First launch: a line being traced across the screen.
    TraceSweep,
    /// First launch: the chord that resolves as the logo completes.
    LogoChord,
}

impl Sound {
    /// One of each sound, with the first node ping standing for them all.
    pub const ALL: [Sound; 26] = [
        Sound::Hover,
        Sound::Press,
        Sound::Select,
        Sound::Place,
        Sound::Connect,
        Sound::Disconnect,
        Sound::Delete,
        Sound::Undo,
        Sound::Redo,
        Sound::Snap,
        Sound::Toggle,
        Sound::Open,
        Sound::Close,
        Sound::Save,
        Sound::Success,
        Sound::Warning,
        Sound::Error,
        Sound::Fail,
        Sound::Recover,
        Sound::Purr,
        Sound::Dig,
        Sound::LowBattery,
        Sound::IntroBed,
        Sound::NodePing(0),
        Sound::TraceSweep,
        Sound::LogoChord,
    ];

    /// A short name suitable for a file.
    pub fn name(self) -> &'static str {
        self.spec().name
    }

    /// Whether this belongs to the first-launch sequence.
    pub fn is_intro(self) -> bool {
        matches!(self, Sound::IntroBed | Sound::NodePing(_) | Sound::TraceSweep | Sound::LogoChord)
    }

    /// Position in [`Sound::ALL`]; every node ping shares one.
    pub(crate) fn kind(self) -> usize {
        let same = |s: &Sound| std::mem::discriminant(s) == std::mem::discriminant(&self);
        Sound::ALL.iter().position(same).unwrap_or(0)
    }

    pub(crate) fn spec(self) -> Spec {
        let spec = |name, length_ms, loudness, gap_ms, body_cents, tone_cents| Spec {
            name,
            length_ms,
            loudness,
            gap_ms,
            body_cents,
            tone_cents,
        };
        match self {
            Sound::Hover => spec("hover", 30, -54.0, 60, 120.0, 0.0),
            Sound::Press => spec("press", 70, -39.0, 40, 70.0, 0.0),
            Sound::Select => spec("select", 80, -40.0, 45, 60.0, 5.0),
            Sound::Place => spec("place", 150, -34.0, 50, 60.0, 0.0),
            Sound::Connect => spec("connect", 480, -31.0, 70, 45.0, 5.0),
            Sound::Disconnect => spec("disconnect", 190, -34.0, 60, 50.0, 5.0),
            Sound::Delete => spec("delete", 210, -33.0, 60, 50.0, 0.0),
            Sound::Undo => spec("undo", 150, -37.0, 50, 10.0, 6.0),
            Sound::Redo => spec("redo", 150, -37.0, 50, 10.0, 6.0),
            Sound::Snap => spec("snap", 40, -43.0, 45, 80.0, 0.0),
            Sound::Toggle => spec("toggle", 75, -38.0, 45, 60.0, 0.0),
            Sound::Open => spec("open", 210, -39.0, 80, 50.0, 0.0),
            Sound::Close => spec("close", 200, -39.0, 80, 50.0, 0.0),
            Sound::Save => spec("save", 360, -33.0, 200, 40.0, 4.0),
            Sound::Success => spec("success", 700, -30.0, 200, 30.0, 4.0),
            Sound::Warning => spec("warning", 480, -29.0, 250, 30.0, 4.0),
            Sound::Error => spec("error", 380, -29.0, 250, 30.0, 4.0),
            Sound::Fail => spec("fail", 620, -29.0, 90, 50.0, 12.0),
            Sound::Recover => spec("recover", 650, -30.0, 90, 40.0, 5.0),
            Sound::Purr => spec("purr", 700, -35.0, 400, 40.0, 6.0),
            Sound::Dig => spec("dig", 620, -31.0, 300, 60.0, 0.0),
            Sound::LowBattery => spec("low_battery", 220, -37.0, 200, 0.0, 4.0),
            Sound::IntroBed => spec("intro_bed", 9_000, -29.0, 3_000, 0.0, 0.0),
            Sound::NodePing(_) => spec("node_ping", 1_500, -33.0, 25, 30.0, 3.0),
            Sound::TraceSweep => spec("trace_sweep", 1_300, -35.0, 300, 20.0, 0.0),
            Sound::LogoChord => spec("logo_chord", 3_000, -24.0, 1_000, 20.0, 0.0),
        }
    }
}

/// The fixed facts about a sound.
pub(crate) struct Spec {
    pub name: &'static str,
    pub length_ms: u32,
    /// Target level, as measured by [`crate::loudness`].
    pub loudness: f32,
    /// A repeat sooner than this is dropped.
    pub gap_ms: u64,
    /// Half-width of the random detune for knocks and scrapes, which have no clear note.
    pub body_cents: f32,
    /// The same for sung parts, kept too small to sound out of tune.
    pub tone_cents: f32,
}
