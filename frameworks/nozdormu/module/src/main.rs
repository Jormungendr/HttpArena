mod json;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use bytes::BytesMut;
use clap::Parser;
use json::{DatasetItem, load_dataset, serialize_items_into};
use mimalloc::MiMalloc;
use nozdormu_edge::{
    EdgeConfig, EdgeModule, EdgeRuntime, ModuleCapabilities, ModuleRegistry, ModuleRequest,
    ModuleResponse,
};

#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;

const DATASET_PATH: &str = "/data/dataset.json";
const MAX_SPEC_BODY_BYTES: usize = 25 * 1024 * 1024;

#[derive(Debug, Parser)]
struct Cli {
    #[arg(long)]
    config: PathBuf,
}

#[inline]
fn parse_i64_bytes(bytes: &[u8]) -> Option<i64> {
    if bytes.is_empty() {
        return None;
    }
    let (neg, digits) = match bytes[0] {
        b'-' => (true, &bytes[1..]),
        b'+' => (false, &bytes[1..]),
        _ => (false, bytes),
    };
    if digits.is_empty() {
        return None;
    }
    let mut acc: u64 = 0;
    for &b in digits {
        if !b.is_ascii_digit() {
            return None;
        }
        acc = acc.checked_mul(10)?.checked_add(u64::from(b - b'0'))?;
    }
    if neg {
        if acc == (i64::MAX as u64) + 1 {
            Some(i64::MIN)
        } else {
            i64::try_from(acc).ok().map(|v| -v)
        }
    } else {
        i64::try_from(acc).ok()
    }
}

#[inline]
fn write_i64_into(mut val: i64, out: &mut BytesMut) {
    out.clear();
    if val == 0 {
        out.extend_from_slice(b"0");
        return;
    }
    let mut buf = [0u8; 24];
    let mut i = buf.len();
    let neg = val < 0;
    let mut abs = val.unsigned_abs();
    while abs > 0 {
        i -= 1;
        buf[i] = b'0' + (abs % 10) as u8;
        abs /= 10;
    }
    if neg {
        i -= 1;
        buf[i] = b'-';
    }
    out.extend_from_slice(&buf[i..]);
    let _ = &mut val;
}

#[inline]
fn sum_query_ints(query: &[u8]) -> i64 {
    if query.is_empty() {
        return 0;
    }
    let mut sum: i64 = 0;
    for part in query.split(|&b| b == b'&') {
        if let Some(eq) = part.iter().position(|&b| b == b'=')
            && let Some(n) = parse_i64_bytes(&part[eq + 1..])
        {
            sum = sum.wrapping_add(n);
        }
    }
    sum
}

#[inline]
fn parse_multiplier(query: &[u8]) -> i64 {
    for part in query.split(|&b| b == b'&') {
        if let Some(val) = part.strip_prefix(b"m=") {
            return parse_i64_bytes(val).unwrap_or(1);
        }
    }
    1
}

#[inline]
fn parse_json_count(path: &[u8], max_len: usize) -> Option<usize> {
    let rest = path.strip_prefix(b"/json/")?;
    if rest.is_empty() {
        return None;
    }
    let mut val: usize = 0;
    for &b in rest {
        if !b.is_ascii_digit() {
            return None;
        }
        val = val.checked_mul(10)?.checked_add(usize::from(b - b'0'))?;
    }
    (1..=max_len).contains(&val).then_some(val)
}

struct HttpArenaBaseline;

impl EdgeModule for HttpArenaBaseline {
    fn capabilities(&self) -> ModuleCapabilities {
        ModuleCapabilities {
            needs_headers: false,
            accepts_body: true,
            max_body_bytes: MAX_SPEC_BODY_BYTES,
        }
    }

    fn handle(&self, req: &ModuleRequest<'_>, resp: &mut ModuleResponse) {
        if req.path == b"/baseline11"
            || req.path == b"/baseline2"
            || req.path.eq_ignore_ascii_case(b"/baseline11")
            || req.path.eq_ignore_ascii_case(b"/baseline2")
        {
            match req.method {
                b"GET" | b"HEAD" | b"POST" => {
                    let mut sum = sum_query_ints(req.query);
                    if req.method == b"POST" && !req.body.is_empty() {
                        if let Some(n) = parse_i64_bytes(req.body.trim_ascii()) {
                            sum = sum.wrapping_add(n);
                        }
                    }
                    resp.set_status(200);
                    resp.set_content_type("text/plain");
                    write_i64_into(sum, resp.body_mut());
                }
                _ => {
                    resp.set_status(405);
                    resp.set_content_type("text/plain");
                    resp.insert_header("allow", "GET, HEAD, POST");
                    resp.set_body(b"Method Not Allowed");
                }
            }
            return;
        }
        if req.path == b"/pipeline" || req.path.eq_ignore_ascii_case(b"/pipeline") {
            match req.method {
                b"GET" | b"HEAD" => {
                    resp.set_status(200);
                    resp.set_content_type("text/plain");
                    resp.set_body(b"ok");
                }
                _ => {
                    resp.set_status(405);
                    resp.set_content_type("text/plain");
                    resp.insert_header("allow", "GET, HEAD");
                    resp.set_body(b"Method Not Allowed");
                }
            }
            return;
        }
        if req.path == b"/spec" || req.path.eq_ignore_ascii_case(b"/spec") {
            match req.method {
                b"GET" | b"HEAD" => {
                    resp.set_status(200);
                    resp.set_content_type("text/plain");
                    resp.set_body(b"spec ok");
                }
                b"OPTIONS" => {
                    resp.set_status(200);
                    resp.set_content_type("text/plain");
                    resp.insert_header("allow", "GET, HEAD, POST, OPTIONS");
                    resp.body_mut().clear();
                }
                b"POST" => {
                    resp.set_status(200);
                    resp.set_content_type("application/octet-stream");
                    resp.set_body(req.body);
                }
                _ => {
                    resp.set_status(405);
                    resp.set_content_type("text/plain");
                    resp.insert_header("allow", "GET, HEAD, POST, OPTIONS");
                    resp.set_body(b"Method Not Allowed");
                }
            }
            return;
        }
        resp.set_status(404);
        resp.set_content_type("text/plain");
        resp.set_body(b"Not Found");
    }
}

struct HttpArenaHeaders;

impl EdgeModule for HttpArenaHeaders {
    fn capabilities(&self) -> ModuleCapabilities {
        ModuleCapabilities {
            needs_headers: true,
            accepts_body: true,
            max_body_bytes: MAX_SPEC_BODY_BYTES,
        }
    }

    fn handle(&self, req: &ModuleRequest<'_>, resp: &mut ModuleResponse) {
        if !req.path.eq_ignore_ascii_case(b"/spec/headers") {
            resp.set_status(404);
            resp.set_content_type("text/plain");
            resp.set_body(b"Not Found");
            return;
        }
        match req.method {
            b"GET" | b"POST" => {
                resp.set_status(200);
                resp.set_content_type("text/plain");
                let body = resp.body_mut();
                body.clear();
                for (name, value) in req.headers {
                    body.extend_from_slice(name);
                    body.extend_from_slice(b": ");
                    body.extend_from_slice(value);
                    body.extend_from_slice(b"\n");
                }
            }
            _ => {
                resp.set_status(405);
                resp.set_content_type("text/plain");
                resp.insert_header("allow", "GET, POST");
                resp.set_body(b"Method Not Allowed");
            }
        }
    }
}

struct HttpArenaJson {
    dataset: Vec<DatasetItem>,
}

impl EdgeModule for HttpArenaJson {
    fn capabilities(&self) -> ModuleCapabilities {
        ModuleCapabilities {
            needs_headers: false,
            accepts_body: false,
            max_body_bytes: 0,
        }
    }

    fn handle(&self, req: &ModuleRequest<'_>, resp: &mut ModuleResponse) {
        if req.method != b"GET" && req.method != b"HEAD" {
            resp.set_status(405);
            resp.set_content_type("text/plain");
            resp.insert_header("allow", "GET, HEAD");
            resp.set_body(b"Method Not Allowed");
            return;
        }
        let Some(count) = parse_json_count(req.path, self.dataset.len()) else {
            resp.set_status(404);
            resp.set_content_type("text/plain");
            resp.set_body(b"Not Found");
            return;
        };
        let mult = parse_multiplier(req.query);
        resp.set_status(200);
        resp.set_content_type("application/json");
        serialize_items_into(&self.dataset[..count], mult, resp.body_mut());
    }
}

async fn wait_for_shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = signal(SignalKind::terminate()).ok();
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = async {
                if let Some(ref mut s) = term {
                    s.recv().await;
                } else {
                    std::future::pending::<()>().await;
                }
            } => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let cfg = match EdgeConfig::from_toml_file(&cli.config) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("nozdormu-httparena config error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let dataset = match load_dataset(Path::new(DATASET_PATH)) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("nozdormu-httparena dataset error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let mut registry = ModuleRegistry::new();
    registry.register("httparena", HttpArenaBaseline);
    registry.register("httparena_headers", HttpArenaHeaders);
    registry.register("httparena_json", HttpArenaJson { dataset });
    let modules = Arc::new(registry);

    let workers = cfg.workers.unwrap_or_else(|| {
        std::thread::available_parallelism().map_or(2, std::num::NonZeroUsize::get)
    });
    let dedicated_io = cfg.reuse_port && cfg.effective_listeners_per_addr() > 1;
    let ctrl_threads = if dedicated_io {
        workers.clamp(1, 2)
    } else {
        workers.max(1)
    };

    let rt = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(ctrl_threads)
        .max_blocking_threads(workers.clamp(4, 16))
        .thread_name("nozdormu-ctrl")
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("nozdormu-httparena runtime error: {e}");
            return ExitCode::FAILURE;
        }
    };

    rt.block_on(async move {
        let handle = match EdgeRuntime::start_async_with_modules(&cfg, modules).await {
            Ok(h) => h,
            Err(e) => {
                eprintln!("nozdormu-httparena start error: {e}");
                return ExitCode::FAILURE;
            }
        };
        wait_for_shutdown_signal().await;
        handle.shutdown().await;
        ExitCode::SUCCESS
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_integers_exact() {
        assert_eq!(parse_i64_bytes(b"0"), Some(0));
        assert_eq!(parse_i64_bytes(b"-42"), Some(-42));
        assert_eq!(parse_i64_bytes(b"9223372036854775807"), Some(i64::MAX));
        assert_eq!(parse_i64_bytes(b"-9223372036854775808"), Some(i64::MIN));
        assert_eq!(parse_i64_bytes(b"abc"), None);

        let mut buf = BytesMut::new();
        for v in [0, 1, -1, 55, -123456, i64::MAX, i64::MIN] {
            write_i64_into(v, &mut buf);
            assert_eq!(std::str::from_utf8(&buf).unwrap(), v.to_string());
        }
    }

    #[test]
    fn streams_json_items_accurately() {
        let items = vec![DatasetItem {
            id: 1,
            name: "Widget".to_owned(),
            category: "tools".to_owned(),
            price: 15,
            quantity: 3,
            active: true,
            tags: vec!["fast".to_owned()],
            rating: json::Rating { score: 5, count: 10 },
        }];
        let mut buf = BytesMut::new();
        serialize_items_into(&items, 2, &mut buf);
        let parsed: serde_json::Value = serde_json::from_slice(&buf).unwrap();
        assert_eq!(parsed["count"], 1);
        assert_eq!(parsed["items"][0]["total"], 90);
    }
}
