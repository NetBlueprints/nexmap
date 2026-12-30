//! Ceilings on everything an imported file can make us do. Generous for real
//! networks, small enough that a crafted file cannot exhaust memory or time.

/// Largest file or paste that is read at all.
pub const MAX_INPUT_BYTES: usize = 20 * 1024 * 1024;
/// Longest name or short field kept, in characters.
pub const MAX_NAME: usize = 256;
/// Longest notes kept, in characters.
pub const MAX_TEXT: usize = 10_000;
/// Notes listed for one import; the rest are counted.
pub const MAX_NOTES: usize = 200;

/// Data rows read from a table.
pub const MAX_ROWS: usize = 50_000;
/// Columns read from a table.
pub const MAX_COLUMNS: usize = 200;
/// Devices taken from a diagram, scan or JSON file.
pub const MAX_DEVICES: usize = 20_000;
/// Links taken from a diagram or JSON file.
pub const MAX_LINKS: usize = 50_000;

/// Services taken from a table.
pub const MAX_SERVICES: usize = 2_000;
/// Questions asked about the names in one, and what each may be answered with.
pub const MAX_QUESTIONS: usize = 100;
pub const MAX_OFFERS: usize = 1_000;

/// How deep XML elements may nest.
pub const MAX_XML_DEPTH: usize = 64;
/// Elements kept from one XML document.
pub const MAX_XML_NODES: usize = 1_000_000;

/// Parts in a drawing's archive.
pub const MAX_PARTS: usize = 10_000;
/// Unpacked bytes of one part.
pub const MAX_PART_BYTES: u64 = 60 * 1024 * 1024;
/// Unpacked bytes of everything read from one archive.
pub const MAX_UNPACKED_BYTES: u64 = 150 * 1024 * 1024;

/// Largest Compose file that is read.
pub const MAX_COMPOSE_BYTES: usize = 2 * 1024 * 1024;
/// How deep a Compose file may nest.
pub const MAX_YAML_DEPTH: usize = 48;
/// Values read from a Compose file.
pub const MAX_YAML_VALUES: usize = 200_000;
/// Services taken from a Compose file.
pub const MAX_COMPOSE_SERVICES: usize = 2_000;
/// Ports, folders or needs kept for one of them.
pub const MAX_COMPOSE_LIST: usize = 200;

/// Pages read from a drawing.
pub const MAX_PAGES: usize = 200;
/// Shapes read from one page.
pub const MAX_PAGE_SHAPES: usize = 10_000;
/// Shapes read from a whole drawing.
pub const MAX_SHAPES: usize = 40_000;
/// Devices taken from a drawing. Past this the canvas is not usable.
pub const MAX_DRAWING_DEVICES: usize = 5_000;
/// Zones and notes taken from a drawing.
pub const MAX_DRAWING_NOTES: usize = 2_000;

/// Devices taken from neighbour tables.
pub const MAX_NEIGHBOURS: usize = 5_000;
/// Links taken from neighbour tables.
pub const MAX_NEIGHBOUR_LINKS: usize = 20_000;
/// Hosts known only from an ARP table. These tables are noisy.
pub const MAX_ARP_HOSTS: usize = 1_000;
/// ARP entries read.
pub const MAX_ARP_ENTRIES: usize = 50_000;
/// Ports kept for one neighbour.
pub const MAX_NEIGHBOUR_PORTS: usize = 1_024;
/// Devices whose own output is read.
pub const MAX_SPEAKERS: usize = 500;
/// Ports kept for a device that described itself.
pub const MAX_PORTS: usize = 2_048;
/// MAC addresses read.
pub const MAX_MACS: usize = 50_000;
