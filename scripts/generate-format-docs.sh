#!/usr/bin/env bash
# Writes docs/formats.md (the vault's stored formats, from core/crates/bunkerli-core/src/schema.rs) and
# docs/server-records.md (what the server keeps, from backend/bunkerli-server/src/records.rs);
# features.md "Stored format docs". `cargo test` fails while either page is out of date, so CI and
# scripts/ci/local.sh catch a field added without this.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root/core"
UPDATE_FORMAT_DOCS=1 cargo test -q --locked -p bunkerli-core --test format_docs the_page_is_current
cd "$root/backend/bunkerli-server"
UPDATE_FORMAT_DOCS=1 cargo test -q --locked records::tests::the_page_is_current
echo "Wrote docs/formats.md and docs/server-records.md"
