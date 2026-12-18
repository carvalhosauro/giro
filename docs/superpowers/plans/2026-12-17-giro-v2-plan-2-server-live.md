# Giro v2 — Plano 2 · Servidor e simulação ao vivo

O objetivo é demonstrar, em ambiente virtual, como dez leitos continuam decidindo ocupação durante falhas e como o servidor recupera o estado sem liberar um leito por engano. A [especificação](../specs/2026-12-17-giro-v2-design.md) define os cenários. O [Plano 1](2026-12-17-giro-v2-plan-1-core-eval.md) cobre a avaliação offline. O painel e a medição até a exibição no navegador ficam para o Plano 3.

## Entregas e critérios de aceite

- [x] O [simulador](../../../crates/giro-sim/src/live/node.rs) gera leituras a 10 Hz, executa o mesmo núcleo do experimento offline e mantém uma fila SQLite por leito. O processo continua amostrando quando o MQTT cai.
- [x] O [Mosquitto](../../../infra/mosquitto.conf) exige certificados de cliente. Cada leito publica apenas nos seus tópicos e lê apenas seus comandos.
- [x] O [proxy TCP](../../../crates/giro-sim/src/live/proxy.rs) corta conexões existentes e impede novas conexões no trecho escolhido.
- [x] O [servidor](../../../crates/giro-server/src/ward.rs) aplica a máquina de estados e só confirma o evento após gravá-lo. Uma sequência repetida gera registro de replay e nova confirmação, sem repetir a transição.
- [x] O [histórico SQLite](../../../crates/giro-server/src/store.rs) permite recuperar o estado administrativo após reinício. A observação física volta como desconhecida até receber dados atuais.
- [x] A [API](../../../crates/giro-server/src/api.rs) fornece estados, histórico, higienizações e controles da demonstração. O WebSocket publica os dez leitos a cada segundo.
- [x] O [Compose](../../../compose.yaml) executa os três serviços localmente. Os testes exercitam reconexão, rejeição de crachá antigo e reinícios reais do servidor e do broker.

## Caminho dos dados

```text
giro-sim   modelo físico → giro-core → fila de eventos ──┐
                                      telemetria ───────┤
                                                       ↕ proxy por nó
                                                 Mosquitto com mTLS
                                                       ↕ proxy do servidor
giro-server   API REST e WebSocket ← giro-state + histórico SQLite
                   ↕
              controle interno do simulador
```

Os tópicos têm o prefixo `giro/v1/uti/{bed}/`. As mensagens `occupancy` e `badge` usam QoS 1 e sequência crescente por leito. A confirmação do servidor chega em `cmd`. A fila comporta 256 eventos, prioriza as ocupações mais recentes e informa perdas em `dropped`. A telemetria usa QoS 0, leva a última sequência e fica fora da fila. O tópico `status` inclui o aviso de desconexão inesperada do MQTT.

A decisão local exige 5 s de evidência para a entrada e 30 s contínuos de ausência para a saída. O servidor marca a observação como `Unknown` ao detectar desconexão, dados sem evidência válida ou telemetria com mais de 4 s de atraso. A verificação periódica ocorre a cada segundo. O campo `online` indica comunicação recente. A última amostra pode continuar visível após uma queda.

A alta inicia a pendência de limpeza. Um toque de crachá fictício inicia a sessão. Para encerrar, o mesmo responsável precisa tocar de novo após o tempo mínimo e com desocupação confirmada por telemetria atual. O padrão de 20 minutos é um parâmetro da simulação. Somente identificadores fictícios devem ser usados. O histórico do servidor guarda um pseudônimo do crachá.

## Demonstração local

Execute os comandos na raiz do repositório com Docker Compose, Bash, OpenSSL e curl.

```sh
./scripts/bootstrap.sh
docker compose up -d --build
. ./.giro/demo.env
base=http://127.0.0.1:18080
curl -fsS "$base/health"
curl -fsS -H "Authorization: Bearer $GIRO_TOKEN" "$base/api/beds"
```

O bootstrap preserva as credenciais válidas em `.giro/`. A CA privada permanece no host. O Compose publica somente a API em loopback. Para trocar a porta, defina `GIRO_PORT` e ajuste a URL. Use `docker compose down` para parar os serviços preservando os volumes.

Com o primeiro leito disponível, reserve-o e deite o paciente virtual.

```sh
curl -fsS -H "Authorization: Bearer $GIRO_TOKEN" -H 'Content-Type: application/json' \
  -d '{"action":"reserve"}' "$base/api/beds/bed-01/commands"
curl -fsS -H "Authorization: Bearer $GIRO_TOKEN" -H 'Content-Type: application/json' \
  -d '{"action":"pose","bed":"bed-01","pose":"lying_center"}' "$base/api/demo"
sleep 7
curl -fsS -H "Authorization: Bearer $GIRO_TOKEN" "$base/api/events?bed=bed-01&limit=5"
```

O histórico deve mostrar a reserva e um evento de ocupação. O horário `ts` usa milissegundos desde a época Unix. A ordem da lista é a de gravação, do registro mais recente ao mais antigo.

## Contrato para o painel

Os scripts do Plano 2 usam o cabeçalho `Authorization: Bearer`, inclusive na abertura do WebSocket. O [Plano 3](2026-12-17-giro-v2-plan-3-panel.md) adicionou login e sessões de navegador com controle por perfil.

| Método e rota | Uso |
|---|---|
| `GET /health` | Disponibilidade do processo HTTP. A conexão MQTT é indicada nos leitos. |
| `GET /api/beds` | Estado administrativo, observação física, sequência, instante de entrada no estado e última telemetria. |
| `GET /api/ws` | Abertura WebSocket com a mesma lista de leitos em JSON. |
| `POST /api/beds/{bed}/commands` | Campo `action` com `reserve`, `cancel`, `discharge`, `block` ou `unblock`. Transição inválida retorna HTTP 409. |
| `GET /api/events` | Auditoria completa, inclusive de demonstrações anteriores. Aceita `bed` e `limit` com padrão 100 e máximo 1000. |
| `GET /api/cleaning` | Inícios, recusas, interrupções e conclusões desde o último reset. Aceita `bed`, `staff` pseudonimizado e `limit`. |
| `GET /api/integrity` | Confere a cadeia SHA-256 e retorna `ok` e `count` em caso de sucesso. A cadeia detecta alterações simples. Quem controla todo o banco poderia reconstruí-la. |
| `GET /api/demo` | Poses, apoio, falhas injetadas, conexões e quantidade de eventos pendentes. |
| `POST /api/demo` | Ações descritas abaixo. Cada ação afeta a demonstração compartilhada. |

### Ações do simulador

Envie um objeto JSON com `action` e os campos correspondentes. Para ações individuais, informe `bed` entre `bed-01` e `bed-10`.

| Ação | Campos e efeito |
|---|---|
| `pose` | `bed` e `pose` com `empty`, `lying_center`, `lying_left`, `lying_right`, `sitting_edge` ou `repositioning`. |
| `nurse` | `bed` e `enabled` booleano para simular apoio de um profissional. |
| `fault` | `bed`, `target` entre `a`, `b`, `c`, `d` e `radar`, e `kind` entre `missing`, `zero`, `noise`, `stuck` e `out_of_range` (só pressão). Envie `null` em `kind` para restaurar o canal. |
| `badge` | `bed` e `badge_id` inteiro fictício. O evento passa pela fila e pelo MQTT. |
| `reboot` | `bed`. Reinicia o nó, mantém a pose e a sequência e reaprende a ocupação. |
| `replay` | `bed`. Reenvia o último evento confirmado para testar deduplicação. |
| `link` | `link` com o nome de um leito, `broker` ou `server`, e `enabled` booleano. O proxy interrompe ou restabelece o caminho TCP. A opção `internet` altera apenas o indicador de acesso externo simulado. |
| `reset` | Restaura leitos vazios e conexões, limpa as filas pendentes e preserva a auditoria e os contadores de sequência. |

## Verificação reproduzível

Os [testes de Rust](../../../README.md#componentes-e-testes) incluem fila cheia, sequências duplicadas, integridade e reconstrução de estado. O script de MQTT usa um broker isolado para testar permissões e certificados.

```sh
./scripts/check-mqtt.sh
```

O teste com Python 3 reinicializa todos os leitos antes e depois da execução. Use uma demonstração sem atividade em andamento. O comando abaixo reduz apenas o mínimo de limpeza para 1 s, preserva os 30 s de ausência e restaura a configuração padrão ao sair.

```sh
(
  set -e
  trap 'docker compose up -d --no-build' EXIT
  GIRO_CLEANING_MS=1000 docker compose up -d --build
  python3 scripts/smoke.py --restart
)
```

O [teste integrado](../../../scripts/smoke.py) corta conexões, verifica armazenamento e reenvio, reinicia um nó ocupado, injeta falhas em todos os canais e confere os critérios de liberação. A opção `--restart` também reinicia os contêineres do servidor e do Mosquitto pelo Compose. O socket do Docker permanece fora dos contêineres.
