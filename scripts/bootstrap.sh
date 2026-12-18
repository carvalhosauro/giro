#!/usr/bin/env bash
# Local demo provisioning. The signing key is never mounted in a container.
set -euo pipefail
umask 077
cd "$(dirname "$0")/.."
mkdir -p .giro
chmod 700 .giro
cd .giro

touch demo.env
chmod 600 demo.env
# Migrate existing installations without rotating any working credential.
for key in GIRO_TOKEN GIRO_PASSWORD_DEMO GIRO_PASSWORD_ENFERMAGEM GIRO_PASSWORD_GESTAO; do
    if ! grep -q "^${key}=" demo.env; then
        secret=$(openssl rand -hex 32)
        printf '%s=%s\n' "$key" "$secret" >>demo.env
        unset secret
    fi
done
grep "^GIRO_TOKEN=" demo.env >sim.env

if [[ ! -e ca.key && ! -e ca.crt ]]; then
    openssl req -new -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 \
        -nodes -days 3650 -sha256 -subj '/CN=Giro Demo CA' \
        -addext 'basicConstraints=critical,CA:TRUE,pathlen:0' \
        -addext 'keyUsage=critical,keyCertSign,cRLSign' \
        -keyout ca.key -out ca.crt
fi
chmod 600 ca.key
openssl verify -CAfile ca.crt ca.crt >/dev/null

# Each non-root container only sees its own read-only directory. The private
# parent (.giro, mode 0700) excludes other local users regardless of host UID.
for role in broker server sim; do
    mkdir -p "$role"
    chmod 755 "$role"
    install -m 444 ca.crt "$role/ca.crt"
done

issue() {
    local role=$1 cn=$2 purpose=$3
    local key="$role/$cn.key" crt="$role/$cn.crt"
    if [[ ! -s "$key" ]]; then
        openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:prime256v1 -out "$key"
    fi
    if [[ ! -s "$crt" ]] || ! openssl x509 -in "$crt" -checkend 86400 -noout >/dev/null ||
       ! openssl verify -CAfile ca.crt "$crt" >/dev/null 2>&1 ||
       ! cmp -s <(openssl x509 -in "$crt" -pubkey -noout) <(openssl pkey -in "$key" -pubout); then
        openssl req -new -key "$key" -subj "/CN=$cn" |
            openssl x509 -req -days 365 -sha256 -CA ca.crt -CAkey ca.key \
                -set_serial "0x$(openssl rand -hex 16)" -out "$crt.new" \
                -extfile <(printf '%s\n' 'basicConstraints=critical,CA:FALSE' \
                    'keyUsage=critical,digitalSignature' "extendedKeyUsage=$purpose" "${4:-}")
        mv -f "$crt.new" "$crt"
    fi
    chmod 444 "$key" "$crt"
}

issue broker mosquitto serverAuth 'subjectAltName=DNS:mosquitto,DNS:giro-sim,DNS:localhost,IP:127.0.0.1'
issue server server clientAuth
beds=(bed-{01..10})
for bed in "${beds[@]}"; do
    issue sim "$bed" clientAuth
done

# Use exact topic names. Authenticated clients receive no other permissions.
topics=(occupancy telemetry status badge)
{
    echo 'user server'
    for bed in "${beds[@]}"; do
        for topic in "${topics[@]}"; do
            echo "topic read giro/v1/uti/$bed/$topic"
        done
        echo "topic write giro/v1/uti/$bed/cmd"
    done
    for bed in "${beds[@]}"; do
        echo "user $bed"
        for topic in "${topics[@]}"; do
            echo "topic write giro/v1/uti/$bed/$topic"
        done
        echo "topic read giro/v1/uti/$bed/cmd"
    done
} >broker/acl.new
chmod 444 broker/acl.new
mv -f broker/acl.new broker/acl
echo "Credenciais locais prontas em .giro/"
