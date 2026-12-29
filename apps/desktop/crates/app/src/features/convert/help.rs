//! Its page in the help, and what is shown of it moving.

use crate::help::Page;
use crate::help::demo::{Scene, scene};
use crate::help::demo::Show::Card;

#[rustfmt::skip]
pub const PAGE: Page = Page {
    what: &["Units, currencies, clocks around the world, and days between dates.", "Times come with a day ruler for each place: drag along it to see another hour on both sides."],
    tries: &[("12 kg to lb", "Weight"), ("5 ft 11 in to cm", "Length"), ("50 usd in eur", "Currency"), ("time in tokyo", "Clocks"), ("5pm london in new york", "Between two cities"), ("days until 1 january", "Dates")],
    keys: &[("Enter", "Copy the result")],
    filters: "",
    network: "Exchange rates are fetched when you ask for them, without what you typed. All else is worked out here.",
    more: &[
        ("Units", &[("180 cm to ft", "Length"), ("72 f to c", "Temperature"), ("100 km/h to mph", "Speed"), ("3 cups to ml", "Cooking"), ("2.5 gb to mb", "Data"), ("30 mpg to l/100km", "Fuel"), ("250 kcal to kj", "Energy"), ("2 bar to psi", "Pressure"), ("5 acres to m2", "Area")]),
        ("Time", &[("time in new york", "The clock there"), ("9am berlin in tokyo", "A meeting"), ("3 hours 20 min to minutes", "Lengths of time"), ("days since 1 january 2000", "Between days"), ("90 days from now", "A day ahead")]),
        ("Money", &[("20 gbp to usd", "By code"), ("100 euros in yen", "By name")]),
    ],
    at_home: false,
};

#[rustfmt::skip]
pub const SCENES: &[Scene] = &[
    scene("12 kg to lb", Card("12 kg", "26.455 lb"), "Enter", "Copies the result"),
    scene("5pm london in tokyo", Card("17:00 in London", "02:00 in Tokyo"), "Enter", "Copies the time"),
    scene("50 usd in eur", Card("50 USD", "in euros, at today’s rate"), "Enter", "Copies the result"),
];
