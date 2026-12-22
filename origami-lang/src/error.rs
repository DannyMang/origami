use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Serialize, Deserialize)]
pub enum Error {
    Missing {
        call: String,
        path: String,
        line: u32,
        near: Option<String>,
    },
    Unread {
        name: String,
        why: String,
    },
}

impl Error {
    pub fn line(&self) -> u32 {
        match self {
            Self::Missing { line, .. } => *line,
            Self::Unread { .. } => 0,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Missing { call, path, line, near } if call == "font" && crate::fonts::bare(path) => {
                if near.is_none() && path.to_lowercase().starts_with("pingfang") {
                    return write!(
                        f,
                        "line {line}: font(\"{path}\") comes with macOS, but in a format Origami cannot draw: use another font, or put a font file next to the script"
                    );
                }
                write!(
                    f,
                    "line {line}: font(\"{path}\") is not a font installed on this Mac, or a font file next to the script"
                )?;
                near.iter().try_for_each(|n| write!(f, ": did you mean \"{n}\"?"))
            }
            Self::Missing { call, path, line, .. } => write!(f, "line {line}: {call}(\"{path}\") points to a file that does not exist"),
            Self::Unread { name, why } => write!(f, "{name} {why}"),
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::*;

    // macOS keeps PingFang in a format of its own, so asking for it says so, unless a close name is installed
    #[test]
    fn pingfang_says_why() {
        let said = |near: Option<&str>| {
            let (call, path, near) = ("font".into(), "PingFang SC".into(), near.map(String::from));
            Error::Missing { call, path, line: 2, near }.to_string()
        };
        assert!(said(None).starts_with("line 2: font(\"PingFang SC\") comes with macOS, but in a format Origami cannot draw"));
        assert!(said(Some("PingFang TC")).ends_with("did you mean \"PingFang TC\"?"));
    }
}
