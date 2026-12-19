use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use wealthfolio_core::activities::Activity;

pub use wealthfolio_core::activities::REFUND_OF_METADATA_KEY;

/// A refund names at most this many purchases.
pub const MAX_REFUND_ORIGINALS: usize = 20;

/// The purchases a refund names in `metadata.refund_of`, in stored order,
/// without blanks or repeats. Ids that no longer exist are the caller's to
/// skip.
pub fn refund_original_ids(activity: &Activity) -> Vec<String> {
    refund_ids_in_metadata(activity.metadata.as_ref())
}

/// `refund_original_ids` over a stored metadata blob.
pub fn refund_ids_in_metadata(metadata: Option<&Value>) -> Vec<String> {
    let Some(ids) = metadata
        .and_then(|metadata| metadata.get(REFUND_OF_METADATA_KEY))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::with_capacity(ids.len());
    for id in ids.iter().filter_map(Value::as_str).map(str::trim) {
        if !id.is_empty() && !out.iter().any(|seen| seen == id) {
            out.push(id.to_string());
        }
    }
    out
}

/// The refund's metadata with `refund_of` set to these ids, or without the
/// key when there are none. Other keys are kept; an emptied object becomes
/// `None`, as stored metadata is.
pub fn metadata_with_refund_of(metadata: Option<&Value>, original_ids: &[String]) -> Option<Value> {
    let mut map = match metadata {
        Some(Value::Object(map)) => map.clone(),
        _ => Map::new(),
    };
    if original_ids.is_empty() {
        map.remove(REFUND_OF_METADATA_KEY);
    } else {
        map.insert(
            REFUND_OF_METADATA_KEY.to_string(),
            Value::Array(original_ids.iter().cloned().map(Value::String).collect()),
        );
    }
    (!map.is_empty()).then_some(Value::Object(map))
}

/// One line of a link, as the spending lists show it. `amount` is the line's
/// absolute amount in its own `currency`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefundLinkLine {
    pub id: String,
    pub account_id: String,
    pub activity_date: DateTime<Utc>,
    /// The bank's text: the description, else the note.
    pub label: Option<String>,
    pub amount: f64,
    pub currency: String,
}

/// A purchase a refund pays back, with the part of the refund that goes to it
/// (the refund shared across its purchases in proportion to their amounts).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefundLinkOriginal {
    #[serde(flatten)]
    pub line: RefundLinkLine,
    pub refunded: f64,
}

/// A linked refund and the purchases it pays back that still exist.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefundLink {
    pub refund: RefundLinkLine,
    pub originals: Vec<RefundLinkOriginal>,
}

/// A purchase the refund could be linked to, best match first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefundLinkCandidate {
    #[serde(flatten)]
    pub line: RefundLinkLine,
    /// What other refunds already pay back of this purchase.
    pub refunded_elsewhere: f64,
    /// Already one of this refund's purchases.
    pub linked: bool,
    /// The purchase's spending category, when it has a single one.
    pub category_id: Option<String>,
    /// How many spending categories its split lines use (0 without splits).
    pub split_count: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefundLinkCandidatesRequest {
    pub refund_id: String,
    /// Narrows to purchases whose label contains this text, at any date
    /// before the refund; without it, the year before the refund.
    #[serde(default)]
    pub search: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkRefundRequest {
    pub refund_id: String,
    pub original_ids: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn activity(metadata: Option<Value>) -> Activity {
        serde_json::from_value(json!({
            "id": "refund",
            "accountId": "account",
            "activityType": "CREDIT",
            "status": "POSTED",
            "activityDate": "2026-01-01T00:00:00Z",
            "currency": "EUR",
            "isUserModified": false,
            "needsReview": false,
            "createdAt": "2026-01-01T00:00:00Z",
            "updatedAt": "2026-01-01T00:00:00Z",
            "metadata": metadata,
        }))
        .expect("activity")
    }

    #[test]
    fn original_ids_skip_blanks_repeats_and_non_strings() {
        let refund = activity(Some(json!({ "refund_of": ["a", " ", "b", "a", 3, " c "] })));
        assert_eq!(refund_original_ids(&refund), vec!["a", "b", "c"]);
        assert!(refund_original_ids(&activity(None)).is_empty());
        assert!(refund_original_ids(&activity(Some(json!({ "refund_of": "a" })))).is_empty());
    }

    #[test]
    fn setting_and_clearing_keeps_other_keys() {
        let stored = json!({ "flow": { "is_external": true } });
        let linked = metadata_with_refund_of(Some(&stored), &["p1".into(), "p2".into()]).unwrap();
        assert_eq!(linked["refund_of"], json!(["p1", "p2"]));
        assert_eq!(linked["flow"]["is_external"], json!(true));
        let unlinked = metadata_with_refund_of(Some(&linked), &[]).unwrap();
        assert_eq!(unlinked, stored);
        let only_link = json!({ "refund_of": ["p1"] });
        assert_eq!(metadata_with_refund_of(Some(&only_link), &[]), None);
    }
}
