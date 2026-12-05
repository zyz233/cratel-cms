// Pingora reverse proxy example for Cratel CMS.
// See docs/16-Pingora代理.md for setup and dual-port notes.
//
// Cargo.toml:
// [dependencies]
// async-trait = "0.1"
// pingora = { version = "0.9", features = ["openssl"] }

use async_trait::async_trait;
use pingora::prelude::*;

// 单端口：所有请求原样转给 cratel。
const SITE_UPSTREAM: &str = "127.0.0.1:6502";
const SITE_LISTEN: &str = "0.0.0.0:8080";

// 双端口隔离时再启用这组，把后台单独暴露到另一个入口。
// const ADMIN_UPSTREAM: &str = "127.0.0.1:9501";
// const ADMIN_LISTEN: &str = "0.0.0.0:8081";

struct PortProxy {
    upstream: &'static str,
}

#[async_trait]
impl ProxyHttp for PortProxy {
    type CTX = ();

    fn new_ctx(&self) -> Self::CTX {}

    async fn upstream_peer(
        &self,
        _session: &mut Session,
        _ctx: &mut Self::CTX,
    ) -> Result<Box<HttpPeer>> {
        Ok(Box::new(HttpPeer::new(self.upstream, false, String::new())))
    }
}

fn main() {
    let mut server = Server::new(None).unwrap();
    server.bootstrap();

    let mut site = http_proxy_service(
        &server.configuration,
        PortProxy { upstream: SITE_UPSTREAM },
    );
    site.add_tcp(SITE_LISTEN);
    server.add_service(site);

    // 双端口隔离：取消注释，并把两个入口分别接到站点/后台。
    // let mut admin = http_proxy_service(
    //     &server.configuration,
    //     PortProxy { upstream: ADMIN_UPSTREAM },
    // );
    // admin.add_tcp(ADMIN_LISTEN);
    // server.add_service(admin);

    server.run_forever();
}
