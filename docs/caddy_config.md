# Caddy configuration

Fair disclaimer: Caddy was bolted on afterwards, so the database structure defaults to what nginx has. However, it should work fine for most usecases.

Caddy 2.8 or newer is required. The bridge only understands Caddy's default JSON access log format, sent as one log entry per datagram. The following [snippet][caddy-snippets] can be defined once at the top of the `Caddyfile`:

```
(postgres_bridge_log) {
	log {
		output net udp/nginx-syslog-bridge.example.com:514
		format append {
			hostname {system.hostname}
			wrap json
		}
	}

	log_append upstream_addr {http.reverse_proxy.upstream.hostport}
	log_append upstream_response_time {http.reverse_proxy.upstream.duration}
	log_append upstream_status {http.reverse_proxy.status_code}
}
```

To send access log entries, import the snippet in every site block that should be logged:

```
example.com {
	import postgres_bridge_log
	reverse_proxy 127.0.0.1:8080
}
```

If Caddy and the bridge run on the same host and the bridge listens on a unix socket, use `output net unixgram//var/run/wsalpg.sock` instead.

Some rules for this to work:

- Do not change any of the `json` encoder's settings or use `filter` to rename fields. The bridge expects the default key names, timestamps as `unix_seconds_float`, and durations in `seconds`.
- The `hostname` field is required, as Caddy does not log the name of the machine it's running on by itself. Log entries without it will be dropped.
- The three `log_append` lines are optional. Without them, all upstream columns will be empty.

Caddy doesn't provide anything for `res_length`, `upstream_bytes_received`, `upstream_bytes_sent`, `upstream_cache_status`, `upstream_connect_time`, `upstream_host`, and `upstream_response_length`. These columns are always empty for requests logged by Caddy. Additionaly, there are three differences to rows logged by nginx:

- `server_name` and `server_port` are taken from the `Host` header the client sent, as Caddy has no equivalent of nginx' `server_name`. If the header has no port, `server_port` is the default port of the scheme (80 or 443).
- `req_length` only counts the bytes of the request body. For nginx, it also includes the request line and the headers.
- `upstream_addr` is the upstream as Caddy dialed it, so it is a hostname instead of an IP address if the upstream is configured with one.

[caddy-snippets]: https://caddyserver.com/docs/caddyfile/concepts#snippets
