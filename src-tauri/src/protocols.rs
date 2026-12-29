//! The two addresses besides the interface's own.
use crate::Core;
use fireshare_core::Error;
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};

/// fsmedia: a server's pictures and videos, fetched with its token by the core.
pub fn media<R: Runtime>(context: UriSchemeContext<'_, R>, request: Request<Vec<u8>>, responder: UriSchemeResponder) {
    // The windows that show media, and no other.
    let label = context.webview_label();
    if label != "main" && !label.starts_with(crate::windows::POPOUT) {
        return responder.respond(plain(StatusCode::FORBIDDEN));
    }
    let core = context.app_handle().state::<Core>().inner().clone();
    tauri::async_runtime::spawn(async move {
        let uri = request.uri();
        let place = uri.path_and_query().map_or(uri.path(), |p| p.as_str()).to_string();
        let range = request.headers().get(header::RANGE).and_then(|v| v.to_str().ok());
        let got = if request.method() == "GET" { core.media(&place, range).await } else { Err(Error::new("path", "")) };
        responder.respond(match got {
            Ok(m) => {
                let mut response = Response::new(m.body);
                *response.status_mut() = StatusCode::from_u16(m.status).unwrap_or(StatusCode::OK);
                *response.headers_mut() = m.headers;
                response
            }
            Err(e) => plain(match e.code {
                "gone" => StatusCode::NOT_FOUND,
                "refused" | "signed_out" | "path" => StatusCode::FORBIDDEN,
                "range" => StatusCode::RANGE_NOT_SATISFIABLE,
                _ => StatusCode::BAD_GATEWAY,
            }),
        });
    });
}

fn plain(status: StatusCode) -> Response<Vec<u8>> {
    let mut response = Response::new(Vec::new());
    *response.status_mut() = status;
    response
}

/// Where the voice frame may connect: servers over HTTPS and WebSockets. Not http:, which is
/// how Tauri's own commands are reached on Windows. The program that takes noise out of the
/// microphone is WebAssembly, which is all 'wasm-unsafe-eval' lets in.
const VOICE_CSP: &str = "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; connect-src https: wss: ws:; media-src blob: mediastream:; \
                         base-uri 'none'; form-action 'none'; frame-ancestors tauri://localhost http://tauri.localhost";

/// fsvoice: the voice frame's five files, from inside the app.
pub fn voice(request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let (kind, body): (&str, &[u8]) = match request.uri().path() {
        "/" | "/index.html" => ("text/html; charset=utf-8", include_bytes!("../../ui/dist/voice/index.html")),
        "/voice.js" => ("text/javascript; charset=utf-8", include_bytes!("../../ui/dist/voice/voice.js")),
        "/noise.js" => ("text/javascript; charset=utf-8", include_bytes!("../../ui/dist/voice/noise.js")),
        "/gate.js" => ("text/javascript; charset=utf-8", include_bytes!("../../ui/dist/voice/gate.js")),
        "/voice.css" => ("text/css; charset=utf-8", include_bytes!("../../ui/dist/voice/voice.css")),
        _ => return plain(StatusCode::NOT_FOUND),
    };
    Response::builder()
        .header(header::CONTENT_TYPE, kind)
        .header(header::CONTENT_SECURITY_POLICY, VOICE_CSP)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::REFERRER_POLICY, "no-referrer")
        .body(body.to_vec())
        .unwrap_or_else(|_| plain(StatusCode::INTERNAL_SERVER_ERROR))
}
