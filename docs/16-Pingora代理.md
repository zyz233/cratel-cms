# 16 — Pingora 代理

> 需要反向代理时优先用 Pingora。已有 nginx/Caddy 或用户明确要求时再用别的；Cloudflare Tunnel 也可以直接回源后端，不必强行加代理。

## 适用场景

Pingora 是一个 Rust 代理库，不是带配置文件的现成程序。你需要编译一个小代理，把入口端口转发给 cratel。适合：

- 想统一用 Rust 维护入口层。
- 一台机器上多个服务，按端口分流。
- 需要自己加转发头、日志或限流。

不适用：只是想把一个域名转到本机一个端口，Caddy 或 Cloudflare Tunnel 更省事。

## 最小代理

新建一个 Rust 项目：

```bash
cargo new cratel-proxy
cd cratel-proxy
```

`Cargo.toml`：

```toml
[package]
name = "cratel-proxy"
version = "0.1.0"
edition = "2021"

[dependencies]
async-trait = "0.1"
pingora = { version = "0.9", features = ["openssl"] }
```

`src/main.rs` 可以直接用 [`deploy/pingora-proxy.example.rs`](../deploy/pingora-proxy.example.rs)。核心逻辑只有三段：定义上游、把请求转过去、监听入口端口。

改这两个常量：

```rust
const SITE_UPSTREAM: &str = "127.0.0.1:6502"; // cratel 的监听地址
const SITE_LISTEN: &str = "0.0.0.0:8080";     // 代理对外端口
```

然后：

```bash
cargo build --release
./target/release/cratel-proxy
```

## 单端口部署

只暴露一个入口时，Pingora 把 `:<proxy-port>` 全量转给 `:<backend-port>`。页面、`/api/`、`/media/`、Admin 都走同一条路，不需要按路径拆。

## 双端口隔离

cratel 支持前后台分端口：

```bash
CMS_DUAL_PORT=1 CMS_PORT=6502 CMS_ADMIN_PORT=9501 ./cratel
```

这时站点端口没有 Admin，后台端口没有官网。代理也开两个入口：

```rust
const SITE_UPSTREAM: &str = "127.0.0.1:6502";
const SITE_LISTEN: &str = "0.0.0.0:8080";
const ADMIN_UPSTREAM: &str = "127.0.0.1:9501";
const ADMIN_LISTEN: &str = "0.0.0.0:8081";
```

把示例里 admin service 的注释取消。然后按域名分流：

- `www.example.com` → `127.0.0.1:8080`
- `admin.example.com` → `127.0.0.1:8081`

如果前面是 Cloudflare Tunnel，ingress 分别指向这两个本地端口即可：

```yaml
- hostname: www.example.com
  service: http://127.0.0.1:8080
- hostname: admin.example.com
  service: http://127.0.0.1:8081
```

## 和 Cloudflare Tunnel 的关系

两种接法都行：

1. Tunnel → Pingora → cratel：多一层代理，但入口逻辑归你控制。
2. Tunnel → cratel：少一层，适合单服务。

需要按 Host/路径做复杂分流、统一加头或限流时，用第 1 种。

## 注意

- 服务器不装 Rust 时，在开发机编译 `cratel-proxy`，把二进制拷过去。
- 生产建议用 systemd 托管，和 cratel 分开两个 service。
- 代理重启会短暂中断入口，更新时先备份配置。
- 需要真实访客 IP 时，在 `upstream_request_filter` 里补 `X-Forwarded-For` / `X-Real-IP`；示例只做最小转发。
