# Diehao Sync Server (`diehao-sync-server`)

Self-hosted, zero-knowledge multi-device sync backend for **Diehao (Multi-Agent Account Manager)**.
Supports user/device authentication, optimistic-locked encrypted snapshots, incremental encrypted event logs (group chats, direct chats, notes), WebSocket realtime push, and encrypted blob storage.

## Quick Start (Docker)

Uses prebuilt multi-arch image `ghcr.io/ldjx7/diehao-sync-server:latest` (`linux/amd64`, `linux/arm64`):

```bash
cd sync-server
docker compose up -d
```

Server listens on `http://0.0.0.0:8787` by default. Put Nginx / Caddy / Cloudflare Tunnel with HTTPS in front for public access.

## One-Click Deploy (Cloudflare Workers)

[![Deploy to Cloudflare](https://deploy.workers.cloudflare.com/button)](https://deploy.workers.cloudflare.com/?url=https://github.com/ldjx7/multi-agent-account-manager/tree/main/sync-server-cf)

After deploying, adjust `ALLOW_REGISTER` / `INVITE_CODE` or bind a custom domain in the Cloudflare Dashboard (`sync-server-cf/`).

## Environment Variables

| Variable | Default | Description |
| --- | --- | --- |
| `BIND_ADDR` | `0.0.0.0:8787` | Listen address |
| `DATA_DIR` | `./data` | Directory for `sync.db` and `blobs/` |
| `ALLOW_REGISTER` | `first_only` | `first_only` (auto-lock after first user), `true`, or `false` |
| `INVITE_CODE` | *(empty)* | Optional invite code required by `/v1/auth/register` |
| `MAX_SNAPSHOT_BYTES` | `16777216` | Maximum snapshot JSON size (16 MiB) |
| `MAX_BLOB_BYTES` | `20971520` | Maximum encrypted blob size (20 MiB) |
