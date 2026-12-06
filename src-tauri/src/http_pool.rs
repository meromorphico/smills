
use reqwest::{redirect::Policy, Client};
use std::sync::OnceLock;
use std::time::Duration;

const APP_UA: &str = "Smills/0.1.0";

static REST_CLIENT: OnceLock<Client> = OnceLock::new();
static STREAM_CLIENT: OnceLock<Client> = OnceLock::new();
static LOCALHOST_CLIENT: OnceLock<Client> = OnceLock::new();
static FETCH_NO_REDIRECT_CLIENT: OnceLock<Client> = OnceLock::new();

pub fn rest_client() -> &'static Client {
    REST_CLIENT.get_or_init(|| {
        Client::builder()
            .user_agent(APP_UA)
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(30))
            .pool_idle_timeout(Duration::from_secs(90))
            .tcp_keepalive(Duration::from_secs(30))
            .build()
            .expect("Failed to initialize REST HTTP client")
    })
}

pub fn stream_client() -> &'static Client {
    STREAM_CLIENT.get_or_init(|| {
        Client::builder()
            .user_agent(APP_UA)
            .http1_only()
            .no_gzip()
            .no_deflate()
            .no_brotli()
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(120))
            .pool_idle_timeout(Duration::from_secs(60))
            .tcp_keepalive(Some(Duration::from_secs(30)))
            .build()
            .expect("Failed to initialize streaming HTTP client")
    })
}

pub fn localhost_client() -> &'static Client {
    LOCALHOST_CLIENT.get_or_init(|| {
        Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(5))
            .pool_idle_timeout(Duration::from_secs(90))
            .tcp_nodelay(true)
            .build()
            .expect("Failed to initialize localhost HTTP client")
    })
}

pub fn fetch_no_redirect_client() -> &'static Client {
    FETCH_NO_REDIRECT_CLIENT.get_or_init(|| {
        Client::builder()
            .user_agent(APP_UA)
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(12))
            .read_timeout(Duration::from_secs(25))
            .timeout(Duration::from_secs(35))
            .tcp_nodelay(true)
            .build()
            .expect("Failed to initialize SSRF-safe fetch client")
    })
}
