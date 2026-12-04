use chrono::{DateTime, FixedOffset, Local, NaiveDateTime, TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const FORMAT: &str = "honse-tracker/idle-career";
pub const FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Callback {
    End,
    Result,
}

impl Callback {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::End => "end",
            Self::Result => "result",
        }
    }

    #[must_use]
    pub fn response_type(self) -> &'static str {
        match self {
            Self::End => "IdleSingleModeEndResponse",
            Self::Result => "IdleSingleModeResultResponse",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub plugin_version: String,
    pub callback: Callback,
    pub response_type: String,
}

impl Source {
    #[must_use]
    pub fn new(callback: Callback, plugin_version: &str) -> Self {
        Self {
            plugin_version: plugin_version.to_string(),
            callback,
            response_type: callback.response_type().to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unreadable {
    pub at: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CareerDocument {
    format: String,
    format_version: u32,
    captured_at: DateTime<FixedOffset>,
    source: Source,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vet: Option<Value>,
    unreadable: Vec<Unreadable>,
    response: Value,
}

#[derive(Debug)]
pub enum FormatError {
    Json(serde_json::Error),
    NotACareer,
    UnsupportedVersion(u32),
}

impl std::fmt::Display for FormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Json(e) => write!(f, "not valid JSON: {e}"),
            Self::NotACareer => write!(f, "not a {FORMAT} file"),
            Self::UnsupportedVersion(v) => {
                write!(f, "format version {v} is newer than this reader ({FORMAT_VERSION})")
            }
        }
    }
}

impl std::error::Error for FormatError {}

const IDENTIFYING_FIELDS: &[&str] = &["viewer_id", "owner_viewer_id", "viewerId", "ownerViewerId"];

const FILE_STAMP: &str = "%Y%m%d_%H%M%S";

impl CareerDocument {
    #[must_use]
    pub fn capture(
        source: Source,
        captured_at: DateTime<FixedOffset>,
        mut response: Value,
        unreadable: Vec<Unreadable>,
    ) -> Self {
        scrub(&mut response);
        Self {
            format: FORMAT.to_string(),
            format_version: FORMAT_VERSION,
            captured_at,
            source,
            unreadable,
            response,
            vet: None,
        }
    }

    #[must_use]
    pub fn with_vet(mut self, mut vet: Value) -> Self {
        scrub(&mut vet);
        self.vet = Some(vet);
        self
    }

    pub fn parse(file_name: &str, text: &str) -> Result<Self, FormatError> {
        let value: Value = serde_json::from_str(text).map_err(FormatError::Json)?;
        match value.get("format").and_then(Value::as_str) {
            Some(FORMAT) => {
                let version = value.get("format_version").and_then(Value::as_u64).unwrap_or(0);
                if version > u64::from(FORMAT_VERSION) {
                    return Err(FormatError::UnsupportedVersion(
                        u32::try_from(version).unwrap_or(u32::MAX),
                    ));
                }
                serde_json::from_value(value).map_err(FormatError::Json)
            }
            Some(_) => Err(FormatError::NotACareer),
            None => Self::from_legacy(file_name, value).ok_or(FormatError::NotACareer),
        }
    }

    fn from_legacy(file_name: &str, mut value: Value) -> Option<Self> {
        let callback = match value.get("honse_source")?.as_str()? {
            "end" => Callback::End,
            "result" => Callback::Result,
            _ => return None,
        };
        let plugin_version = value.get("honse_tracker_version")?.as_str()?.to_string();
        let captured_at = captured_at_from_file_name(file_name)?;
        let map = value.as_object_mut()?;
        map.retain(|key, _| !key.starts_with("honse_"));
        Some(Self {
            format: FORMAT.to_string(),
            format_version: FORMAT_VERSION,
            captured_at,
            source: Source::new(callback, &plugin_version),
            unreadable: Vec::new(),
            response: value,
            vet: None,
        })
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    #[must_use]
    pub fn file_name(&self) -> String {
        let stamp = self.captured_at.format(FILE_STAMP);
        let callback = self.source.callback.as_str();
        match self.card_id() {
            Some(card) => format!("{stamp}-card{card}-{callback}.json"),
            None => format!("{stamp}-{callback}.json"),
        }
    }

    #[must_use]
    pub fn captured_at(&self) -> DateTime<FixedOffset> {
        self.captured_at
    }

    #[must_use]
    pub fn source(&self) -> &Source {
        &self.source
    }

    #[must_use]
    pub fn unreadable(&self) -> &[Unreadable] {
        &self.unreadable
    }

    #[must_use]
    pub fn response(&self) -> &Value {
        &self.response
    }

    #[must_use]
    pub fn vet(&self) -> Option<&Value> {
        self.vet.as_ref()
    }

    #[must_use]
    pub fn card_id(&self) -> Option<i64> {
        self.response.pointer("/data/end_info/chara_info/card_id")?.as_i64()
    }
}

fn scrub(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.retain(|key, _| !IDENTIFYING_FIELDS.contains(&key.as_str()));
            map.values_mut().for_each(scrub);
        }
        Value::Array(items) => items.iter_mut().for_each(scrub),
        _ => {}
    }
}

fn captured_at_from_file_name(file_name: &str) -> Option<DateTime<FixedOffset>> {
    let stamp = file_name.split('-').next()?;
    let naive = NaiveDateTime::parse_from_str(stamp, FILE_STAMP).ok()?;
    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|local| local.fixed_offset())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const EXAMPLE: &str = include_str!("../../../docs/idle-career-format.example.json");

    fn stamp() -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339("2026-09-02T01:24:56-04:00").expect("a valid stamp")
    }

    #[test]
    fn the_example_round_trips() {
        let parsed = CareerDocument::parse("x.json", EXAMPLE).expect("the example parses");
        assert_eq!(parsed.source().callback, Callback::End);
        assert_eq!(parsed.source().plugin_version, "0.4.0");
        assert_eq!(parsed.captured_at(), stamp());
        assert_eq!(parsed.card_id(), Some(100_702));
        assert_eq!(parsed.unreadable().len(), 1);

        let rebuilt = CareerDocument::capture(
            Source::new(Callback::End, "0.4.0"),
            stamp(),
            parsed.response().clone(),
            parsed.unreadable().to_vec(),
        );
        let rebuilt = match parsed.vet() {
            Some(vet) => rebuilt.with_vet(vet.clone()),
            None => rebuilt,
        };
        assert_eq!(rebuilt, parsed, "capture builds what parse read");

        let written = rebuilt.to_json().expect("serialises");
        let again = CareerDocument::parse("x.json", &written).expect("reads its own output");
        assert_eq!(again, parsed);
        let example: Value = serde_json::from_str(EXAMPLE).expect("json");
        let ours: Value = serde_json::from_str(&written).expect("json");
        assert_eq!(
            ours, example,
            "the example on disk is byte-for-byte what we write, modulo whitespace"
        );
    }

    #[test]
    fn the_account_id_is_stripped_at_every_depth() {
        let response = json!({
            "owner_viewer_id": 413,
            "data": {
                "end_info": { "chara_info": { "owner_viewer_id": 413, "card_id": 100702 } },
                "list": [ { "viewer_id": 413 }, { "ownerViewerId": 413, "keep": 1 } ]
            }
        });
        let doc = CareerDocument::capture(Source::new(Callback::End, "0"), stamp(), response, Vec::new());
        let text = doc.response().to_string();
        assert!(!text.contains("413"), "{text}");
        assert!(!text.contains("viewer"), "{text}");
        assert_eq!(doc.card_id(), Some(100_702), "everything else survives");
        assert_eq!(doc.response()["data"]["list"][1]["keep"], 1);
    }

    #[test]
    fn the_vet_is_carried_and_scrubbed() {
        let response = json!({ "data": { "end_info": { "chara_info": { "card_id": 100702 } } } });
        let vet = json!({
            "trained_chara_id": 42,
            "viewer_id": 413,
            "owner_viewer_id": 413,
            "succession_chara_array": [ { "owner_viewer_id": 413, "card_id": 100101 } ]
        });
        let doc = CareerDocument::capture(Source::new(Callback::End, "0"), stamp(), response, Vec::new()).with_vet(vet);

        let written = doc.to_json().expect("serialises");
        assert!(!written.contains("413"), "{written}");
        assert!(!written.contains("viewer"), "{written}");

        let again = CareerDocument::parse("x.json", &written).expect("reads its own output");
        let vet = again.vet().expect("the vet survives");
        assert_eq!(vet["trained_chara_id"], 42);
        assert_eq!(vet["succession_chara_array"][0]["card_id"], 100101);
        assert_eq!(again, doc, "vet and all");
    }

    #[test]
    fn a_document_without_a_vet_omits_the_key() {
        let doc = CareerDocument::capture(
            Source::new(Callback::End, "0"),
            stamp(),
            json!({ "data": {} }),
            Vec::new(),
        );
        let written = doc.to_json().expect("serialises");
        assert!(!written.contains("\"vet\""), "{written}");
        assert_eq!(CareerDocument::parse("x.json", &written).expect("parses").vet(), None);
    }

    #[test]
    fn the_stamp_and_card_name_the_file() {
        let response = json!({ "data": { "end_info": { "chara_info": { "card_id": 101_302 } } } });
        let doc = CareerDocument::capture(Source::new(Callback::Result, "0"), stamp(), response, Vec::new());
        assert_eq!(doc.file_name(), "20260902_012456-card101302-result.json");
    }

    #[test]
    fn a_response_without_a_card_id_still_gets_a_name() {
        for response in [
            json!({}),
            json!({ "data": {} }),
            json!({ "data": { "end_info": null } }),
        ] {
            let doc = CareerDocument::capture(Source::new(Callback::End, "0"), stamp(), response, Vec::new());
            assert_eq!(doc.card_id(), None);
            assert_eq!(doc.file_name(), "20260902_012456-end.json");
        }
    }

    #[test]
    fn a_pre_format_file_is_lifted_into_the_envelope() {
        let legacy = json!({
            "data": { "end_info": { "chara_info": { "card_id": 100702 } } },
            "honse_source": "result",
            "honse_tracker_version": "0.3.0"
        })
        .to_string();
        let doc = CareerDocument::parse("20260901_220752-card100702-result.json", &legacy).expect("lifts");
        assert_eq!(doc.source().callback, Callback::Result);
        assert_eq!(doc.source().plugin_version, "0.3.0");
        assert_eq!(
            doc.captured_at().format("%Y-%m-%d %H:%M:%S").to_string(),
            "2026-09-01 22:07:52"
        );
        assert_eq!(doc.card_id(), Some(100_702));
        assert!(doc.response().get("honse_source").is_none(), "ours, not theirs");
        assert!(doc.unreadable().is_empty());
        assert_eq!(
            doc.file_name(),
            "20260901_220752-card100702-result.json",
            "the name survives a rewrite"
        );
    }

    #[test]
    fn what_is_not_a_career_is_refused() {
        let refused = |name: &str, text: &str| CareerDocument::parse(name, text).expect_err("refused");
        assert!(matches!(refused("x.json", "not json"), FormatError::Json(_)));
        assert!(matches!(
            refused("x.json", r#"{"format":"something-else"}"#),
            FormatError::NotACareer
        ));
        assert!(
            matches!(refused("x.json", r#"{"data":{}}"#), FormatError::NotACareer),
            "no honse_ keys"
        );
        assert!(
            matches!(
                refused(
                    "renamed.json",
                    r#"{"data":{},"honse_source":"end","honse_tracker_version":"0.3.0"}"#
                ),
                FormatError::NotACareer
            ),
            "a renamed legacy file has no recoverable stamp"
        );
        let future = format!(r#"{{"format":"{FORMAT}","format_version":{}}}"#, FORMAT_VERSION + 1);
        assert!(matches!(refused("x.json", &future), FormatError::UnsupportedVersion(_)));
    }
}
