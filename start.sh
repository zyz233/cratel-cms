#!/bin/bash
# cratel 傻瓜式启动脚本：clone 后只需 ./start.sh
# 自动完成：环境检查 → 配置生成 → 前端构建 → Rust 编译 → 启动 → 健康检查
#
# 用法：
#   ./start.sh                  # 默认端口 6502，自动选空闲端口
#   PORT=6503 ./start.sh        # 指定端口
#   SKIP_FRONTEND=1 ./start.sh  # 跳过前端构建（admin/dist 已存在时加速）
#   KEEP_RUNNING=1 ./start.sh   # 构建后不接管进程（用外部进程管理器时）

set -euo pipefail
cd "$(dirname "$0")"

say() { echo "==> $*"; }
die() { echo "错误: $*" >&2; exit 1; }

# ---------- 0. 环境定位 ----------
say "检查运行环境"

# nvm：优先用项目 .nvmrc 锁定的 Node
if [ -s "$HOME/.nvm/nvm.sh" ]; then
    export NVM_DIR="$HOME/.nvm"
    . "$NVM_DIR/nvm.sh" >/dev/null 2>&1
    if [ -f admin/.nvmrc ]; then
        nvm use "$(cat admin/.nvmrc)" >/dev/null 2>&1 || true
    fi
fi
command -v node >/dev/null || die "未找到 node，请先安装 Node（项目要求 $(cat admin/.nvmrc 2>/dev/null || echo 22+)）"
command -v npm >/dev/null || die "未找到 npm"

# cargo：优先 ~/.cargo/bin
export PATH="$HOME/.cargo/bin:$PATH"
command -v cargo >/dev/null || die "未找到 cargo，请先安装 Rust"

NODE_VER=$(node -v)
CARGO_VER=$(cargo --version | head -1)
echo "    Node $NODE_VER  $CARGO_VER"

# ---------- 1. 配置文件 ----------
say "准备配置文件"
[ -f cms.toml ] || { cp cms.toml.example cms.toml; echo "    已生成 cms.toml"; }
[ -f content.toml ] || { cp content.toml.example content.toml; echo "    已生成 content.toml"; }
if [ ! -f .env.dev ] && [ -f .env.example ]; then
    cp .env.example .env.dev
    # 生成一个随机密钥，避免 release 启动被拒
    SECRET=$(python3 -c "import secrets; print(secrets.token_urlsafe(32))" 2>/dev/null || echo "dev-secret-$(date +%s)-change-me")
    sed -i '' "s|change-me-to-a-long-random-secret|$SECRET|" .env.dev 2>/dev/null || \
        sed -i "s|change-me-to-a-long-random-secret|$SECRET|" .env.dev
    echo "    已生成 .env.dev（含随机 JWT 密钥，勿提交）"
fi
set -a; . ./.env.dev; set +a

# 首次运行生成管理员密码，写入 .env.dev；后续重启沿用
if [ -z "${CMS_ADMIN_PASSWORD:-}" ]; then
    CMS_ADMIN_PASSWORD=$(python3 -c "import secrets; print(secrets.token_urlsafe(12))" 2>/dev/null || echo "admin-$(date +%s)")
    export CMS_ADMIN_PASSWORD
    printf '\nCMS_ADMIN_PASSWORD=%s\n' "$CMS_ADMIN_PASSWORD" >> .env.dev
    echo "    已生成管理员初始密码并写入 .env.dev"
fi
export CMS_ADMIN_EMAIL="${CMS_ADMIN_EMAIL:-admin}"

# ---------- 2. 端口选择 ----------
PORT="${PORT:-6502}"
if [ "${AUTO_PORT:-1}" = "1" ]; then
    for p in "$PORT" 6503 6504 6505 6510; do
        if ! lsof -nP -iTCP:"$p" -sTCP:LISTEN -t >/dev/null 2>&1; then
            PORT="$p"; break
        fi
    done
fi
echo "    使用端口 $PORT"

# ---------- 3. 前端构建 ----------
if [ "${SKIP_FRONTEND:-0}" = "1" ] && [ -f admin/dist/index.html ]; then
    say "跳过前端构建（SKIP_FRONTEND=1）"
else
    say "构建前端（Node $(cat admin/.nvmrc 2>/dev/null || echo '26.13.1')）"
    cd admin
    # 关键：node_modules 必须用同一个 Node 版本安装，否则 rolldown 原生绑定不兼容
    if [ ! -d node_modules ] || [ "${REINSTALL:-0}" = "1" ]; then
        npm install
    fi
    npm run build
    cd ..
fi

# ---------- 4. Rust 编译 ----------
say "编译 Rust 二进制"
cargo build
BIN=$(cargo metadata --no-deps --format-version 1 2>/dev/null | python3 -c "import sys,json; print(json.load(sys.stdin)['target_directory'])" 2>/dev/null)/debug/cratel
[ -x "$BIN" ] || BIN="./target/debug/cratel"
[ -x "$BIN" ] || die "找不到编译产物 cratel"

# ---------- 5. 配置校验 ----------
say "校验配置"
"$BIN" config check

# ---------- 6. 启动 ----------
if [ "${KEEP_RUNNING:-0}" = "1" ]; then
    say "KEEP_RUNNING=1，不接管进程。手动启动命令："
    echo "    cd '$PWD' && CMS_PORT=$PORT '$BIN'"
    exit 0
fi

say "启动服务（端口 ${PORT}）"
nohup sh -c "cd '$PWD' && CMS_PORT=${PORT} exec '$BIN'" > cratel.log 2>&1 &
PID=$!
echo "$PID" > .cratel.pid
sleep 2

# ---------- 7. 健康检查 ----------
say "健康检查"
for i in 1 2 3 4 5 6 7 8 9 10; do
    if curl -fsS "http://127.0.0.1:${PORT}/healthz" >/dev/null 2>&1; then
        cat <<EOF

启动成功！
  后台:     http://localhost:${PORT}/
  管理员:   ${CMS_ADMIN_EMAIL}
  初始密码: ${CMS_ADMIN_PASSWORD}（仅本地开发，上线前必须改）
  日志:     $PWD/cratel.log
  停止:     kill \$(cat .cratel.pid)
  上线前:   修改 CMS_ADMIN_PASSWORD，并把 CMS_JWT_SECRET 换成正式密钥

下一步（创建第一个页面）：
  TOKEN=\$(curl -s -X POST http://127.0.0.1:${PORT}/api/auth/login \\
    -H 'Content-Type: application/json' \\
    -d "{\"email\":\"${CMS_ADMIN_EMAIL}\",\"password\":\"${CMS_ADMIN_PASSWORD}\"}" \\
    | python3 -c 'import sys,json;print(json.load(sys.stdin)["token"])')
  curl -X POST http://127.0.0.1:${PORT}/api/pages \\
    -H "Authorization: Bearer \$TOKEN" -H 'Content-Type: application/json' \\
    -d '{"slug":"hello","title":"Hello","blocks":[{"blockType":"text","content":"Hello from cratel!"}]}'
  浏览器打开 http://localhost:${PORT}/site/hello
EOF
        exit 0
    fi
    kill -0 "$PID" 2>/dev/null || die "服务启动失败，查看日志: $PWD/cratel.log"
    sleep 1
done
die "健康检查超时，查看日志: $PWD/cratel.log"
