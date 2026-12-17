// SPDX-License-Identifier: Apache-2.0
//! LDraw colours: the number in a line's colour field, and the table of `!COLOUR` lines that says
//! what a number looks like (`LDConfig.ldr`). The table is input data, not code.
//!
//! Written from the LDraw specifications: the colour definition extension (`!COLOUR`) and the
//! "Colours" part of the file format, both on library.ldraw.org. Where they are silent:
//!
//! - A number defined twice keeps its first definition; the second is a problem.
//! - A direct colour, and the edge colour that 24 takes, are solid, have no name and are their own
//!   edge colour. This also holds inside a see-through colour.
//! - Without `ALPHA` a colour is solid (255), and without `LUMINANCE` it has 0.
//! - An unknown tag, such as `DITHER`, spoils its line. An `EDGE` that names 16, 24 or a number not
//!   defined above it is an unknown colour; one that is no colour number at all, such as `0x1`,
//!   spoils the line.
//! - 16 and 24 may be defined, as the official file does. No line that says 16 or 24 uses that.
//! - The old blended colours (256 to 511) are not computed: one the table lacks is unknown.
//! - A name, and the words after `MATERIAL`, are not checked.
//!
//! Hexadecimal digits may be small letters, but the `x` of `0x` may not be a capital.

use std::collections::BTreeMap;
use std::fmt;

use crate::{numbered_lines, Diagnostic, Problem};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rgb(pub [u8; 3]);

impl Rgb {
    fn from_number(n: u32) -> Self {
        let [_, r, g, b] = n.to_be_bytes();
        Self([r, g, b])
    }

    /// Six hexadecimal digits after `#` or `0x`, as `!COLOUR` writes them.
    fn parse(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#').or_else(|| text.strip_prefix("0x"))?;
        (digits.len() == 6).then(|| number(digits, 16).map(Self::from_number))?
    }
}

/// `RRGGBB`.
impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [r, g, b] = self.0;
        write!(f, "{r:02X}{g:02X}{b:02X}")
    }
}

/// Digits only: Rust's own reading also takes a plus sign.
fn number(digits: &str, base: u32) -> Option<u32> {
    let plain = digits.chars().all(|c| c.is_digit(base));
    plain.then(|| u32::from_str_radix(digits, base).ok())?
}

/// What stands in a line's colour field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ColourRef {
    /// 16: the colour the part is used in.
    InUse,
    /// 24: the edge colour of the colour the part is used in.
    InUseEdge,
    /// A colour of the table.
    Listed(u32),
    /// `0x2RRGGBB`: the colour itself.
    Given(Rgb),
}

impl ColourRef {
    /// The two forms of the file format: a decimal number, or `0x2` and six hexadecimal digits.
    /// Small letters are read too: the format does not allow them, and the official library has
    /// them.
    pub fn parse(text: &str) -> Option<Self> {
        if let Some(digits) = text.strip_prefix("0x2") {
            let six = digits.len() == 6;
            return six.then(|| number(digits, 16).map(|n| Self::Given(Rgb::from_number(n))))?;
        }
        Some(match number(text, 10)? {
            16 => Self::InUse,
            24 => Self::InUseEdge,
            n => Self::Listed(n),
        })
    }
}

/// As an LDraw file writes it.
impl fmt::Display for ColourRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InUse => f.write_str("16"),
            Self::InUseEdge => f.write_str("24"),
            Self::Listed(n) => write!(f, "{n}"),
            Self::Given(rgb) => write!(f, "0x2{rgb}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SurfaceLook {
    Plain,
    Chrome,
    Pearlescent,
    Rubber,
    MatteMetallic,
    Metal,
    /// The words after `MATERIAL`, one space apart. They are not checked.
    Material(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Colour {
    /// Empty for a direct or an edge colour.
    pub name: String,
    pub value: Rgb,
    pub edge: Rgb,
    /// 255 is solid.
    pub alpha: u8,
    pub luminance: u8,
    pub surface: SurfaceLook,
}

impl Colour {
    /// The specification gives a direct colour no edge colour; it gets its own.
    fn plain(value: Rgb) -> Self {
        Self {
            name: String::new(),
            value,
            edge: value,
            alpha: 255,
            luminance: 0,
            surface: SurfaceLook::Plain,
        }
    }
}

/// The `!COLOUR` lines of a file, by their number.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColourTable {
    colours: BTreeMap<u32, Colour>,
    /// In line order. A line with a problem gives no colour.
    pub diagnostics: Vec<Diagnostic>,
}

impl ColourTable {
    /// Reads every `!COLOUR` line; geometry and other commands are passed over. A number keeps its
    /// first definition: the specification says nothing of a second, so that one is a problem.
    pub fn read(bytes: &[u8]) -> Self {
        let mut table = Self::default();
        for line in numbered_lines(bytes) {
            let mut problems = Vec::new();
            if line.not_utf8 {
                problems.push(Problem::NotUtf8);
            }
            let mut words = line.text.split_whitespace();
            match words.next() {
                None | Some("1" | "2" | "3" | "4" | "5") => {}
                Some("0") => {
                    if words
                        .next()
                        .is_some_and(|w| w.eq_ignore_ascii_case("!COLOUR"))
                    {
                        match table.definition(words) {
                            Ok((code, _)) if table.colours.contains_key(&code) => {
                                problems.push(Problem::LineUnparsed)
                            }
                            Ok((code, colour)) => {
                                table.colours.insert(code, colour);
                            }
                            Err(problem) => problems.push(problem),
                        }
                    }
                }
                Some(_) => problems.push(Problem::LineUnparsed),
            }
            let at = |problem| Diagnostic {
                line: line.number,
                problem,
            };
            table.diagnostics.extend(problems.into_iter().map(at));
        }
        table
    }

    /// The words after `!COLOUR`: a name, then tags in any order, with `MATERIAL` last.
    fn definition<'a>(
        &self,
        mut words: impl Iterator<Item = &'a str>,
    ) -> Result<(u32, Colour), Problem> {
        use Problem::LineUnparsed as Bad;
        let name = words.next().ok_or(Bad)?.to_string();
        let (mut code, mut value, mut edge) = (None, None, None);
        let (mut alpha, mut luminance, mut surface) = (None, None, None);
        while let Some(tag) = words.next() {
            let tag = tag.to_ascii_uppercase();
            let mut word = || words.next().ok_or(Bad);
            // `replace` gives what was there before: a tag may stand only once.
            let twice = match tag.as_str() {
                "CODE" => {
                    let n = number(word()?, 10).ok_or(Bad)?;
                    code.replace(n).is_some()
                }
                "VALUE" => value.replace(Rgb::parse(word()?).ok_or(Bad)?).is_some(),
                "EDGE" => edge.replace(self.edge(word()?)?).is_some(),
                "ALPHA" => alpha.replace(byte(word()?)?).is_some(),
                "LUMINANCE" => luminance.replace(byte(word()?)?).is_some(),
                _ => {
                    let new = match tag.as_str() {
                        "CHROME" => SurfaceLook::Chrome,
                        "PEARLESCENT" => SurfaceLook::Pearlescent,
                        "RUBBER" => SurfaceLook::Rubber,
                        "MATTE_METALLIC" => SurfaceLook::MatteMetallic,
                        "METAL" => SurfaceLook::Metal,
                        "MATERIAL" => {
                            let rest: Vec<&str> = words.by_ref().collect();
                            if rest.is_empty() {
                                return Err(Bad);
                            }
                            SurfaceLook::Material(rest.join(" "))
                        }
                        _ => return Err(Bad),
                    };
                    surface.replace(new).is_some()
                }
            };
            if twice {
                return Err(Bad);
            }
        }
        let colour = Colour {
            name,
            value: value.ok_or(Bad)?,
            edge: edge.ok_or(Bad)?,
            alpha: alpha.unwrap_or(255),
            luminance: luminance.unwrap_or(0),
            surface: surface.unwrap_or(SurfaceLook::Plain),
        };
        Ok((code.ok_or(Bad)?, colour))
    }

    /// An edge is RGB, or the number of a colour defined above.
    fn edge(&self, text: &str) -> Result<Rgb, Problem> {
        if let Some(rgb) = Rgb::parse(text) {
            return Ok(rgb);
        }
        match ColourRef::parse(text).ok_or(Problem::LineUnparsed)? {
            ColourRef::Given(rgb) => Ok(rgb),
            ColourRef::Listed(n) => Ok(self.get(n).ok_or(Problem::ColourUnknown)?.value),
            // There is no colour in use to take one from.
            ColourRef::InUse | ColourRef::InUseEdge => Err(Problem::ColourUnknown),
        }
    }

    /// `LDConfig.ldr` also gives 16 and 24 a look, for a part that is used in no colour.
    pub fn get(&self, code: u32) -> Option<&Colour> {
        self.colours.get(&code)
    }

    pub fn iter(&self) -> impl Iterator<Item = (u32, &Colour)> {
        self.colours.iter().map(|(code, colour)| (*code, colour))
    }

    /// The colour a line is drawn in, inside a part that is used in the colour `current`.
    pub fn colour_for(&self, colour: ColourRef, current: &Colour) -> Result<Colour, Problem> {
        match colour {
            ColourRef::InUse => Ok(current.clone()),
            ColourRef::InUseEdge => Ok(Colour::plain(current.edge)),
            ColourRef::Given(rgb) => Ok(Colour::plain(rgb)),
            ColourRef::Listed(n) => self.get(n).cloned().ok_or(Problem::ColourUnknown),
        }
    }
}

fn byte(text: &str) -> Result<u8, Problem> {
    let n = number(text, 10).and_then(|n| u8::try_from(n).ok());
    n.ok_or(Problem::LineUnparsed)
}
