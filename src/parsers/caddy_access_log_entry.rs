use chrono::{DateTime, Utc};
use serde::{Deserialize, de::IgnoredAny};

use super::{
    access_log_entry::{AccessLogEntry, Client, Req, Res, Server, Upstream},
    deserializers::*,
};

#[derive(Debug, Deserialize)]
pub struct CaddyAccessLogEntry {
    pub hostname: String,

    #[serde(deserialize_with = "datetime_from_float_timestamp")]
    pub ts: DateTime<Utc>,

    pub request: Request,

    pub bytes_read: i64,

    pub duration: f64,

    pub size: i64,

    pub status: i32,

    pub upstream_addr: Option<String>,

    pub upstream_response_time: Option<f64>,

    pub upstream_status: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct Request {
    #[serde(deserialize_with = "optional_normalized_ip")]
    pub client_ip: Option<String>,

    #[serde(deserialize_with = "optional_normalized_string")]
    pub proto: Option<String>,

    #[serde(deserialize_with = "optional_normalized_string")]
    pub method: Option<String>,

    #[serde(deserialize_with = "optional_normalized_string")]
    pub host: Option<String>,

    #[serde(deserialize_with = "optional_normalized_string")]
    pub uri: Option<String>,

    pub headers: Headers,

    pub tls: Option<IgnoredAny>,
}

#[derive(Debug, Deserialize)]
pub struct Headers {
    #[serde(rename = "Referer")]
    pub referer: Option<Vec<String>>,

    #[serde(rename = "User-Agent")]
    pub user_agent: Option<Vec<String>>,

    #[serde(rename = "X-Forwarded-For")]
    pub forwarded_for: Option<Vec<String>>,
}

impl From<CaddyAccessLogEntry> for AccessLogEntry {
    fn from(entry: CaddyAccessLogEntry) -> Self {
        let request = entry.request;
        let scheme = if request.tls.is_some() {
            "https"
        } else {
            "http"
        };
        let (host, port) = match request.host.map(split_host) {
            Some((host, port)) => (Some(host), port),
            None => (None, None),
        };
        let port = port.or(match host {
            Some(_) if request.tls.is_some() => Some(443),
            Some(_) => Some(80),
            None => None,
        });

        Self {
            hostname: entry.hostname,
            ts: entry.ts,
            // Caddy has no equivalent of nginx' `$server_name`, so for
            // compatibility, this uses the `Host` header the client sent...
            server: Server {
                name: host.clone(),
                port,
            },
            client: Client {
                addr: request.client_ip,
                forwarded_for: join_header_values(request.headers.forwarded_for),
                referer: join_header_values(request.headers.referer),
                ua: join_header_values(request.headers.user_agent),
            },
            req: Req {
                host,
                length: Some(entry.bytes_read),
                method: request.method,
                proto: request.proto,
                scheme: Some(scheme.to_owned()),
                uri: request.uri,
            },
            res: Res {
                body_length: Some(entry.size),
                duration: Some(entry.duration),
                length: None,
                status: Some(entry.status),
            },
            upstream: Upstream {
                addr: entry.upstream_addr,
                bytes_received: None,
                bytes_sent: None,
                cache_status: None,
                connect_time: None,
                host: None,
                response_length: None,
                response_time: entry.upstream_response_time,
                status: entry.upstream_status,
            },
        }
    }
}

/// Caddy logs headers as a list of values, as a header can be sent more than
/// once. nginx joins those into a single string, so this does the same.
fn join_header_values(values: Option<Vec<String>>) -> Option<String> {
    let joined = values?.join(", ");
    let trimmed = joined.trim();

    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

/// Caddy logs the `Host` header as the client sent it. nginx' `$host` is
/// lowercased and never has a port, so this makes Caddy's hosts look the same,
/// and returns the port separately, if the header had a valid one.
fn split_host(host: String) -> (String, Option<i32>) {
    let (name, port) = match host.rsplit_once(':') {
        Some((name, port))
            if !port.is_empty()
                && port.bytes().all(|b| b.is_ascii_digit())
                // A colon in the remaining name means it's an IPv6 address,
                // and those only have a port if they're wrapped in brackets.
                && (!name.contains(':') || name.ends_with(']')) =>
        {
            (name, port.parse().ok().filter(|p| (1..=65535).contains(p)))
        }
        _ => (host.as_str(), None),
    };

    (name.to_ascii_lowercase(), port)
}

#[cfg(test)]
mod test {
    use super::*;

    // These are datagrams captured from Caddy 2.11.9, running with the config
    // from `docs/caddy_config.md`.
    const STATIC: &str = r#"{"level":"info","ts":1797780706.8691578,"logger":"http.log.access.log0","msg":"handled request","request":{"remote_ip":"127.0.0.1","remote_port":"51677","client_ip":"127.0.0.1","proto":"HTTP/1.1","method":"GET","host":"LocalHost:18080","uri":"/static?a=1","headers":{"User-Agent":["curl/8.14.1"],"Accept":["*/*"],"Referer":["http://example.com/x"],"X-Forwarded-For":["203.0.113.9","198.51.100.7"]}},"bytes_read":0,"user_id":"","duration":0.000326458,"size":4,"status":200,"resp_headers":{"Server":["Caddy"],"Content-Type":["text/plain; charset=utf-8"]},"upstream_status":null,"upstream_response_time":null,"upstream_addr":null,"hostname":"caddy-01"}
"#;
    const UPSTREAM_TLS: &str = r#"{"level":"info","ts":1797780706.894094,"logger":"http.log.access.log1","msg":"handled request","request":{"remote_ip":"::1","remote_port":"51678","client_ip":"::1","proto":"HTTP/2.0","method":"POST","host":"localhost:18443","uri":"/proxy/thing","headers":{"Content-Length":["11"],"Content-Type":["application/x-www-form-urlencoded"],"User-Agent":["curl/8.14.1"],"Accept":["*/*"]},"tls":{"resumed":false,"version":772,"cipher_suite":4867,"proto":"h2","server_name":"localhost","ech":false}},"bytes_read":11,"user_id":"","duration":0.000638667,"size":8,"status":200,"resp_headers":{"Server":["Caddy"],"Date":["Sun, 20 Dec 2026 15:31:46 GMT"],"Content-Length":["8"],"Via":["1.1 Caddy"],"Alt-Svc":["h3=\":18443\"; ma=2592000"],"Content-Type":["text/plain; charset=utf-8"]},"upstream_status":200,"upstream_response_time":0.000544209,"upstream_addr":"127.0.0.1:18081","hostname":"caddy-01"}
"#;

    fn parse(json: &str) -> AccessLogEntry {
        serde_json::from_str::<CaddyAccessLogEntry>(json)
            .expect("valid Caddy access log entry")
            .into()
    }

    #[test]
    fn converts_static_request() {
        let entry = parse(STATIC);

        assert_eq!("caddy-01", entry.hostname);
        assert_eq!(1797780706869158, entry.ts.timestamp_micros());
        assert_eq!(Some("localhost"), entry.server.name.as_deref());
        assert_eq!(Some(18080), entry.server.port);
        assert_eq!(Some("127.0.0.1"), entry.client.addr.as_deref());
        assert_eq!(
            Some("203.0.113.9, 198.51.100.7"),
            entry.client.forwarded_for.as_deref()
        );
        assert_eq!(
            Some("http://example.com/x"),
            entry.client.referer.as_deref()
        );
        assert_eq!(Some("curl/8.14.1"), entry.client.ua.as_deref());
        assert_eq!(Some("localhost"), entry.req.host.as_deref());
        assert_eq!(Some(0), entry.req.length);
        assert_eq!(Some("GET"), entry.req.method.as_deref());
        assert_eq!(Some("HTTP/1.1"), entry.req.proto.as_deref());
        assert_eq!(Some("http"), entry.req.scheme.as_deref());
        assert_eq!(Some("/static?a=1"), entry.req.uri.as_deref());
        assert_eq!(Some(4), entry.res.body_length);
        assert_eq!(Some(0.000326458), entry.res.duration);
        assert_eq!(Some(200), entry.res.status);
        assert_eq!(None, entry.upstream.addr);
        assert_eq!(None, entry.upstream.response_time);
        assert_eq!(None, entry.upstream.status);
    }

    #[test]
    fn converts_proxied_tls_request() {
        let entry = parse(UPSTREAM_TLS);

        assert_eq!(Some("localhost"), entry.server.name.as_deref());
        assert_eq!(Some(18443), entry.server.port);
        assert_eq!(Some("::1"), entry.client.addr.as_deref());
        assert_eq!(None, entry.client.forwarded_for);
        assert_eq!(None, entry.client.referer);
        assert_eq!(Some("localhost"), entry.req.host.as_deref());
        assert_eq!(Some(11), entry.req.length);
        assert_eq!(Some("HTTP/2.0"), entry.req.proto.as_deref());
        assert_eq!(Some("https"), entry.req.scheme.as_deref());
        assert_eq!(Some("127.0.0.1:18081"), entry.upstream.addr.as_deref());
        assert_eq!(Some(0.000544209), entry.upstream.response_time);
        assert_eq!(Some(200), entry.upstream.status);
    }

    #[test]
    fn uses_default_port_for_scheme_without_port_in_host() {
        let entry = parse(&STATIC.replace("LocalHost:18080", "localhost"));
        assert_eq!(Some(80), entry.server.port);

        let entry = parse(&UPSTREAM_TLS.replace("localhost:18443", "localhost"));
        assert_eq!(Some(443), entry.server.port);
    }

    #[test]
    fn upstream_fields_are_optional() {
        let json = STATIC.replace(
            r#""upstream_status":null,"upstream_response_time":null,"upstream_addr":null,"#,
            "",
        );
        assert_ne!(STATIC, json);

        let entry = parse(&json);
        assert_eq!(None, entry.upstream.addr);
        assert_eq!(None, entry.upstream.status);
    }

    #[test]
    fn is_err_without_hostname() {
        let json = STATIC.replace(r#","hostname":"caddy-01""#, "");
        assert_ne!(STATIC, json);

        let deserialized = serde_json::from_str::<CaddyAccessLogEntry>(&json);
        assert!(deserialized.is_err());
    }

    #[test]
    fn is_err_for_other_caddy_logs() {
        let json = r#"{"level":"info","ts":1797780128.771604,"logger":"http.log","msg":"server running","name":"srv0","protocols":["h1","h2","h3"],"hostname":"caddy-01"}"#;
        let deserialized = serde_json::from_str::<CaddyAccessLogEntry>(json);
        assert!(deserialized.is_err());
    }

    #[test]
    fn splits_hosts() {
        for (host, expected_name, expected_port) in [
            ("example.com", "example.com", None),
            ("Example.COM:8443", "example.com", Some(8443)),
            ("[2001:db8::1]:8443", "[2001:db8::1]", Some(8443)),
            ("[2001:db8::1]", "[2001:db8::1]", None),
            ("2001:db8::1", "2001:db8::1", None),
            ("example.com:99999", "example.com", None),
        ] {
            assert_eq!(
                (expected_name.to_owned(), expected_port),
                split_host(host.to_owned())
            );
        }
    }
}
