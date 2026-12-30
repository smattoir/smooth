//! What is remembered from one run to the next, besides the settings.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// The emojis used last, the newest first.
    pub signs: Vec<String>,
}
