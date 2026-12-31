//! Portable Prisme connectors. No Windows, UI, secrets or network dependencies.
use serde_json::{json, Value};
use std::sync::LazyLock;
static BOOK: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../sources.json")).expect("gallery catalogue"));
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bank {
    Steam,
    Coverr,
}
pub struct Item {
    pub id: String,
    pub title: String,
    pub thumb: String,
    pub file: String,
    pub size: [u32; 2],
}
fn encode(v: &str) -> String {
    v.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
impl Bank {
    fn spec(self) -> &'static Value {
        &BOOK[match self {
            Self::Steam => "steam-atelier",
            Self::Coverr => "coverr",
        }]
    }
    pub fn header(self) -> &'static str {
        self.spec()["key"]["name"].as_str().unwrap()
    }
    pub fn signup(self) -> &'static str {
        self.spec()["key"]["page"].as_str().unwrap()
    }
    pub fn page(self, id: &str) -> String {
        self.spec()["page"].as_str().unwrap().replace("{id}", id)
    }
    pub fn valid(self, id: &str) -> bool {
        !id.is_empty() && id.len() < 100 && id.bytes().all(|b| b.is_ascii_digit() || self == Self::Coverr && (b.is_ascii_alphabetic() || b == b'-' || b == b'_'))
    }
    pub fn media(self, url: &str) -> bool {
        let Some((host, _)) = url.strip_prefix("https://").and_then(|u| u.split_once('/')) else { return false };
        !url.contains(|c: char| c.is_control() || c.is_whitespace() || c == '\\') && self.spec()["hosts"].as_array().unwrap().iter().skip(1).any(|h| h == host)
    }
    pub fn query(self, q: &str, page: i64) -> String {
        let spec = &self.spec()["search"];
        let url = spec["url"].as_str().unwrap();
        let mut args = spec["imposed"].clone();
        for src in [&spec["usual"], &spec["sorts"][if q.is_empty() { "popular" } else { "relevant" }]] {
            for (k, v) in src.as_object().unwrap() {
                if let (Some(a), Some(b)) = (args[k].as_array_mut(), v.as_array()) {
                    a.extend_from_slice(b)
                } else {
                    args[k] = v.clone()
                }
            }
        }
        if !q.is_empty() {
            args[spec["text"].as_str().unwrap()] = json!(q);
        }
        if self == Self::Steam {
            args["page"] = json!(page);
            return format!("{url}?input_json={}", encode(&args.to_string()));
        }
        args["page"] = json!(page - 1);
        let params = args
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| format!("{k}={}", encode(&v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_string()).replace("{and}", ""))))
            .collect::<Vec<_>>()
            .join("&");
        format!("{url}?{params}")
    }
    pub fn parse(self, answer: &Value) -> Option<Vec<Item>> {
        let spec = &self.spec()["answer"];
        let items = answer.pointer(spec["items"].as_str()?)?.as_array()?;
        Some(
            items
                .iter()
                .filter_map(|v| {
                    let field = |k: &str| v.pointer(spec["fields"][k].as_str()?).and_then(Value::as_str);
                    let id = field("id")?;
                    let title = field("title")?;
                    if !self.valid(id) || title.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| BOOK["never"].as_array().unwrap().iter().any(|b| b == w)) {
                        return None;
                    }
                    let (thumb, file, size) = match self {
                        Self::Steam => {
                            let tags = v["tags"].as_array()?;
                            let has = |s: &str| tags.iter().any(|t| t["tag"] == s);
                            if v["result"] != 1
                                || v.get("consumer_appid").or_else(|| v.get("consumer_app_id"))? != 431960
                                || !has("Everyone")
                                || ["Mature", "Questionable", "Application", "Asset", "Preset", "Girls"].iter().any(|s| has(s))
                                || ["banned", "maybe_inappropriate_sex", "maybe_inappropriate_violence"].iter().any(|k| v[*k] == true)
                                || !(v["content_descriptorids"].is_null() || v["content_descriptorids"].as_array().is_some_and(Vec::is_empty))
                            {
                                return None;
                            }
                            let size = tags
                                .iter()
                                .find_map(|t| {
                                    let (w, h) = t["tag"].as_str()?.rsplit_once(" x ")?;
                                    Some([w.split_whitespace().last()?.parse().ok()?, h.parse().ok()?])
                                })
                                .unwrap_or_default();
                            (field("preview")?, "", size)
                        }
                        Self::Coverr => {
                            let file = field("file")?;
                            if v["is_premium"] == true || v["is_ai_generated"] == true || !self.media(file) {
                                return None;
                            }
                            let dim = |k: &str| v[k].as_u64().unwrap_or_default().min(65535) as u32;
                            (field("thumb")?, file, [dim("max_width"), dim("max_height")])
                        }
                    };
                    self.media(thumb).then(|| Item { id: id.into(), title: title.chars().take(120).collect(), thumb: thumb.into(), file: file.into(), size })
                })
                .take(30)
                .collect(),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn safe_steam() {
        let b = Bank::Steam;
        let mut v = json!({"response":{"publishedfiledetails":[{"result":1,"consumer_appid":431960,"publishedfileid":"345","title":"Lake","preview_url":"https://images.steamusercontent.com/1","tags":[{"tag":"Everyone"},{"tag":"1920 x 1080"}]}]}});
        assert_eq!(b.parse(&v).unwrap()[0].size, [1920, 1080]);
        v["response"]["publishedfiledetails"][0]["tags"][1]["tag"] = json!("Mature");
        assert!(b.parse(&v).unwrap().is_empty());
        assert!(b.query("x&key=z", 1).contains("x%26key%3Dz"));
    }
    #[test]
    fn free_video() {
        let b = Bank::Coverr;
        let mut v = json!({"hits":[{"id":"abc","title":"Lake","thumbnail":"https://cdn.coverr.co/t","urls":{"mp4_download":"https://storage.coverr.co/v"}}]});
        assert_eq!(b.parse(&v).unwrap().len(), 1);
        v["hits"][0]["is_premium"] = json!(true);
        assert!(b.parse(&v).unwrap().is_empty());
        assert!(!b.media("https://cdn.coverr.co.bad.com/x"));
        assert!(b.query("sea", 1).contains("page=0"));
    }
}
