# Giro v2

[![Verificações do Giro](https://github.com/carvalhosauro/giro/actions/workflows/ci.yml/badge.svg)](https://github.com/carvalhosauro/giro/actions/workflows/ci.yml)

Simulador de ocupação de leitos para a revisão do TCC. O Plano 1 cobre a decisão de ocupação na borda, o ciclo administrativo do leito e a avaliação offline. O [Plano 2](docs/superpowers/plans/2026-12-17-giro-v2-plan-2-server-live.md) integra dez leitos virtuais, Mosquitto e uma API local. O [Plano 3](docs/superpowers/plans/2026-12-17-giro-v2-plan-3-panel.md) adiciona o painel web com vista 2D, higienização, falhas e resultados. O [Plano 4](docs/superpowers/plans/2026-12-17-giro-v2-plan-4-ci-https.md) automatiza os testes e prepara o HTTPS. A hospedagem do painel aguarda a contratação de VPS e domínio.

[Relatório de avaliação](results/summary.md) · [Latências](results/fig-latency.svg) · [Sensibilidade](results/fig-sweep.svg) · [Especificação](docs/superpowers/specs/2026-12-17-giro-v2-design.md)

## Executar a demonstração local

Use Docker com Compose, Bash e OpenSSL. Na raiz do projeto, execute

```sh
./scripts/bootstrap.sh
docker compose up -d --build
curl -fsS http://127.0.0.1:18080/health
```

Abra o [painel do Giro](http://127.0.0.1:18080/), escolha **Demonstração** e consulte a senha gerada nesta máquina. Faça isso em um terminal privado, antes de compartilhar a tela.

```sh
sed -n 's/^GIRO_PASSWORD_DEMO=//p' .giro/demo.env
```

No mapa, selecione **Simular cenário** e escolha a admissão sem o sensor A. O painel abre a vista do leito para acompanhar a decisão de ocupação. Veja o [roteiro do Plano 3](docs/superpowers/plans/2026-12-17-giro-v2-plan-3-panel.md) para testar os outros perfis e a higienização.

### API para scripts

A [verificação de saúde](http://127.0.0.1:18080/health) indica se a API está respondendo. Para consultar os dez leitos, carregue o token gerado no computador e aguarde a primeira telemetria.

```sh
. ./.giro/demo.env
curl -fsS -H "Authorization: Bearer $GIRO_TOKEN" http://127.0.0.1:18080/api/beds
```

A pasta privada `.giro/` guarda as credenciais. O comando `docker compose down` encerra a demonstração e preserva os volumes. Veja o [roteiro do Plano 2](docs/superpowers/plans/2026-12-17-giro-v2-plan-2-server-live.md) para controlar os leitos, simular falhas e executar os testes de integração.

## Reproduzir o experimento offline

Use Rust 1.100 ou posterior com Cargo. Na raiz do repositório, execute

```sh
cargo run --locked --release -p giro-sim --bin giro-eval -- run
```

O comando gera os seis arquivos de [results/](results/) com nove cenários, 30 sementes por cenário e cinco detectores. O Cargo baixa as dependências na primeira execução. Depois de executar `cargo fetch --locked`, é possível acrescentar `--offline` logo após `cargo run`.

Para uma execução rápida em outra pasta, sem a varredura de tempos, use

```sh
cargo run --locked --release -p giro-sim --bin giro-eval -- run --seeds 1 --skip-sweep --out target/rapido
```

Para testar outro conjunto de cenários, copie os [arquivos TOML](scenarios/) para uma pasta e informe `--scenarios caminho/da/pasta`. Cada arquivo precisa de nome único, duração positiva e uma sequência de poses iniciada em zero. A frequência padrão é 10 Hz. Intervalos de falha e apoio incluem o início e excluem o fim.

## Interpretar os resultados

- **v1-a a v1-d** representam quatro posições hipotéticas de um único sensor. O circuito original no Cirkit Design não fixou o local do FSR. Cada detector usa apenas a leitura do seu canal acima de 500.
- **v2** combina quatro canais de pressão e radar. A configuração principal exige 5 s de evidência para entrar e 30 s contínuos de ausência para sair. As latências medem o tempo simulado até a decisão local, sem rede ou painel.
- O [CSV de execuções](results/runs.csv) registra uma matriz de confusão por cenário, semente e detector. A acurácia total pondera as amostras igualmente, dando mais peso ao turno de 12 h. Compare também as linhas por cenário.
- O [CSV de eventos](results/events.csv) permite reconstruir a CDF. Cada transição admite uma única detecção do mesmo tipo em até 60 s e antes da próxima mudança real. Eventos perdidos e detecções falsas ficam fora da curva e aparecem nas contagens. Uma latência de zero indica detecção no mesmo quadro.
- A [varredura](results/sweep.csv) compara 16 combinações de tempos sobre os mesmos quadros. Os parâmetros principais permanecem fixos.

As leituras vêm de um [modelo sintético](crates/giro-sim/src/physics.rs). Os resultados descrevem as condições simuladas. Não houve validação em colchão físico ou em ambiente clínico.

## Componentes e testes

| Crate | Responsabilidade |
|---|---|
| [giro-core](crates/giro-core/src/lib.rs) | Biblioteca Rust `no_std` sem dependências. Monitora a saúde dos canais e decide a ocupação. |
| [giro-state](crates/giro-state/src/lib.rs) | Sete estados administrativos. Exige desocupação confirmada, duração mínima e novo toque do responsável para encerrar a limpeza. |
| [giro-sim](crates/giro-sim/src/lib.rs) | Geração de amostras, falhas, detectores, métricas e relatórios. O binário [giro-live](crates/giro-sim/src/live/mod.rs) executa a frota com o recurso `live`. |
| [giro-wire](crates/giro-wire/src/lib.rs) | Configuração MQTT, certificados, tópicos e autenticação da API. |
| [giro-server](crates/giro-server/src/main.rs) | Recepção de eventos, histórico SQLite, estados dos leitos, REST e WebSocket. |

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-features --all-targets -- -D warnings
cargo test --locked --workspace --all-features
rustup target add riscv32imc-unknown-none-elf
cargo build --locked -p giro-core --target riscv32imc-unknown-none-elf
```

A última etapa verifica a compilação da biblioteca para RISC-V. O firmware do dispositivo continua opcional.
