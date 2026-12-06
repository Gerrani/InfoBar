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
    /// White paper (inside the folder).
    Paper,
    /// Grey writing on paper.
    Ink,
}

pub struct Layer {
    pub d: &'static str,
    pub tone: Tone,
}

const fn l(d: &'static str, tone: Tone) -> Layer {
    Layer { d, tone }
}

use Tone::*;

/// Processor: a wide brain seen from the side (the user's pick), 36 units wide: the
/// brain stem, the small back part and the brain itself, all solid. Its grooves
/// (BRAIN_GROOVES, BRAIN_CER) are lines drawn over it, and live signals run along
/// them (see `ui::icon3d`), more and faster when the CPU is busy.
pub const CPU: &[Layer] = &[
    l("M18.2 15.6H21.6L22.2 21.0A1.2 1.2 0 0 1 21.0 22.2H19.8A1.2 1.2 0 0 1 18.6 21.0Z", Dark),
    l("M21.8 15.2C23.8 13.8 28.4 13.8 30.0 15.9C31.1 17.8 28.9 19.9 26.0 19.7C23.8 19.6 22.0 18.4 21.8 15.2Z", Dark),
    l(BRAIN_SIL, Body),
];
/// The brain's outline.
pub const BRAIN_SIL: &str = "M3.2 11.6C2.4 7.2 5.8 3.4 10.6 3.0C13.2 1.8 17.6 1.8 20.4 3.0C24.4 2.4 29.6 4.2 31.6 7.8C33.4 10.4 32.6 13.8 30.0 15.0C28.4 16.4 25.6 16.6 23.6 15.8C21.0 17.4 17.2 17.4 14.6 16.4C12.4 17.6 8.8 17.6 6.6 16.0C4.6 15.2 3.4 13.6 3.2 11.6Z";
/// The lines on the small back part.
pub const BRAIN_CER: &str = "M23.4 16.4C25.2 15.8 27.8 15.8 29.4 16.6 M23.8 18.2C25.4 17.8 27.6 17.8 29.0 18.4";
/// The brain's grooves: open lines, stroked in a darker tone.
pub const BRAIN_GROOVES: &str = "M9.6 12.6C12.6 11.0 15.4 10.6 18.0 11.2C19.6 11.6 21.2 11.0 22.4 9.8 M18.6 2.6C17.6 4.8 17.8 6.8 16.6 8.6 M9.6 3.8C8.6 5.8 9.4 7.8 11.8 8.4 M25.8 3.8C24.4 6.0 25.2 8.4 27.6 9.2";
/// The same grooves one by one: live signals run along them (see `ui::icon3d`).
pub const BRAIN_PATHS: [&str; 4] = [
    "M9.6 12.6C12.6 11.0 15.4 10.6 18.0 11.2C19.6 11.6 21.2 11.0 22.4 9.8",
    "M18.6 2.6C17.6 4.8 17.8 6.8 16.6 8.6",
    "M25.8 3.8C24.4 6.0 25.2 8.4 27.6 9.2",
    "M9.6 3.8C8.6 5.8 9.4 7.8 11.8 8.4",
];
/// A brain seen from above, for the small badge on the CPU thermometer (a wide brain
/// would be too thin there).
pub const BRAIN_TOP: &[Layer] = &[l("M11.40 4.00C9.80 3.00 7.40 3.30 6.30 5.00C4.30 5.10 2.90 7.00 3.30 9.00C2.00 10.30 2.00 12.60 3.30 13.80C2.90 15.90 4.40 17.80 6.50 18.00C7.40 19.80 9.70 20.60 11.40 19.60Z M12.60 4.00C14.20 3.00 16.60 3.30 17.70 5.00C19.70 5.10 21.10 7.00 20.70 9.00C22.00 10.30 22.00 12.60 20.70 13.80C21.10 15.90 19.60 17.80 17.50 18.00C16.60 19.80 14.30 20.60 12.60 19.60Z", Body)];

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

/// Disk: an open folder, 36 units wide (the user's pick "1"): the back, a sheet of paper
/// standing up with two lines of writing, and the front flap tipped forward.
pub const FOLDER: &[Layer] = &[
    l("M1.5 6A2 2 0 0 1 3.5 4H12.4L14.8 6.4H31.2A2 2 0 0 1 33.2 8.4V19.5H1.5Z", Dark),
    l("M6.4 4.4H28.6V14H6.4Z", Paper),
    l("M9.4 7.2H21V8.3H9.4Z M9.4 9.8H25V10.9H9.4Z", Ink),
    l("M5.6 10.4L34.8 10.4L31.6 20.2L1.5 20.2Z", Body),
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

/// Width of an icon on its 24-unit-high grid (the brain, RAM, graphics card and folder are wider).
pub fn width(name: &str) -> f32 {
    match name {
        "cpu" | "ram" | "gpu" | "folder" => 36.0,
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
