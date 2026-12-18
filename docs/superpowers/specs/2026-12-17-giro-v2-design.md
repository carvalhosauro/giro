# Giro v2 — Monitoramento de leitos de UTI (TCC e ambiente virtual)

Data: 2026-12-17 · Status: rascunho para aprovação

## 1. Intenção e porquê

O TCC foi apresentado em 2026-12-16. O protótipo v1 foi um circuito no Cirkit Design com 1 FSR, limiar fixo 500, botão de limpeza, Wi-Fi e broker público HiveMQ. A posição do FSR no colchão ficou em aberto. A banca pediu ajustes e há **30 dias** para reenviar.

Recomendações da banca (palavras do autor):

1. **Redundância nos sensores**
2. **Segurança nos dados**
3. **Arquitetura sugerida**
4. **Comportamento em casos extremos** — falta de internet, como garantir disponibilidade "e afins"

Limitação declarada no próprio TCC: sem mensuração sistemática de acurácia e latência.

**Entrega em 30 dias:** TCC revisado e ambiente virtual funcional, com código e link para a banca acompanhar a operação e provocar falhas pelo navegador. As tabelas e figuras do TCC devem ser reproduzíveis com cenários versionados, seeds fixas e um comando. A redação do artigo fica para depois da reentrega.

Referência de conteúdo: doc "Evolução do protótipo IoT de monitoramento de leitos de UTI" (claude.ai, só resumo executivo preenchido).

## 2. Objetivos, não-objetivos, anti-objetivos

**Objetivos**
- G1 Redundância: 4 canais de pressão (A–D) + radar mmWave como sensor heterogêneo; fusão tolera falha de canais e degrada de forma visível.
- G2 Segurança: broker local com TLS, credencial por dispositivo, ACL por tópico, proteção contra replay; log de eventos à prova de adulteração; sem dado de paciente.
- G3 Arquitetura: borda autônoma + servidor local, documentada com diagrama e justificativa por camada.
- G4 Casos extremos: sistema não depende de internet; queda de rede/broker/servidor/energia/sensor tem comportamento definido, demonstrável no painel de falhas e coberto por teste.
- G5 Medição: simulador multi-leitos com verdade de campo → matriz de confusão e distribuições de latência; comparação **v1 (limiar 500, 1 sensor) vs v2 (fusão)**.
- G6 Higienização por crachá NFC (simulado): quem limpou, início, fim, duração, tempo mínimo.
- G7 Firmware ESP32 em Rust compartilhando a mesma lógica (extra opcional, rodando no Wokwi).

**Não-objetivos (trabalho futuro, citado no artigo)**
- HL7 v2 ADT / FHIR R4 / webhooks.
- Hardware físico (células de carga, PoE, nobreak reais).
- Telas de gestão além do log de higienização — aguardam entrevista do autor com profissional da área.
- ML / predição de giro.
- Multi-hospital, multi-UTI.

**Anti-objetivos (falha mesmo se "funcionar")**
- Demo encenada: painel animado por script que não passa pela arquitetura real (MQTT, TLS, servidor, banco).
- Qualquer dependência de internet/nuvem para o estado do leito estar correto na UTI.
- Armazenar dado identificável de paciente.
- Resultados que não se regeneram com um comando ou que dependem de uma vitória da v2.
- Duas implementações divergentes do algoritmo (uma no firmware, outra no simulador).

## 3. Restrições

- Prazo: 30 dias (até ~2027-01-16), um desenvolvedor (autor), confortável em Rust.
- Linguagem: **Rust** para núcleo, servidor, simulador e firmware. Painel web em TypeScript, build com Bun.
- Acesso da banca: URL pública HTTPS. A URL pública é só para a banca ver; a arquitetura descrita roda inteira em rede local.
- Custo de hospedagem baixo (estudante).

## 4. Abordagens consideradas

| | Abordagem | Trade-off | Decisão |
|---|---|---|---|
| A | **Gêmeo digital com arquitetura real**: broker Mosquitto TLS/ACL, servidor, leitos simulados publicando MQTT, painel + painel de falhas, docker-compose com URL pública. Wokwi como extra. | Exige mais trabalho e um host ativo. Demonstra os quatro pedidos da banca e gera os resultados do TCC. | **Escolhida pelo autor** |
| B | Wokwi como vitrine principal | Firmware real no navegador, mas 1 leito, falhas difíceis de injetar, sem medição multi-leito, depende do broker do Wokwi. | Rejeitada; vira extra opcional |
| C | Tudo em JS no navegador (site estático) | Hospedagem trivial, mas é encenação — sem MQTT/TLS/rede real. Fere o anti-objetivo. | Rejeitada |

Linguagem: Node (padrão inicial) → Bun ou Rust avaliados. **Rust escolhido pelo autor**: permite uma crate `no_std` única com fusão e lógica de borda usada no firmware, no simulador e no servidor ("é o mesmo código" vira argumento do artigo); `enum` + `match` exaustivo na máquina de estados.

## 5. Arquitetura

```
 ┌──────────── Leito (borda) ────────────┐        ┌──────── Servidor local da UTI ────────┐
 │ A B C D (pressão) + radar             │  MQTT  │  Mosquitto (TLS, ACL por dispositivo)  │
 │ giro-core: saúde dos canais,          │ ─────► │            │                           │
 │   fusão, integrador de evidência      │  TLS   │  giro-server                           │
 │ LED/buzzer local (estado de ocupação) │        │   ingestão idempotente (node, seq)     │
 │ buffer store-and-forward (seq)        │        │   máquina de estados do leito (7)      │
 │ leitor NFC                            │        │   event store SQLite (hash encadeado)  │
 └───────────────────────────────────────┘        │   API REST + WebSocket + painel web    │
                                                  └─────────────────┬──────────────────────┘
                                                                    │ HTTPS (rede local;
                                                                    ▼  URL pública só na demo)
                                                         Painel: enfermagem / demo / avaliação
```

Divisão borda × servidor (decisão de design):
- **Borda decide ocupação** (fusão + histerese). Motivo: funciona sem servidor e sem rede; sinalização local continua.
- **Servidor decide estado do leito** (7 estados), porque depende de entradas humanas (alta, reserva, bloqueio, NFC) e de agregação.
- Borda envia **eventos de ocupação** (mudanças) + **telemetria amostrada** (ocupação atual, canais, score, saúde) + heartbeat. A telemetria permite recuperar a observação atual após reconexão mesmo sem mudança de ocupação.

### Crates (workspace Cargo)

| Crate | Tipo | Conteúdo |
|---|---|---|
| `giro-core` | lib `no_std`, sem alocação (heapless) | tipos, normalização de canais, detecção de saúde de canal, fusão ponderada, integrador com histerese, buffer de eventos com `seq`, codec de mensagem. Tempo sempre injetado (ms), sem relógio interno → determinístico. |
| `giro-state` | lib std | máquina de estados do leito (7 estados), comandos, eventos de domínio. Pura. |
| `giro-server` | bin (tokio) | cliente MQTT, ingestão, event store, projeções, API, WebSocket, serve painel embutido, proxy do painel de falhas. |
| `giro-sim` | lib + bin | frota de leitos virtuais (cada um roda `giro-core` como nó de borda e publica MQTT), cenários com verdade de campo, injeção de falhas, avaliação offline com relógio virtual. |
| `giro-fw` | bin esp-rs (workspace separado por causa do target) | firmware ESP32 usando `giro-core`; projeto Wokwi (extra). |
| `web/` | TypeScript + Bun | painel; build estático embutido no binário do servidor. |

### Tópicos MQTT (proposta)

```
giro/v1/{ward}/{bed}/occupancy   QoS1  evento de mudança de ocupação  {seq, ts, occupied, score, channels_ok}
giro/v1/{ward}/{bed}/telemetry   QoS0  amostra periódica (1 Hz)         {seq, ts, occupied, a,b,c,d, radar, health, score, evidence}
giro/v1/{ward}/{bed}/badge       QoS1  leitura de crachá                {seq, ts, badge_id}
giro/v1/{ward}/{bed}/status      QoS1 retained + LWT   online/offline
giro/v1/{ward}/{bed}/cmd         QoS1  servidor → nó (config, ack de seq)
```

ACL: o dispositivo `bed-07` só publica em `giro/v1/+/bed-07/#` (exceto `cmd`) e só assina o próprio `cmd`. O servidor tem credencial própria.

## 6. Sensores e redundância (G1)

- Canais A–D: pressão em 4 quadrantes do colchão (cabeceira E/D, pés E/D). Radar LD2410C: presença + movimento/estático.
- **Saúde por canal** (na borda), estados `Ok | Stuck | OutOfRange | Disagree | Missing`:
  - Stuck: variância ~0 por janela configurável com leito ocupado.
  - OutOfRange: leitura fora da faixa física/ADC.
  - Disagree: diverge do consenso dos demais por tempo prolongado.
  - Missing: sem leitura.
- Canal não-Ok tem peso zerado (ou reduzido) na fusão; estado de saúde vai na telemetria e vira alerta de manutenção no painel.
- **Modo degradado explícito**: se restarem menos de N canais confiáveis (padrão: radar + ≥1 pressão, ou ≥2 pressões), o nó publica `degraded=true` e o painel marca o leito.

## 7. Fusão e histerese

1. Cada canal → voto `v_i ∈ [0,1]` (pressão normalizada contra calibração de vazio/ocupado; radar: presença 1, ausência 0, movimento recente reforça).
2. `score = Σ w_i·v_i / Σ w_i` sobre canais saudáveis.
3. Livre → Ocupado quando a evidência de presença acumula **~5 s**. Ela sobe com `score ≥ θ_on`, desce com `score ≤ θ_off` e se mantém na zona intermediária.
4. Ocupado → Livre só após **~30 s** de ausência contínua. Iniciar a contagem na primeira leitura com `score ≤ θ_off`. Uma leitura acima desse limite, falta de score ou intervalo maior que `max_dt_ms` interrompe a contagem. Preservar a ocupação até completar uma nova sequência válida.

Motivo da assimetria: reposicionamento, enfermeiro apoiado, paciente sentado na borda não podem gerar "saída".

Fixar os parâmetros (`w_i`, θ_on, θ_off, T_on=5 s, T_off=30 s, janelas de saúde) antes da avaliação principal. A varredura opcional mede a sensibilidade da acurácia e da latência a T_on/T_off. Apresentá-la separadamente e preservar os resultados da configuração inicial.

## 8. Máquina de estados do leito (servidor)

Estados: `Disponivel`, `Reservado`, `Ocupado`, `OcupadoAusente`, `PendenteHigienizacao`, `EmHigienizacao`, `Bloqueado`.

| De | Gatilho | Para |
|---|---|---|
| Disponivel | reserva (manual) | Reservado |
| Disponivel / Reservado | ocupação detectada | Ocupado (se Disponivel sem reserva: alerta "admissão não registrada") |
| Reservado | cancelamento | Disponivel |
| Ocupado | desocupação detectada | OcupadoAusente |
| OcupadoAusente | ocupação detectada | Ocupado |
| Ocupado / OcupadoAusente | alta (manual) | PendenteHigienizacao |
| OcupadoAusente | ausência ≥ T_alta (padrão 2 h, config) | alerta único "possível alta não registrada" — **não muda estado sozinho** |
| PendenteHigienizacao | crachá NFC (início) | EmHigienizacao |
| EmHigienizacao | crachá de outro funcionário | permanece + alerta de identificação divergente |
| EmHigienizacao | mesmo crachá com duração < T_min | permanece + alerta "higienização abaixo do tempo mínimo" |
| EmHigienizacao | mesmo crachá com duração ≥ T_min e ocupação presente ou desconhecida | permanece + alerta com o motivo da recusa |
| EmHigienizacao | mesmo crachá com duração ≥ T_min e desocupação confirmada | Disponivel |
| EmHigienizacao | ocupação detectada | permanece + alerta de ocupação durante higienização |
| EmHigienizacao | desocupação detectada | permanece e aguarda nova leitura do crachá |
| qualquer | bloqueio (manual) | Bloqueado |
| Bloqueado | desbloqueio (manual) | PendenteHigienizacao |

**Regra de liberação.** Manter a observação física (`desconhecida`, `ocupado`, `livre`) separada dos sete estados administrativos. Alta, bloqueio e início de limpeza preservam essa observação. O sensor nunca libera o leito sozinho. Uma tentativa de fim recusada preserva o início e o responsável. Após confirmar a desocupação, o responsável deve passar o crachá novamente.

No início, com dados atrasados ou sem score, a observação é desconhecida. Após reconexão, exigir uma observação atual do nó. Eventos históricos e leituras de crachá anteriores à confirmação de desocupação não podem autorizar o fim da limpeza.

## 9. Higienização por crachá NFC (G6)

- No ambiente virtual: botão "aproximar crachá" por leito, com seleção de funcionário fictício. A leitura percorre o caminho real (nó → MQTT → servidor).
- Registro: `badge_id` → `staff_id` pseudonimizado (tabela local), leito, início, fim, duração e resultado. Registrar cada tentativa de fim recusada com horário e motivo. Bloqueio durante a higienização encerra o registro como interrompido.
- Tela: log de higienizações filtrável por leito e funcionário. Telas de gestão ficam para depois da entrevista do autor.

## 10. Casos extremos e disponibilidade (G4)

| Falha | Comportamento | Demonstrável no painel de falhas |
|---|---|---|
| Sem internet | Nada muda: tudo é rede local. Painel local continua. | Sim (toggle "internet" que só derruba o acesso externo simulado) |
| Nó perde rede/broker | Borda segue decidindo ocupação, LED local correto; eventos em buffer com `seq`; ao reconectar, reenvia; servidor deduplica por `(node, seq)`. Painel marca leito "dados atrasados" via LWT/heartbeat. | Sim |
| Broker cai | Igual ao anterior para todos os nós; servidor reconecta com sessão persistente. | Sim |
| Servidor reinicia | Estado reconstruído do event store; nós reenviam o não-confirmado. | Sim |
| Falha de canal de pressão | Saúde marca canal, peso zera, segue com restantes; alerta de manutenção. | Sim (stuck, zero, ruído, fora de faixa) |
| Radar falha | Idem, só pressão. | Sim |
| Falha de energia do nó | Reinicia, retoma `seq` persistido, estado de ocupação reaprendido em ≤ T_on. | Sim (reboot do nó) |
| Mensagem forjada/replay | Rejeitada (ACL / seq não-monotônico); evento de segurança registrado. | Sim (botão "atacante") |
| Buffer da borda cheio | Descarta telemetria antes de eventos de ocupação; contador de perda reportado. | Por teste |

Fora do virtual (descrito no artigo, não implementado): PoE + nobreak, Ethernet primária com Wi-Fi reserva, broker em par redundante.

## 11. Segurança e LGPD (G2)

- MQTT só em TLS (porta 8883), CA própria gerada por script; credencial por dispositivo; ACL por tópico; acesso anônimo desligado.
- Anti-replay: `seq` monotônico por nó, persistido; servidor rejeita `seq` repetido ou fora de janela.
- Event store append-only com **hash encadeado** (cada evento carrega hash do anterior) → adulteração detectável; endpoint de verificação de integridade.
- Painel com login e perfis mínimos (`enfermagem`, `gestao`, `demo`); a banca entra com perfil `demo`, que também libera o painel de falhas.
- Sem dado de paciente. Funcionário: id pseudonimizado.
- HTTPS na URL pública.

## 12. Painel web

Telas:
1. **Mapa de leitos** — cards com estado, tempo no estado, saúde dos sensores, indicador de dados atrasados; atualiza via WebSocket.
2. **Detalhe do leito** — canais A–D + radar ao vivo, score, evidência, linha do tempo de eventos.
3. **Vista do leito (2D, de cima, SVG animado)** — tela central da demo, por leito. *(pedido do autor)*
   - Desenha: colchão com pontos A–D (intensidade = pressão medida; marca de falha), cone do radar (presença/movimento), silhueta do paciente (deitado, sentado na borda, fora do leito, reposicionando, enfermeiro apoiado), LED local do nó, leitor NFC, ícone de conexão do nó.
   - **Cada componente é compreensível**: rótulo visível + ao passar/clicar abre explicação curta (o que é, o que mede, o que acontece se falhar) e o valor atual. Legenda fixa na tela.
   - **Cada componente é interativo**: clicar num ponto A–D ou no radar → menu de falha (travar, zerar, ruído, fora de faixa, restaurar); clicar no paciente ou nos botões → ação do paciente; clicar no leitor NFC → aproximar crachá (escolhe funcionário); clicar no ícone de conexão → cortar/restaurar rede do nó; botão reiniciar nó.
   - Coluna lateral com três camadas e seus tempos: **verdade** (simulador), **borda** (score, evidência, saúde, LED), **servidor** (estado, alertas, dados atrasados). A divergência entre camadas é o que a banca deve enxergar.
   - Honestidade: só a silhueta vem da verdade do simulador; pontos, radar, LED e estado vêm do caminho real nó → MQTT → servidor.
4. **Painel de falhas (demo)** — visão de todos os leitos (falhas globais: broker, servidor, atacante) e atalhos por leito: falhar canal, falhar radar, cortar rede do nó, reiniciar nó, derrubar/religar broker, reiniciar servidor, enviar mensagem forjada; e controle do "paciente" (deitar, levantar, reposicionar, enfermeiro apoiado).
5. **Higienização** — aproximar crachá, consultar o log e ver o motivo de uma recusa. Ao confirmar a desocupação após uma recusa, orientar o responsável a aproximar o crachá novamente.
6. **Avaliação** — resultados do último experimento (matriz de confusão, latências, v1 vs v2) e botão para rodar cenário ao vivo.

## 13. Simulador e avaliação (G5)

- Leito virtual = modelo de paciente (eventos com verdade de campo) → modelo físico dos sensores (ruído, deriva, reposicionamento, apoio do enfermeiro) → `giro-core` → MQTT.
- **Biblioteca de cenários** versionada (arquivos de dados), incluindo: admissão/alta normal, reposicionamento, sentar na borda, enfermeiro apoiado, ida ao banheiro, falhas de canal, quedas de rede.
- **Comparação simulada.** Aplicar o limiar da v1 a um único canal por vez nas mesmas amostras da v2. Relatar A, B, C e D separadamente como hipóteses de posição. A escala de 12 bits e as cargas são parâmetros do simulador. O circuito original não fornece medidas de desempenho em um colchão real.
- **Modo offline** (relógio virtual, sem rede, rápido): roda cenários × seeds para cada posição da v1 e uma vez para a v2. Publicar os resultados independentemente de qual versão obtiver maior acurácia. Produzir:
  - matriz de confusão por amostra (ocupado/livre);
  - nível de evento: entradas/saídas detectadas, falsas, perdidas;
  - latência individual por evento em `events.csv` e distribuição acumulada empírica (CDF) por detector e tipo de transição. Somente pares válidos entram na curva. Mostrar também quantos eventos foram perdidos e quantas detecções foram falsas;
  - varredura opcional de T_on/T_off.
  Saída: CSV + relatório Markdown + figuras. Um comando regera tudo, inclusive a CDF quando a varredura for cortada.
- **Modo ao vivo**: latência ponta a ponta (mudança física simulada → evento no painel), medida com e sem falhas.

## 14. Implantação

- `docker-compose`: `mosquitto`, `giro-server`, `giro-sim`. Volume para SQLite e certificados.
- Host com URL pública HTTPS para a banca (candidatos: Railway, Fly.io, VPS barata).
- Leitos padrão na demo: 10.
- Ambiente precisa ser reiniciável para um estado limpo conhecido (botão/endpoint "reset demo").
- **Falhas de rede são reais, não simuladas por flag**: um proxy TCP controlável (próprio, em Rust, ou Toxiproxy) fica entre cada nó e o broker e entre servidor e broker. "Cortar rede do nó" corta o link dele no proxy; "derrubar broker" corta todos os links. Evita dar ao painel acesso ao socket do Docker. *(chamada minha)*
- Demo é **compartilhada**: vários membros da banca veem e afetam o mesmo ambiente; o painel mostra quem/quando injetou cada falha e o "reset demo" volta ao estado limpo. *(chamada minha)*
- Idioma: interface em PT-BR; código, identificadores e commits em inglês. *(chamada minha)*

## 15. Testes

- `giro-core`: unitários + property tests (ex.: nunca alterna mais rápido que T_on/T_off; com 1 canal falho o resultado não muda em cenários nominais).
- **Vetores de teste compartilhados**: os mesmos arquivos rodam contra `giro-core` no host e no firmware (quando houver), provando equivalência.
- `giro-state` cobre a tabela inteira, incluindo tentativas de concluir a limpeza com ocupação presente ou desconhecida e a exigência de novo toque após desocupação.
- Integração com Mosquitto real cobre as falhas da seção 10. Testar reconexão durante a limpeza com reenvio de crachá antigo e sem mudança de ocupação. Exigir telemetria atual e novo toque antes da liberação.
- A CI verifica a reprodução dos arquivos versionados, a consistência entre eventos e métricas e a CDF. Mudanças de acurácia devem ser explicadas na revisão, sem exigir vitória da v2.

## 16. Entregáveis

1. **TCC revisado**, com diagrama e justificativa da arquitetura, resposta às quatro recomendações da banca, resultados reproduzíveis e limitações da simulação.
2. **Ambiente virtual**, com URL pública, demonstração de falhas e repositório com código, README, execução local (`docker compose up`) e comando de reprodução das tabelas e figuras.

**Cronograma sugerido para os 30 dias**

| Dias | Marco verificável |
|---|---|
| 1–6 | Núcleo e máquina de estados testados, comparação offline e CDF reproduzíveis |
| 7–13 | Um leito integrado via MQTT/TLS, persistência e reconexão demonstradas |
| 14–20 | Painel multi-leitos com vista 2D, NFC e injeção de falhas |
| 21–23 | URL pública, reset da demo e testes integrados |
| 24–27 | Experimentos finais, tabelas, diagrama e revisão do TCC |
| 28–30 | Correções, ensaio da demonstração e reentrega |

## 17. Decidido pelo autor × deixado ao builder

**Decidido pelo autor:** abordagem A, Rust, Wokwi opcional, NFC dentro do escopo, HL7/FHIR fora e telas de gestão adiadas. A reentrega cobre o TCC revisado e o ambiente virtual por URL. A comparação dispensa vitória da v2. O artigo é trabalho posterior.

**Ordem de corte se o prazo apertar (autor):** 1º Wokwi/firmware → 2º login e perfis → 3º latência ponta a ponta ao vivo → 4º varredura T_on/T_off. Nunca cortar: fusão com redundância, máquina de estados, painel de falhas, avaliação offline v1 vs v2, NFC.

**Repositório público no GitHub (autor):** CI (GitHub Actions) roda testes e a avaliação offline a cada push. O relatório versionado permite à banca reproduzir as medições.

**Chamadas de design minhas (revisáveis):** proxy TCP para falhas de rede reais; demo compartilhada com reset; PT-BR na interface, inglês no código; fusão na borda e estado no servidor; sensor nunca libera leito sozinho; T_alta só gera alerta; hash encadeado no event store; perfis do painel; tópicos MQTT; 10 leitos na demo; ESP32-C3 (RISC-V) para o firmware.

**Deixado ao builder:** crates de terceiros (MQTT, HTTP, SQLite, embed); valores iniciais dos parâmetros; formato do arquivo de cenário; framework do front (ou nenhum); host de implantação; layout visual.
