#!/usr/bin/env bash
# Rehearse the local HTTPS overlay without installing a CA into the host's trust store.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ${GIRO_DOMAIN:-localhost} != localhost ]]; then
    echo 'Esta verificação usa o domínio local localhost.' >&2
    exit 1
fi
url="https://localhost:${GIRO_HTTPS_PORT:-19443}"
src="http://localhost:${GIRO_REDIRECT_PORT:-19080}"
cert="$PWD/.giro/proxy.crt"
compose=(docker compose -f compose.yaml -f compose.https.yaml)
for _ in {1..30}; do
    if "${compose[@]}" exec -T proxy test -s /data/caddy/pki/authorities/local/root.crt 2>/dev/null; then
        break
    fi
    sleep 1
done
"${compose[@]}" cp proxy:/data/caddy/pki/authorities/local/root.crt "$cert"
export SSL_CERT_FILE="$cert"
target=$(curl -fsS -o /dev/null -w '%{redirect_url}' "$src/health")
[[ $target == "$url/health" ]]
curl -fsS --retry 10 --retry-connrefused --retry-delay 1 --cacert "$cert" "$url/health" | grep -q '"ok":true'
GIRO_URL="$url" python3 scripts/check-roles.py
echo "OK  Redirecionamento, certificado, sessões HTTPS e WebSocket em $url"
