//! Its page in the help, and what is shown of it moving.

use crate::help::{HERE, Page};
use crate::help::demo::{Scene, scene};
use crate::help::demo::Show::{Card, Curve, Rows};

/// What maths can be asked, by its parts. The second one is drawn.
#[rustfmt::skip]
pub const MATHS: &[(&str, &[(&str, &str)])] = &[
    ("Calculate", &[("15% of 80", "Percentages"), ("sqrt(2) * pi", "Functions and constants"), ("120 + 8%", "Add a share"), ("7!", "Factorials"), ("0xff + 0b1010", "Hexadecimal and binary"), ("sin(30 deg)", "Angles in degrees"), ("log(1000)", "Logarithms"), ("17 mod 5", "What is left over"), ("(2 + 3i) * (1 - i)", "Complex numbers"), ("3 < 5", "Compare")]),
    ("Graph", &[("sin(x), cos(x)", "Several at once, with a comma"), ("x^2 - 4x + 1", "Zeros and turning points are marked"), ("tan(x)", "Gaps stay gaps"), ("x^2 + y^2 = 9", "Equations in x and y"), ("r = 1 + cos(t)", "Around a point"), ("sqrt(x), ln(x), x/3", "Compare how they grow"), ("x sin(1/x)", "Zoom in for more")]),
    ("Equations", &[("solve x^2 - 5x + 6 = 0", "All its solutions"), ("2x + y = 7, x - y = 2", "Several at once"), ("x^2 < 4", "Where it holds"), ("cos(x) = x", "Where only numbers help"), ("factor x^2 - 5x + 6", "Into factors"), ("expand (x + 2)^3", "Out of brackets"), ("simplify (x^2 - 1)/(x - 1)", "Shorter")]),
    ("Calculus", &[("derivative of x^3 sin(x)", "Derivatives"), ("integral of x^2 from 0 to 3", "The area below"), ("integral of x cos(x)", "Without ends"), ("limit of sin(x)/x as x -> 0", "Limits"), ("taylor sin(x) to 7", "As a series"), ("tangent to x^2 at 3", "The line that touches"), ("turning points of x^3 - 3x", "Highest and lowest"), ("area between x^2 and x", "What they enclose"), ("table x^2 from 1 to 10", "Its values")]),
    ("Statistics", &[("stats 2, 4, 4, 5, 9", "All of it"), ("mean of 12, 15, 11", "The average"), ("median of 3, 1, 7, 9", "The one in the middle"), ("standard deviation of 2, 4, 9", "How far they spread"), ("sort 9, 2, 5", "In order")]),
    ("Matrices", &[("[1, 2; 3, 4] * [5; 6]", "Rows end with a semicolon"), ("det [1, 2; 3, 4]", "Determinant"), ("inverse [2, 1; 1, 1]", "Inverse"), ("eigenvalues [2, 1; 1, 2]", "Eigenvalues"), ("[1, 1; 1, 0]^10", "Powers"), ("dot (1, 2, 3) (4, 5, 6)", "Vectors"), ("(1, 0, 0) x (0, 1, 0)", "At right angles to both"), ("angle between (1, 0) and (1, 1)", "Angles")]),
    ("Geometry", &[("circle radius 5", "Area and circumference"), ("triangle 3 4 5", "By its sides"), ("volume of a sphere 3", "Volumes"), ("cylinder radius 2 height 10", "Cans"), ("box 2 3 4", "Boxes"), ("polygon 6 sides 2", "Even polygons"), ("distance (1, 2) (4, 6)", "Between two points"), ("line through (0, 1) and (2, 5)", "Through two points")]),
    ("Numbers", &[("factor 1001", "Into primes"), ("next prime after 1000", "Primes"), ("primes up to 100", "Many of them"), ("divisors of 360", "What divides it"), ("fibonacci 50", "Fibonacci"), ("255 in base 16", "In another base"), ("1994 in roman", "Roman numerals"), ("ratio 1920:1080", "Ratios"), ("0.375 as a fraction", "Fractions")]),
    ("Money", &[("tip 15% on 80 split 4", "Share a bill"), ("loan 200000 at 4% for 30 years", "What to pay every month"), ("interest 1000 at 5% for 10 years", "What it grows to"), ("save 200 a month at 4% for 20 years", "Put away every month"), ("change from 80 to 100", "How much more")]),
];

#[rustfmt::skip]
pub const PAGE: Page = Page {
    what: &["Calculates as you type, solves and draws. It knows algebra, calculus, statistics, matrices, vectors, complex numbers, shapes, primes and money over time. The chips above the list show what can be asked.", "Ctrl+G draws what you typed: functions of x, equations in x and y, and curves around a point, several at once with commas between them. Zeros and turning points are marked.", "“ans” is the last result you kept. What you keep is listed below the answer."],
    tries: &[],
    keys: &[("Enter", "Copy the result and keep it"), ("Ctrl+Enter", "Go on with the result"), ("Ctrl+G", "Draw it, or back to the answer"), ("Tab", "The next kind of maths"), ("Ctrl+Delete", "Forget a kept one"), ("Up", "In a graph: closer; Down goes back"), ("Ctrl+Arrows", "In a graph: move the view, as dragging does"), ("Ctrl+0", "In a graph: back to the start")],
    filters: "",
    network: HERE,
    more: MATHS,
    at_home: false,
};

#[rustfmt::skip]
pub const SCENES: &[Scene] = &[
    scene("15% of 80", Card("15% of 80", "12"), "Enter", "Copies the result"),
    scene("solve x^2 - 5x + 6 = 0", Card("x² − 5x + 6 = 0", "x = 2, 3"), "Ctrl+Enter", "Goes on with the result"),
    scene("sin(x) + sin(3x)/3", Curve(|x| (x * 7.0).sin() + (x * 21.0).sin() / 3.0), "Ctrl+G", "Draws it"),
    scene("det [1, 2; 3, 4]", Card("det [1, 2; 3, 4]", "−2"), "Enter", "Copies the result"),
    scene("stats 2, 4, 4, 5, 9", Rows(&[("Mean", "4.8"), ("Median", "4"), ("Standard deviation", "2.3151673805581")], 0), "Tab", "Shows its other forms"),
];
