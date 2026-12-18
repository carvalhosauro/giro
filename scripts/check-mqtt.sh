#!/usr/bin/env bash
# Run the broker and its test clients entirely on an isolated loopback device.
# Send only role credentials to tmpfs. Existing Compose mounts keep their labels.
set -euo pipefail
cd "$(dirname "$0")/.."
tar -cf - -C infra mosquitto.conf -C ../.giro server/server.{crt,key} sim/bed-{01,02}.{crt,key} \
    -C broker acl ca.crt mosquitto.crt mosquitto.key |
    docker run --rm -i --network none --user 1883:1883 \
        --tmpfs /certs:uid=1883,gid=1883,mode=0700 \
        --entrypoint sh eclipse-mosquitto:2 -ec '
cd /certs
tar -xf -
mosquitto -c mosquitto.conf >broker.log 2>&1 &
pid=$!
trap "kill $pid 2>/dev/null || true" EXIT

mqtt() {
    program=$1
    identity=$2
    shift 2
    "$program" -h 127.0.0.1 -p 8883 -V mqttv5 --cafile ca.crt \
        --cert "$identity.crt" --key "$identity.key" -q 1 "$@"
}

for i in 1 2 3 4 5; do
    if nc -z 127.0.0.1 8883; then break; fi
    if ! kill -0 "$pid" 2>/dev/null; then cat broker.log; exit 1; fi
    sleep 1
done

bed=giro/v1/uti/bed-01
mqtt mosquitto_pub sim/bed-01 -t "$bed/occupancy" -m occupied -r
test "$(mqtt mosquitto_sub server/server -t "giro/v1/uti/+/occupancy" -W 3 -C 1)" = occupied
mqtt mosquitto_pub server/server -t "$bed/cmd" -m ack -r
test "$(mqtt mosquitto_sub sim/bed-01 -t "$bed/cmd" -W 3 -C 1)" = ack

if mosquitto_pub -h 127.0.0.1 -p 8883 --cafile ca.crt -q 1 \
    -t "$bed/occupancy" -m denied >/dev/null 2>&1; then
    echo "Conexão sem certificado aceita indevidamente" >&2
    exit 1
fi

deny_publish() {
    # MQTT 5 PUBACK reason code 0x87 is Not Authorized.
    result=$(mqtt mosquitto_pub "$1" -t "$2" -m denied -d 2>&1 || true)
    if ! echo "$result" | grep -Eq "RC:135|Not authorized"; then
        echo "Faltou recusa de publicação para $1 em $2. $result" >&2
        exit 1
    fi
}
deny_publish sim/bed-02 "$bed/occupancy"
deny_publish sim/bed-01 "$bed/cmd"
deny_publish sim/bed-01 giro/v1/other/bed-01/status
deny_publish server/server "$bed/telemetry"
if mqtt mosquitto_sub sim/bed-02 -t "$bed/cmd" -W 1 -C 1 2>/dev/null; then
    echo "Comando entregue a outro leito" >&2
    exit 1
fi
kill "$pid"
wait "$pid"
test -s /mosquitto/data/mosquitto.db
echo "Mosquitto OK: mTLS, ACL por leito e por tópico, persistência"
'
