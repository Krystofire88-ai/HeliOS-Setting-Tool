//! One shape for every error: what broke, where, why, and how to fix it.

use std::fmt;

#[derive(Debug, Clone)]
pub struct Problem {
    pub what: String,
    pub place: String,
    pub why: String,
    pub fix: String,
}

pub type Result<T> = std::result::Result<T, Problem>;

pub fn problem(
    what: impl Into<String>,
    place: impl Into<String>,
    why: impl Into<String>,
    fix: impl Into<String>,
) -> Problem {
    Problem { what: what.into(), place: place.into(), why: why.into(), fix: fix.into() }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        writeln!(f, "error: {}", self.what)?;
        writeln!(f, "  where:  {}", self.place)?;
        writeln!(f, "  why:    {}", self.why)?;
        write!(f, "  fix:    {}", self.fix)
    }
}
