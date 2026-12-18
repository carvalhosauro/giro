# Giro v2 — Plano 3 · Painel web

O painel permite demonstrar a diferença entre a posição do paciente virtual, a decisão local de ocupação e o estado administrativo de cada leito. Os sensores são sintéticos. A transmissão, o armazenamento e o controle das conexões usam a infraestrutura do [Plano 2](2026-12-17-giro-v2-plan-2-server-live.md).

## Acesso

Siga a [inicialização local](../../../README.md#executar-a-demonstração-local) e abra [Giro](http://127.0.0.1:18080/). Em uma instalação do Plano 2, execute novamente `./scripts/bootstrap.sh` e `docker compose up -d --build` para gerar as senhas e incorporar o painel. As credenciais existentes são preservadas.

| Perfil | Chave em `.giro/demo.env` | Permissões |
|---|---|---|
| Demonstração | `GIRO_PASSWORD_DEMO` | Operação completa, posição virtual, NFC, falhas, cenários, reinício do servidor e restauração da demonstração. |
| Enfermagem | `GIRO_PASSWORD_ENFERMAGEM` | Consulta, reserva, cancelamento, alta, bloqueio, desbloqueio e leitura do crachá. |
| Gestão | `GIRO_PASSWORD_GESTAO` | Consulta do mapa, detalhes, higienizações e avaliação. |

Os perfis representam funções fictícias. Cada sessão recebe um identificador aleatório visível no menu de perfil e nos registros de ações. Pessoas com a mesma senha têm sessões distintas. O painel é compartilhado e uma alteração afeta todos os participantes.

## Ensaio para a banca

1. **Mapa de leitos.** Entre com o perfil Demonstração. Confira os dez leitos e a hora da última leitura. Filtre por estado ou por atenção. Um leito que perde a rede mantém o estado administrativo e sinaliza dados atrasados.
2. **Redundância.** Em Simular cenário, escolha uma admissão sem falha. Repita em outro leito com a opção sem o sensor A. O cenário reserva o leito, aplica a falha quando escolhida e deita o paciente. Os dois leitos permanecem ocupados após a demonstração. Selecione o ponto A no desenho para restaurar o canal.
3. **Vista do leito.** Passe o ponteiro, use Tab ou toque nos elementos do desenho. Compare a posição, o score, os cinco canais e o estado. Teste sentar na borda, reposicionar e simular apoio da enfermagem. Uma postura pode mudar antes de a borda atingir a janela de 5 s de entrada ou 30 s de saída.
4. **Queda de rede.** Reserve um leito vazio e corte a conexão pelo ícone no desenho. Deite o paciente e aguarde a fila de eventos crescer. Restaure a rede e acompanhe a atualização do servidor. Em Falhas, teste Replay após a confirmação de um evento. A duplicata fica no histórico.
5. **Segurança.** Em Falhas, Forjar solicita uma publicação de teste no tópico de outro leito. O painel registra a tentativa. O comando `./scripts/check-mqtt.sh` verifica a recusa pelo Mosquitto em ambiente isolado. A opção Internet simula apenas o indicador externo. Os controles do broker, servidor e leitos interrompem conexões TCP reais.
6. **Higienização.** Registre a alta de um leito ocupado e aproxime um crachá fictício. Repita o toque e confira o motivo de recusa. Retire o paciente em Paciente → Fora do leito. Aguarde a confirmação de ausência e o tempo mínimo de 20 minutos. O mesmo responsável deve tocar de novo para concluir. A tela Higienização mostra os últimos mil registros da demonstração atual e permite filtrar por leito e pseudônimo.
7. **Recuperação.** Reiniciar servidor encerra as sessões. Aguarde o retorno do processo pelo Compose e entre novamente. Verifique a recuperação do estado e do histórico. Restaurar demonstração afeta os dez leitos, limpa as filas pendentes, remove falhas e preserva a auditoria.
8. **Avaliação.** Escolha um cenário e um detector para consultar a matriz de confusão e as distribuições acumuladas de entrada e saída. As quatro posições da v1 são hipóteses. O botão de simulação executa uma das duas admissões ao vivo disponíveis e mantém os resultados offline intactos.

## Interpretação

- O SVG recebe a posição e o apoio da equipe de `GET /api/demo` apenas no perfil de demonstração. A comunicação, as pressões, o radar e o LED vêm dos dados recebidos pelo servidor. O controle de falhas distingue a solicitação feita no simulador da falha já identificada pela borda.
- O WebSocket fornece a lista de leitos a cada segundo. Um evento de ocupação pode chegar antes da amostra seguinte. Compare os horários das camadas. A posição do paciente e a observação confirmada podem divergir durante o acúmulo de evidência ou uma queda de rede.
- Para uma entrada ou saída iniciada na aba, o painel mede até a primeira atualização WebSocket que confirma a mudança com sequência nova. Usa o instante de mudança informado pelo simulador quando compatível com o relógio do navegador. Se os relógios divergirem, exibe o intervalo monotônico desde o comando. A leitura inclui espera de rede e atualização do painel. A medição fica na aba e é independente da CDF offline.
- A página de avaliação usa os CSVs versionados em [results](../../../results). Após regenerá-los, reconstrua o painel. As métricas descrevem a simulação e independem de qual detector obteve maior acurácia.

## Implementação e verificação

O [cliente TypeScript](../../../web/src/app.ts) é empacotado com Bun e incorporado ao [servidor Rust](../../../crates/giro-server/src/web.rs). Os gráficos, as ilustrações e as fontes são locais. O Compose realiza o build completo. Para testar o frontend isoladamente com Bun instalado, execute na raiz do projeto

```sh
(cd web && bun run build && bun test ./tests)
cargo test --locked --workspace --all-features
cargo clippy --locked --workspace --all-features --all-targets -- -D warnings
```

O servidor compilado sem `web/dist` mantém a API e informa como construir a interface. Com o Compose ativo, valide os perfis e o broker.

```sh
python3 scripts/check-roles.py
./scripts/check-mqtt.sh
```

O [teste de perfis](../../../scripts/check-roles.py) verifica cookies, origem, permissões, rotação e saída. O [teste integrado da infraestrutura](2026-12-17-giro-v2-plan-2-server-live.md#verificação-reproduzível) usa um mínimo de limpeza reduzido e reinicializa todos os leitos.

### Sessões

`POST /api/login` recebe `role` e `password`. A sessão usa cookie HttpOnly, SameSite estrito e validade de oito horas. `GET /api/session` retorna perfil, identificador público e tempo mínimo de limpeza. `POST /api/logout` invalida a sessão. Escritas e abertura de WebSocket pelo navegador exigem origem correspondente ao host. O token de automação permanece fora do navegador. O reinício do processo fica habilitado no Compose por `GIRO_ALLOW_RESTART=1`.

A configuração atual publica somente a porta local. Na etapa de implantação, o proxy HTTPS deverá preservar Host, encaminhar WebSocket e considerar que o limite de tentativas de login usa o IP da conexão direta. A publicação externa e a CI pertencem ao Plano 4.
