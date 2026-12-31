//! What runs inside the website. Each file in `js/` is one function, handed over with `page.eval_with`.

/// The whole page as one frozen HTML file. Gets the numbers of the controls.
pub const FREEZE: &str = include_str!("../js/freeze.js");
/// The HTML, shortened for an AI. Gets how long it may be and what must stay.
pub const TRIM: &str = include_str!("../js/trim.js");
/// The page as one line per element, for finding out what has changed
pub const LINES: &str = include_str!("../js/lines.js");
/// Everything one can click or fill in, and whether it says what it is. Gets the controls that were read.
pub const CONTROLS: &str = include_str!("../js/controls.js");
/// What every fix does on this page
pub const AUDIT: &str = include_str!("../js/audit.js");
/// The text that people can read
pub const READABLE: &str = include_str!("../js/readable.js");
/// Style and place of every element
pub const LOOKS: &str = include_str!("../js/looks.js");
/// Style rules that look at names, roles and states
pub const STYLED: &str = include_str!("../js/styled.js");
/// What a website gets: it puts the fixes where they belong and follows every change
pub const RUNTIME: &str = include_str!("../js/runtime.js");
/// The checker for accessible websites, https://github.com/dequelabs/axe-core (MPL-2.0, see `vendor/axe-LICENSE`)
pub const AXE: &str = include_str!("../vendor/axe.min.js");
