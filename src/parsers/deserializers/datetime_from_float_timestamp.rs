use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer};

pub fn datetime_from_float_timestamp<'de, D>(deserializer: D) -> Result<DateTime<Utc>, D::Error>
where
    D: Deserializer<'de>,
{
    let seconds: f64 = Deserialize::deserialize(deserializer)?;

    // Microseconds are all PostgreSQL can store anyway, and unlike nanoseconds,
    // they still fit into a f64 without losing precision.
    DateTime::from_timestamp_micros((seconds * 1_000_000.0).round() as i64)
        .ok_or_else(|| serde::de::Error::custom("timestamp is out of range"))
}

#[cfg(test)]
mod test {
    use super::*;

    use chrono::NaiveDate;
    use serde::Deserialize;

    #[derive(Debug, Deserialize)]
    struct TestStruct {
        #[serde(deserialize_with = "datetime_from_float_timestamp")]
        pub ts: DateTime<Utc>,
    }

    #[test]
    fn parses_timestamp_correctly() {
        let json = r#"{"ts": 1797780358.418838}"#;
        let deserialized: TestStruct = serde_json::from_str(json).unwrap();

        let expected_dt = DateTime::<Utc>::from_naive_utc_and_offset(
            NaiveDate::from_ymd_opt(2026, 12, 20)
                .expect("date is always valid")
                .and_hms_micro_opt(15, 25, 58, 418838)
                .expect("time is always valid"),
            Utc,
        );

        assert_eq!(expected_dt, deserialized.ts);
    }

    #[test]
    fn is_err_if_out_of_range() {
        let json = r#"{"ts": 1e300}"#;
        let deserialized = serde_json::from_str::<TestStruct>(json);
        assert!(deserialized.is_err());
    }

    #[test]
    fn is_err_for_strings() {
        let json = r#"{"ts": "2026-12-20T15:25:58Z"}"#;
        let deserialized = serde_json::from_str::<TestStruct>(json);
        assert!(deserialized.is_err());
    }
}
