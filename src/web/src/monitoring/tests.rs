use super::Monitoring;
use super::auth::Auth;
use super::client::Client;
use super::traffic::Traffic;
use crate::I18nManager;
use crate::i18n::SUPPORTED_LANG_CODES;
use crate::player::get::tests::ProfileFixture;
use crate::routes::ServerRoutes;
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::{Method, Request, StatusCode, header};
use axum::response::{Html, Response};
use axum::routing::get;
use serde_json::{Value, from_str};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use tokio::runtime::Builder;
use tower::ServiceExt;

const PEER: &str = "10.42.0.1:8080";
const ADDRESS: &str = "198.51.100.40";
const LOGIN: &str = "username=operator&password=test";

#[test]
fn production_router_preserves_admin_status_codes_and_localization() {
    Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let data = ProfileFixture::state(ProfileFixture::world(false));
            let (monitor, _) = fixture();
            let app = monitor.attach(ServerRoutes::create().with_state(data));
            let mut localized = request("/monitoring", None, "");
            localized
                .headers_mut()
                .insert(header::ACCEPT_LANGUAGE, "ru-RU, en;q=0.5".parse().unwrap());
            let body = html(app.clone().oneshot(localized).await.unwrap()).await;
            assert!(body.contains("lang=\"ru\""));
            let failed = send(&app, "/monitoring/login", Some("username=x&password=x"), "").await;
            assert_eq!(failed.status(), StatusCode::UNAUTHORIZED);
            let response = send(&app, "/de/monitoring", None, "").await;
            assert!(
                response.headers()[header::LOCATION]
                    .to_str()
                    .unwrap()
                    .contains("lang=de")
            );
            assert_eq!(
                send(&app, "/en/about", None, "").await.status(),
                StatusCode::OK
            );
            assert_eq!(monitor.traffic.page(false, "", 1).hits, 1);
            let (cookie, csrf) = login(&app).await;
            let form = format!("csrf={csrf}&ip={ADDRESS}");
            send(&app, "/monitoring/block", Some(&form), &cookie).await;
            assert_eq!(
                send(&app, "/en/about", None, "").await.status(),
                StatusCode::FORBIDDEN
            );
        });
}

fn fixture() -> (Arc<Monitoring>, Router) {
    fixture_with_gateway(Some(PEER.parse::<SocketAddr>().unwrap().ip()))
}

fn fixture_with_gateway(docker_gateway: Option<IpAddr>) -> (Arc<Monitoring>, Router) {
    let monitoring = Arc::new(Monitoring {
        auth: Auth::new("operator", "test"),
        docker_gateway,
        i18n: Arc::new(I18nManager::new()),
        traffic: Traffic::default(),
    });
    let public = Router::new()
        .route("/en", get(|| async { Html("home") }))
        .route("/raw", get(|| async { "hello" }))
        .route("/api/game/processing", get(|| async { Html("excluded") }))
        .route("/static/example", get(|| async { Html("excluded") }))
        .route(
            "/missing",
            get(|| async { (StatusCode::NOT_FOUND, Html("missing")) }),
        );
    let app = monitoring.attach(public);
    (monitoring, app)
}

#[test]
fn local_nginx_can_forward_but_a_direct_lan_client_cannot() {
    let mut req = request("/monitoring", None, "");
    let gateway = Some(PEER.parse::<SocketAddr>().unwrap().ip());
    for peer in ["127.0.0.1:8080", "[::1]:8080", PEER] {
        req.extensions_mut()
            .insert(ConnectInfo(peer.parse::<SocketAddr>().unwrap()));
        let client = Client::resolve(&req, gateway);
        assert_eq!(client.ip.to_string(), ADDRESS);
        assert!(client.secure);
    }
    let direct = "10.42.0.2:3000".parse::<SocketAddr>().unwrap();
    req.extensions_mut().insert(ConnectInfo(direct));
    let client = Client::resolve(&req, gateway);
    assert_eq!(client.ip, direct.ip());
    assert!(!client.secure);

    req.extensions_mut().remove::<ConnectInfo<SocketAddr>>();
    let unknown = Client::resolve(&req, None);
    assert!(unknown.ip.is_loopback());
    assert!(!unknown.secure);
}

#[test]
fn direct_clients_can_be_blocked_and_unblocked_without_nginx() {
    Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(async {
            let (monitor, app) = fixture_with_gateway(None);
            let peer = PEER.parse::<SocketAddr>().unwrap().ip();
            let mut plain = request("/en", None, "");
            plain.headers_mut().clear();
            let response = app.clone().oneshot(plain).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let stats = monitor.traffic.page(false, "", 1);
            assert_eq!(stats.rows[0].ip, peer);
            monitor.traffic.set_blocked(peer, true);
            // The request fixture supplies a different address in X-Real-IP.
            assert_eq!(
                send(&app, "/en", None, "").await.status(),
                StatusCode::FORBIDDEN
            );
            monitor.traffic.set_blocked(peer, false);
            assert_eq!(send(&app, "/en", None, "").await.status(), StatusCode::OK);
            let stats = monitor.traffic.page(false, "", 1);
            assert_eq!((stats.active, stats.hits), (1, 2));
        });
}

fn request(path: &str, body: Option<&str>, cookie: &str) -> Request<Body> {
    let builder = if body.is_some() {
        Request::post(path).header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
    } else {
        Request::get(path)
    };
    builder
        .extension(ConnectInfo(PEER.parse::<SocketAddr>().unwrap()))
        .header("x-real-ip", ADDRESS)
        .header("x-forwarded-proto", "https")
        .header(header::COOKIE, cookie)
        .header(header::USER_AGENT, "<script>alert(1)</script>")
        .body(Body::from(body.unwrap_or_default().to_owned()))
        .unwrap()
}

async fn send(app: &Router, path: &str, body: Option<&str>, cookie: &str) -> Response {
    app.clone()
        .oneshot(request(path, body, cookie))
        .await
        .unwrap()
}

async fn html(response: Response) -> String {
    let body = to_bytes(response.into_body(), 2_000_000).await.unwrap();
    String::from_utf8(body.to_vec()).unwrap()
}

async fn login(app: &Router) -> (String, String) {
    let response = send(app, "/monitoring/login", Some(LOGIN), "").await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let set = response.headers()[header::SET_COOKIE].to_str().unwrap();
    for flag in ["HttpOnly", "Secure", "SameSite=Strict", "Path=/monitoring"] {
        assert!(set.contains(flag));
    }
    let cookie = set.split(';').next().unwrap().to_string();
    let screen = html(send(app, "/monitoring", None, &cookie).await).await;
    let csrf = screen
        .split("name=\"csrf\" value=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap()
        .to_string();
    (cookie, csrf)
}

#[test]
fn only_successful_html_gets_are_counted_and_agents_are_escaped() {
    Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(async {
            let (monitor, app) = fixture();
            for path in [
                "/raw",
                "/api/game/processing",
                "/static/example",
                "/missing",
                "/monitoring",
                "/en",
                "/en",
            ] {
                send(&app, path, None, "").await;
            }
            let mut head = request("/en", None, "");
            *head.method_mut() = Method::HEAD;
            app.clone().oneshot(head).await.unwrap();
            let stats = monitor.traffic.page(false, "", 1);
            assert_eq!((stats.active, stats.hits), (1, 2));
            assert_eq!(stats.rows[0].ip.to_string(), ADDRESS);
            let anon = send(&app, "/monitoring", None, "").await;
            assert_eq!(anon.headers()[header::CACHE_CONTROL], "no-store");
            assert!(!html(anon).await.contains(ADDRESS));
            let (cookie, _) = login(&app).await;
            let screen = html(send(&app, "/monitoring", None, &cookie).await).await;
            assert!(screen.contains(ADDRESS));
            assert!(!screen.contains("<script>"));
            assert!(screen.contains("alert(1)"));
            assert_eq!(monitor.traffic.page(false, "", 1).hits, 2);
        });
}

#[test]
fn history_requires_a_live_session_and_omits_queries_assets_and_denials() {
    Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(async {
            let (monitor, app) = fixture();
            let url = format!("/monitoring/history/{ADDRESS}");
            send(&app, "/en?token=do-not-log", None, "").await;
            send(&app, "/api/game/processing", None, "").await;
            send(&app, "/static/example", None, "").await;
            send(&app, "/missing", None, "").await;
            let anon = send(&app, &url, None, "").await;
            assert_eq!(anon.status(), StatusCode::UNAUTHORIZED);
            let (cookie, csrf) = login(&app).await;
            let dashboard = send(&app, "/monitoring", None, &cookie).await;
            assert!(
                dashboard.headers()[header::CONTENT_SECURITY_POLICY]
                    .to_str()
                    .unwrap()
                    .contains("connect-src 'self'")
            );
            monitor.traffic.set_blocked(ADDRESS.parse().unwrap(), true);
            send(&app, "/en", None, "").await;
            let response = send(&app, &url, None, &cookie).await;
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
            let body = html(response).await;
            assert!(!body.contains("do-not-log"));
            let pages: Vec<Value> = from_str(&body).unwrap();
            assert_eq!(pages.len(), 1);
            assert_eq!(pages[0]["path"], "/en");
            assert!(pages[0]["at"].as_i64().unwrap() > 0);
            let ipv6 = "2001:db8::1".parse().unwrap();
            monitor.traffic.record(ipv6, "test", "/en/about");
            let other = send(&app, "/monitoring/history/2001%3Adb8%3A%3A1", None, &cookie).await;
            assert!(html(other).await.contains("/en/about"));
            let empty = send(&app, "/monitoring/history/192.0.2.7", None, &cookie).await;
            assert_eq!(html(empty).await, "[]");
            let page = monitor.traffic.page(true, "", 1);
            assert_eq!((page.rejected, page.rows[0].hits), (1, 1));
            let form = format!("csrf={csrf}");
            send(&app, "/monitoring/logout", Some(&form), &cookie).await;
            assert_eq!(
                send(&app, &url, None, &cookie).await.status(),
                StatusCode::UNAUTHORIZED
            );
        });
}

#[test]
fn sessions_gate_actions_and_logout_revokes_the_cookie() {
    Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(async {
            let (_, app) = fixture();
            let (cookie, csrf) = login(&app).await;
            let form = format!("csrf={csrf}&ip={ADDRESS}");
            let wrong = format!("{cookie}x");
            for auth in ["", &wrong] {
                let r = send(&app, "/monitoring/block", Some(&form), auth).await;
                assert_eq!(r.status(), StatusCode::FORBIDDEN);
            }
            let wrong_csrf = format!("csrf=invalid&ip={ADDRESS}");
            assert_eq!(
                send(&app, "/monitoring/block", Some(&wrong_csrf), &cookie)
                    .await
                    .status(),
                StatusCode::FORBIDDEN
            );
            let mut cross_site = request("/monitoring/block", Some(&form), &cookie);
            cross_site
                .headers_mut()
                .insert(header::ORIGIN, "https://other.invalid".parse().unwrap());
            assert_eq!(
                app.clone().oneshot(cross_site).await.unwrap().status(),
                StatusCode::FORBIDDEN
            );
            let response = send(&app, "/monitoring/block", Some(&form), &cookie).await;
            assert_eq!(response.status(), StatusCode::SEE_OTHER);
            for path in ["/en", "/raw", "/api/game/processing", "/static/example"] {
                assert_eq!(
                    send(&app, path, None, "").await.status(),
                    StatusCode::FORBIDDEN
                );
            }
            let blocked = html(send(&app, "/monitoring?tab=blocked", None, &cookie).await).await;
            assert!(blocked.contains(ADDRESS));
            assert!(blocked.contains("data-label=\"Blocked requests\">4</td>"));
            assert!(!blocked.contains("Page views"));
            assert_eq!(
                send(&app, "/monitoring/unblock", Some(&form), &cookie)
                    .await
                    .status(),
                StatusCode::SEE_OTHER
            );
            assert_eq!(send(&app, "/en", None, "").await.status(), StatusCode::OK);
            let response = send(&app, "/monitoring/logout", Some(&form), &cookie).await;
            assert!(
                response.headers()[header::SET_COOKIE]
                    .to_str()
                    .unwrap()
                    .contains("Max-Age=0")
            );
            assert_eq!(
                send(&app, "/monitoring/block", Some(&form), &cookie)
                    .await
                    .status(),
                StatusCode::FORBIDDEN
            );
        });
}

#[test]
fn login_throttling_is_per_address_and_proxy_headers_are_scoped() {
    Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(async {
            let (monitor, app) = fixture();
            for _ in 0..5 {
                assert_eq!(
                    send(&app, "/monitoring/login", Some("username=x&password=x"), "")
                        .await
                        .status(),
                    StatusCode::UNAUTHORIZED
                );
            }
            let limited = send(&app, "/monitoring/login", Some(LOGIN), "").await;
            assert_eq!(limited.status(), StatusCode::TOO_MANY_REQUESTS);
            assert!(limited.headers().contains_key(header::RETRY_AFTER));
            let mut direct = request("/monitoring/login", Some(LOGIN), "");
            direct.extensions_mut().insert(ConnectInfo(
                "203.0.113.8:1234".parse::<SocketAddr>().unwrap(),
            ));
            let response = app.clone().oneshot(direct).await.unwrap();
            assert_eq!(response.status(), StatusCode::SEE_OTHER);
            assert!(
                !response.headers()[header::SET_COOKIE]
                    .to_str()
                    .unwrap()
                    .contains("Secure")
            );
            let mut forwarded = request("/en", None, "");
            forwarded.headers_mut().remove("x-real-ip");
            forwarded.headers_mut().insert(
                "x-forwarded-for",
                "198.51.100.4, ::ffff:203.0.113.10".parse().unwrap(),
            );
            app.oneshot(forwarded).await.unwrap();
            assert_eq!(
                monitor.traffic.page(false, "", 1).rows[0].ip,
                "203.0.113.10".parse::<IpAddr>().unwrap()
            );
        });
}

#[test]
fn agent_blocks_match_public_requests_once_and_can_be_removed_from_monitoring() {
    Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(async {
            let (monitor, app) = fixture();
            let (cookie, csrf) = login(&app).await;
            let active = html(send(&app, "/monitoring", None, &cookie).await).await;
            assert!(active.contains("name=\"agent\" required"));
            assert!(!active.contains("IPv4 / IPv6"));
            let form = format!("csrf={csrf}&agent=++ScRiPt++");
            let add = send(&app, "/monitoring/block?q=old&page=4", Some(&form), &cookie).await;
            assert_eq!(add.status(), StatusCode::SEE_OTHER);
            assert_eq!(
                add.headers()[header::LOCATION],
                "/monitoring?lang=en&tab=blocked&q=&page=1"
            );
            // The test User-Agent contains "script" twice, including on admin requests.
            for path in ["/en", "/api/game/processing", "/static/example"] {
                assert_eq!(
                    send(&app, path, None, "").await.status(),
                    StatusCode::FORBIDDEN
                );
            }
            let ip = ADDRESS.parse().unwrap();
            assert!(monitor.traffic.history(ip).is_empty());
            let mut other = request("/en", None, "");
            other
                .headers_mut()
                .insert(header::USER_AGENT, "Browser".parse().unwrap());
            assert_eq!(
                app.clone().oneshot(other).await.unwrap().status(),
                StatusCode::OK
            );
            let duplicate = format!("csrf={csrf}&agent=SCRIPT");
            send(&app, "/monitoring/block", Some(&duplicate), &cookie).await;
            let blocked = html(send(&app, "/monitoring?tab=blocked", None, &cookie).await).await;
            assert!(blocked.contains(">ScRiPt</code>"));
            assert!(blocked.contains("data-label=\"Blocked requests\">3</td>"));
            assert!(!blocked.contains("No blocked clients"));
            assert!(!blocked.contains("id=\"history\""));

            monitor.traffic.set_blocked(ip, true);
            assert_eq!(
                send(&app, "/en", None, "").await.status(),
                StatusCode::FORBIDDEN
            );
            let page = monitor.traffic.page(true, "", 1);
            assert_eq!((page.blocked, page.rejected), (2, 4));
            assert_eq!((page.agents.len(), page.agents[0].rejected), (1, 3));
            assert_eq!((page.rows[0].hits, page.rows[0].rejected), (1, 1));
            let remove = send(&app, "/monitoring/unblock", Some(&duplicate), &cookie).await;
            assert_eq!(remove.status(), StatusCode::SEE_OTHER);
            assert_eq!(
                send(&app, "/en", None, "").await.status(),
                StatusCode::FORBIDDEN
            );
            monitor.traffic.set_blocked(ip, false);
            assert_eq!(send(&app, "/en", None, "").await.status(), StatusCode::OK);
            assert!(monitor.traffic.page(true, "", 1).agents.is_empty());
        });
}

#[test]
fn agent_rules_require_authentication_and_valid_literal_text() {
    Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(async {
            let (monitor, app) = fixture();
            let (cookie, csrf) = login(&app).await;
            let form = format!("csrf={csrf}&agent=%3Cscript%3E");
            for (body, auth) in [(form.as_str(), ""), ("csrf=bad&agent=Bot", cookie.as_str())] {
                let response = send(&app, "/monitoring/block", Some(body), auth).await;
                assert_eq!(response.status(), StatusCode::FORBIDDEN);
            }
            for value in ["", "++", "a%00b", "Bot&ip=127.0.0.1", &"x".repeat(513)] {
                let body = format!("csrf={csrf}&agent={value}");
                let response = send(&app, "/monitoring/block", Some(&body), &cookie).await;
                assert_eq!(response.status(), StatusCode::BAD_REQUEST);
            }
            assert_eq!(monitor.traffic.page(true, "", 1).blocked, 0);
            send(&app, "/monitoring/block", Some(&form), &cookie).await;
            let screen = html(send(&app, "/monitoring?tab=blocked", None, &cookie).await).await;
            assert!(screen.contains("class=\"agent-rules\""));
            assert!(!screen.contains("<script>"));
            assert_eq!(
                send(&app, "/en", None, "").await.status(),
                StatusCode::FORBIDDEN
            );
        });
}

#[test]
fn every_language_renders_the_pitch_login_and_both_client_tabs() {
    Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(async {
            let (state, app) = fixture();
            let (cookie, _) = login(&app).await;
            let ip = "2001:db8::1".parse().unwrap();
            state.traffic.set_blocked(ip, true);
            state.traffic.agents.set("ExampleBot", true).unwrap();
            send(&app, "/en", None, "").await;
            for lang in SUPPORTED_LANG_CODES {
                let url = format!("/monitoring?lang={lang}");
                let login = html(send(&app, &url, None, "").await).await;
                assert!(login.contains(&format!("lang=\"{lang}\"")));
                assert!(login.contains("class=\"pitch\""));
                assert!(!login.contains("mon_"));
                let active = html(send(&app, &url, None, &cookie).await).await;
                assert!(active.contains("class=\"dashboard\""));
                assert!(active.contains(ADDRESS) && !active.contains("mon_"));
                let blocked =
                    html(send(&app, &format!("{url}&tab=blocked"), None, &cookie).await).await;
                assert!(blocked.contains("2001:db8::1") && !blocked.contains("mon_"));
                assert!(blocked.contains(">ExampleBot</code>"));
                let i18n = state.i18n.for_lang(lang);
                let views = i18n.t("mon_hits");
                let label = format!("data-label=\"{views}\"");
                assert!(active.contains(&label));
                assert!(!blocked.contains(&label));
                assert!(!blocked.contains(&format!(">{views}</th>")));
                let counter = format!("data-label=\"{}\"", i18n.t("mon_rejected"));
                assert_eq!(blocked.matches(&counter).count(), 2);
                for screen in [&active, &blocked] {
                    assert!(screen.contains("aria-haspopup=\"dialog\""));
                    assert!(screen.contains("aria-controls=\"history\""));
                    assert!(screen.contains("<dialog id=\"history\""));
                }
            }
        });
}
