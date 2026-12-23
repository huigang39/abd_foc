# RTCloud 云端同步服务

`rtcloud` 是 ABD-FOC 的自建多机云端同步服务，采用 **元数据与大对象分离** 架构：

- **元数据层（PostgreSQL）**：保存用户账户（`users` / `auth_tokens`）、设备编号（`units`）、型号资料索引（`model_docs` / `doc_blobs`）、录波会话（`sessions`）、事件日志（`session_events`）、参数快照（`session_snapshots`）、校准记录（`session_runs`），以及每条记录的上传者（`uploaded_by_user_id` / `uploaded_by_username`）与全局单调递增游标（`server_seq`）。
- **对象存储层（S3 / MinIO / 阿里云 OSS）**：保存内容寻址去重的型号资料文件（`blobs/<sha256>`）以及按会话打包的示波器波形包（`blocks/<session_uuid>.rtblk`），客户端支持**按需拉取并本地缓存**到 `data/abd_foc.sqlite3`。

## 1. Docker Compose 一键部署（PostgreSQL + MinIO + RTCloud）

```bash
cd cloud
cp .env.example .env
# 修改 .env 中的密码与 RTCLOUD_INVITE_CODE
docker compose up -d --build
```

启动后验证健康状态：

```bash
curl http://127.0.0.1:8787/api/v1/health
```

如需对接 **阿里云 OSS** 或 **AWS S3**，修改 `.env` 中的 `S3_ENDPOINT` / `S3_BUCKET` / `S3_REGION` / `S3_ACCESS_KEY` / `S3_SECRET_KEY`，并将 `S3_PATH_STYLE=false` 即可（无需运行 `minio` 容器）。

## 2. 轻量单机 / NAS 直接运行（无需 PostgreSQL 与 S3）

不设置 `DATABASE_URL` 和 `S3_ENDPOINT` 时，`rtcloud` 自动使用本地 SQLite 元数据库 + 本地对象存储目录：

```bash
RTCLOUD_BIND=0.0.0.0:8787 \
RTCLOUD_INVITE_CODE=team-secret \
RTCLOUD_SQLITE_PATH=./rtcloud_data/metadata.sqlite3 \
RTCLOUD_OBJECTS_DIR=./rtcloud_data/objects \
cargo run --release -p rtcloud --bin rtcloud -- serve
```

## 3. 客户端账户注册、登录与同步

- **第一个注册的用户自动成为 `admin`（管理员）**，后续注册用户默认为 `member`。
- 所有同步读写与下载接口均需登录获取 Bearer Token，服务端强制写入当前认证用户作为 `uploaded_by_username` / `uploaded_by_user_id`。

### 方式 A：在 RTStudio「数据库」页面操作

1. 打开左侧导航栏的 **数据库** 页面。
2. 点击顶部栏右侧的 **云端登录**，填写服务器地址（例如 `http://your-server:8787`），完成注册或登录。
3. 点击 **同步** 即可双向增量同步元数据并上传本地新录波与资料；在另一台电脑上点开标有 `云端` 的历史波形或资料时，会自动按需从云端下载并缓存到本地 `data/abd_foc.sqlite3`。

### 方式 B：使用 `rtcloud` 命令行

```bash
# 注册账户
rtcloud register --url http://127.0.0.1:8787 --username zhangsan --password your_pass --invite-code team-secret

# 在另一台电脑登录
rtcloud login --url http://127.0.0.1:8787 --username lisi --password your_pass

# 查看本地同步状态 / 当前登录用户 / 团队上传统计
rtcloud status
rtcloud whoami
rtcloud users

# 双向增量同步（push + pull）
rtcloud sync

# 按需拉取某次远端会话的示波器波形块 / 远端资料
rtcloud fetch-blocks --session <session_id_or_uuid>
rtcloud fetch-doc --sha256 <sha256>

# 退出登录
rtcloud logout
```
