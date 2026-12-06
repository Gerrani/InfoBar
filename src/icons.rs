//! Colour "3D" icons for the bar and the pop-up.
//!
//! Each icon is a few flat vector shapes on a 24x24 grid. They are painted in layers
//! (see `ui::icon3d`): a darker copy just below for depth, the body with a light-to-dark
//! gradient, a soft shine on top, then details such as gold pins or a dark chip die.
//! All colours come from the item's own colour, so the colour picker still works.

/// How a shape is coloured.
#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    /// The item colour, light at the top and darker at the bottom, with depth and shine.
    Body,
    /// A darker shade of the item colour (back parts, like a folder's back).
    Dark,
    /// A deep shade of the item colour (chip dies, fan holes).
    Deep,
    /// A pale tint of the item colour (fan hubs, lit cores).
    Light,
    /// Gold contacts.
    Gold,
    /// Shiny metal or glass (CPU pins, card bracket, thermometer and battery shell).
    Metal,
    /// A second colour (the upload arrow).
    Alt,
}

pub struct Layer {
    pub d: &'static str,
    pub tone: Tone,
}

const fn l(d: &'static str, tone: Tone) -> Layer {
    Layer { d, tone }
}

use Tone::*;

/// Processor: a brain seen from above, two halves (the user's pick, "U").
/// Its folds (BRAIN_FOLDS) are lines drawn over it.
pub const CPU: &[Layer] = &[l("M11.40 4.00C9.80 3.00 7.40 3.30 6.30 5.00C4.30 5.10 2.90 7.00 3.30 9.00C2.00 10.30 2.00 12.60 3.30 13.80C2.90 15.90 4.40 17.80 6.50 18.00C7.40 19.80 9.70 20.60 11.40 19.60Z M12.60 4.00C14.20 3.00 16.60 3.30 17.70 5.00C19.70 5.10 21.10 7.00 20.70 9.00C22.00 10.30 22.00 12.60 20.70 13.80C21.10 15.90 19.60 17.80 17.50 18.00C16.60 19.80 14.30 20.60 12.60 19.60Z", Body)];
/// The brain's folds: open lines, stroked in a darker tone.
pub const BRAIN_FOLDS: &str = "M6.30 5.00C7.50 5.70 8.10 6.90 7.90 8.20 M3.30 9.00C4.60 9.30 5.60 10.30 5.80 11.60 M9.60 8.60C8.60 10.10 9.00 11.90 10.50 12.60 M3.30 13.80C4.80 13.60 6.40 14.00 7.00 15.20 M8.60 15.40C9.00 16.70 10.10 17.30 11.40 17.10 M17.70 5.00C16.50 5.70 15.90 6.90 16.10 8.20 M20.70 9.00C19.40 9.30 18.40 10.30 18.20 11.60 M14.40 8.60C15.40 10.10 15.00 11.90 13.50 12.60 M20.70 13.80C19.20 13.60 17.60 14.00 17.00 15.20 M15.40 15.40C15.00 16.70 13.90 17.30 12.60 17.10";

/// Speed / power: a lightning bolt.
pub const BOLT: &[Layer] = &[l("M14.2 1.5L4.6 13.4H11.1L9.6 22.5L19.4 9.6H12.9Z", Body)];

/// Memory: a wide RAM stick with a heat spreader, a light stripe and gold contacts.
/// 36 units wide.
pub const RAM: &[Layer] = &[
    l("M1.5 14H34.5V18.4H19.4V16.8H16.6V18.4H1.5Z", Dark),
    l(
        "M2.6 15.4H3.4V18.4H2.6Z M3.9 15.4H4.7V18.4H3.9Z M5.2 15.4H6V18.4H5.2Z M6.5 15.4H7.3V18.4H6.5Z \
         M7.8 15.4H8.6V18.4H7.8Z M9.1 15.4H9.9V18.4H9.1Z M10.4 15.4H11.2V18.4H10.4Z M11.7 15.4H12.5V18.4H11.7Z \
         M13 15.4H13.8V18.4H13Z M14.3 15.4H15.1V18.4H14.3Z M20.2 15.4H21V18.4H20.2Z M21.5 15.4H22.3V18.4H21.5Z \
         M22.8 15.4H23.6V18.4H22.8Z M24.1 15.4H24.9V18.4H24.1Z M25.4 15.4H26.2V18.4H25.4Z M26.7 15.4H27.5V18.4H26.7Z \
         M28 15.4H28.8V18.4H28Z M29.3 15.4H30.1V18.4H29.3Z M30.6 15.4H31.4V18.4H30.6Z M31.9 15.4H32.7V18.4H31.9Z",
        Gold,
    ),
    l("M1.5 7.4A2 2 0 0 1 3.5 5.4H13.2L15.2 3.4H32.5A2 2 0 0 1 34.5 5.4V14.6H1.5Z", Body),
    l("M21.5 3.4H25.6L22 14.6H17.9Z", Light),
    l("M4 9.2H13.5V10.6H4Z", Deep),
];

/// Graphics: a wide graphics card with one big fan, vents, a metal bracket and a gold
/// connector. 36 units wide.
pub const GPU: &[Layer] = &[
    l("M32.6 3H35V21H32.6Z M31.4 3H35V4.4H31.4Z", Metal),
    l("M8 18.6H22V21.2H8Z", Gold),
    l("M3.4 4.5H32.6V18.6H3.4A2 2 0 0 1 1.4 16.6V6.5A2 2 0 0 1 3.4 4.5Z", Body),
    l("M4.4 7.6H11.6V9H4.4Z M4.4 10.8H10.2V12.2H4.4Z M4.4 14H11.6V15.4H4.4Z", Deep),
    l("M15.4 11.55A6.2 6.2 0 1 0 27.8 11.55A6.2 6.2 0 1 0 15.4 11.55Z", Deep),
    l("M19.5 11.55A2.1 2.1 0 1 0 23.7 11.55A2.1 2.1 0 1 0 19.5 11.55Z", Light),
];

/// Disk: a File Explorer style folder (back and front).
pub const FOLDER: &[Layer] = &[
    l("M2 6A2 2 0 0 1 4 4H9.2L11.4 6.2H20A2 2 0 0 1 22 8.2V18A2 2 0 0 1 20 20H4A2 2 0 0 1 2 18Z", Dark),
    l("M2 10.4A2 2 0 0 1 4 8.4H20A2 2 0 0 1 22 10.4V18A2 2 0 0 1 20 20H4A2 2 0 0 1 2 18Z", Body),
];

/// Network: a download arrow and an upload arrow.
pub const NET: &[Layer] = &[
    l("M5.3 2.8H8.7V13.4H12L7 20.6L2 13.4H5.3Z", Body),
    l("M15.3 21.2H18.7V10.6H22L17 3.4L12 10.6H15.3Z", Alt),
];

/// Thermometer: glass shell and bulb. The coloured level is drawn live (see THERMO_*).
pub const THERMO: &[Layer] = &[l("M9 5A3 3 0 0 1 15 5V13.6A5 5 0 1 1 9 13.6Z", Metal)];
/// The bulb inside the shell (filled with the item colour).
pub const THERMO_BULB: &[Layer] = &[l("M8.6 17.6A3.4 3.4 0 1 0 15.4 17.6A3.4 3.4 0 1 0 8.6 17.6Z", Body)];
/// The tube channel, in icon units (left, top, right, bottom).
pub const THERMO_TUBE: (f32, f32, f32, f32) = (10.7, 4.0, 13.3, 17.0);

/// Battery: a glass shell with a cap. The charge level is drawn live (see BATTERY_IN).
pub const BATTERY: &[Layer] = &[
    l("M2 7A2 2 0 0 1 4 5H18A2 2 0 0 1 20 7V17A2 2 0 0 1 18 19H4A2 2 0 0 1 2 17Z M3.7 6.7V17.3H18.3V6.7Z", Metal),
    l("M20.6 9.4H21.2A1 1 0 0 1 22.2 10.4V13.6A1 1 0 0 1 21.2 14.6H20.6Z", Metal),
];
/// Inside of the battery, in icon units (left, top, right, bottom).
pub const BATTERY_IN: (f32, f32, f32, f32) = (4.7, 7.7, 17.3, 16.3);
/// Small bolt over the battery while it charges.
pub const BATTERY_BOLT: &str = "M12.4 5.6L7.4 12.6H10.9L9.6 18.4L14.6 11.2H11.2Z";

/// The 3D icon for an item kind, if there is one.
pub fn for_kind(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "cpu" => "cpu",
        "cpu_freq" | "cpu_power" => "bolt",
        "cpu_temp" | "board_temp" | "gpu_temp" => "thermo",
        "ram" | "ram_used" => "ram",
        "gpu" => "gpu",
        "disk" => "folder",
        "net" | "net_down" | "net_up" => "net",
        "battery" | "power_draw" => "battery",
        _ => return None,
    })
}

/// Width of an icon on its 24-unit-high grid (RAM and the graphics card are wider).
pub fn width(name: &str) -> f32 {
    match name {
        "ram" | "gpu" => 36.0,
        _ => 24.0,
    }
}

/// The static shapes of an icon (thermometer and battery add their live level on top).
pub fn layers(name: &str) -> &'static [Layer] {
    match name {
        "cpu" => CPU,
        "bolt" => BOLT,
        "ram" => RAM,
        "gpu" => GPU,
        "folder" => FOLDER,
        "net" => NET,
        "thermo" => THERMO,
        "battery" => BATTERY,
        _ => &[],
    }
}
