# Self-hosting

The server is one container, which you build from this source: there is no published image. You need Docker with Compose; the defaults should be enough to start it. This setup has had little testing.

Running a server makes you responsible for its security, its backups and the data on it. The software hasn't had a security review, so prefer a private network (Tailscale or another VPN) to the open internet.

```sh
git clone https://github.com/bunkerli/photos.git
cd photos/backend/selfhost
cp .env.example .env
docker compose up -d --build
```

The server should now answer on `http://localhost:8080`, on this machine only. Bunkerli Photos on the same Mac (or the iOS simulator) can sign up against that address.

## Reach it from your phone

Pick one; both are meant to give the apps an HTTPS address.

**A domain** (the server is on the internet): point the domain's DNS at the machine, open ports 80 and 443, set `BUNKERLI_DOMAIN` in `.env`, then

```sh
docker compose --profile domain up -d
```

Caddy gets the certificate and the apps connect to `https://<BUNKERLI_DOMAIN>`.

**Tailscale** (keeps it off the open internet): turn on MagicDNS and HTTPS certificates for the tailnet, make an auth key, set `TS_AUTHKEY` in `.env`, then

```sh
docker compose --profile tailscale up -d
```

The apps connect to `https://bunkerli.<your tailnet>.ts.net` (`BUNKERLI_TAILSCALE_NAME` changes `bunkerli`).

The server accepts plain HTTP only from clients that address it as `localhost`; anything else must come through HTTPS, which Caddy and Tailscale report to it.

## The pepper

Stored password hashes are mixed with a secret, the pepper. Without `BUNKERLI_PEPPER` the server makes one at the first start, keeps it in its data volume (`.accounts/pepper`) and warns at every start: anyone with a copy of the data volume, a backup for instance, then has the pepper as well. To keep them apart, put the file's contents in `BUNKERLI_PEPPER` and delete the file:

```sh
docker compose exec bunkerli cat /var/lib/bunkerli/.accounts/pepper
```

Changing the pepper later makes every stored password wrong, so keep the one the accounts were made with.

## Who can sign up

By default anyone who can reach the server can create an account, and the server says so in its log at every start. Check that is what you want. On a public domain, set `BUNKERLI_INVITE_CODE` (at least 12 letters and digits) so new accounts must enter it, and set `BUNKERLI_ALLOW_REGISTRATION=false` once everyone has an account.

## Settings

All in `.env`, all optional.

| Variable | Default | |
| --- | --- | --- |
| `BUNKERLI_DOMAIN` | | The domain Caddy serves (`--profile domain`) |
| `TS_AUTHKEY` | | Tailscale auth key (`--profile tailscale`) |
| `BUNKERLI_PEPPER` | made by the server | Secret mixed into password hashes (`openssl rand -base64 32`) |
| `BUNKERLI_INVITE_CODE` | none: anyone can sign up | A code new accounts must enter |
| `BUNKERLI_ALLOW_REGISTRATION` | `true` | `false` closes sign-up |
| `BUNKERLI_PORT` | `127.0.0.1:8080` | Where the server's own port is published |
| `BUNKERLI_DATA_DIR` | `bunkerli-data` volume | Accounts and commit logs (small; keep on fast storage) |
| `BUNKERLI_BLOB_DIR` | `bunkerli-blobs` volume | Encrypted blobs (bulk; can be a mounted disk) |
| `BUNKERLI_DATABASE_URL` | | Postgres instead of SQLite and files (needs `BUNKERLI_PEPPER`) |
| `BUNKERLI_STORAGE_LIMIT_BYTES` | 100 GiB | Storage for each new account |
| `BUNKERLI_TRAFFIC_LIMIT_BYTES` | 10 TiB | Upload plus download per month for each new account |
| `BUNKERLI_PACK_SIZE` | 65536 | Small blobs are gathered into pack files of about this size; `-1` turns it off |
| `BUNKERLI_ALLOW_PERMANENT_DELETE` | `false` | Lets clients delete blobs for good from Lost & found, with no way back |
| `BUNKERLI_ALLOWED_HOSTS` | `*` | Host names the server answers to (`a.example;b.example`) |
| `BUNKERLI_TRUSTED_PROXIES` | private ranges | Proxies whose forwarded headers are believed |
| `BUNKERLI_UID` / `BUNKERLI_GID` | 1654 | The user the server runs as |
| `BUNKERLI_MEM_LIMIT` | 2g | Container memory limit |
| `BUNKERLI_IMAGE` | `bunkerli-server:local` | What to name the image Compose builds from this checkout |

A folder for `BUNKERLI_DATA_DIR` or `BUNKERLI_BLOB_DIR` must be writable by the server's user: `sudo chown 1654:1654 <folder>`. Limits apply to accounts created after they are set.

## Back up and update

Back up the data and blob volumes together, and test restoring them. File contents and names are meant to be encrypted in them; account and commit metadata isn't. Keep `.env` (and the pepper, if you moved it there) somewhere else.

To update: back up, then `git pull && docker compose up -d --build`. An update may be incompatible with your data.

---

Bunkerli is provided as is, without warranty. This page describes the intended design, which the code may not match everywhere. See [Status and disclaimer](disclaimer.md).
