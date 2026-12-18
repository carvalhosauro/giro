# Giro v2 — Plano 1: Núcleo (fusão + estados) e avaliação offline

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Estado da implementação em 17/12/2026.** As 12 tarefas estão implementadas no workspace. Os 76 testes passaram, assim como Clippy, formatação e compilação do núcleo para RISC-V. Duas execuções completas produziram seis arquivos idênticos byte a byte. A comparação abrange 1.350 execuções e 93.190 registros de eventos. Consulte o [relatório](../../../results/summary.md) e as [instruções de reprodução](../../../README.md). As etapas de commit permanecem em aberto.

**Goal:** Implementar a lógica de borda (`giro-core`: saúde de canal, fusão, histerese), a máquina de estados do leito (`giro-state`) e o avaliador offline (`giro-sim` + CLI `giro-eval`). Gerar com um comando a comparação simulada v1 (limiar 500) × v2 (fusão) para o TCC. O prazo de 30 dias cobre o TCC revisado e o ambiente virtual. O artigo fica para depois.

**Architecture:** Workspace Cargo. `giro-core` é `no_std` puro, tempo injetado, sem alocação — será reutilizado sem mudança pelo firmware (plano 5), pelo simulador ao vivo e pelo servidor (plano 2). `giro-state` é std, puro, sem I/O. `giro-sim` gera amostras sintéticas a partir de cenários TOML com verdade de campo e seed fixa, passa as mesmas amostras pelos dois detectores e calcula métricas.

**Tech Stack:** Rust stable 1.100, edition 2024. `giro-sim`: serde, toml, rand + rand_chacha + rand_distr, clap, csv, plotters (a partir da Task 11). Versionar `Cargo.lock` para reproduzir os experimentos.

**Spec:** `docs/superpowers/specs/2026-12-17-giro-v2-design.md` (§6 sensores, §7 fusão, §8 estados, §13 avaliação, §15 testes).

**Planos seguintes (fora deste):** 2 servidor + MQTT/TLS/ACL + event store + sim ao vivo + proxy de falhas + compose · 3 painel web (inclui vista do leito 2D) · 4 deploy + CI · 5 firmware Wokwi (extra).

## Global Constraints

- Edition 2024, `resolver = "3"`; `cargo clippy --workspace --all-targets -- -D warnings` e `cargo fmt --check` limpos ao fim de cada task.
- `giro-core`: `#![no_std]`, **zero dependências**, sem `alloc`; deve compilar para `riscv32imc-unknown-none-elf`.
- Código, identificadores e commits em inglês; textos de interface (quando houver) em PT-BR.
- Tempo sempre `Millis = u64` injetado; nenhuma crate de lógica lê relógio.
- Parâmetros padrão (spec §7, valores iniciais desta implementação): pesos A–D = 1.0, radar = 1.5; θ_on = 0.6; θ_off = 0.3; T_on = 5 000 ms; T_off = 30 000 ms; `max_dt_ms` = 1 000; ADC 12 bits (`adc_max` = 4095).
- O circuito da v1 no Cirkit Design usava **um FSR com limiar 500**, sem posição definida. Simular quatro hipóteses independentes (`v1-a` a `v1-d`), cada uma com um único canal, leitura > 500 e sem histerese. Posições e escala ADC são hipóteses do modelo.
- Medir todos os detectores sobre os mesmos quadros. Fixar cenários e parâmetros antes da avaliação. Aprovar pela correção e reprodutibilidade das medições, independentemente do vencedor.
- Avaliação: seeds `0..30`; saída byte-a-byte idêntica entre execuções; `results/` versionado no git.
- Sensor nunca libera leito sozinho. Para concluir a limpeza exigir o mesmo crachá, tempo mínimo e desocupação confirmada (spec §8).

## Review Focus

1. Timestamp que volta ou repete (reboot do nó, relógio ajustado) → integrador trata `now < last` como `dt = 0`, sem panic/underflow. Teste na Task 3.
2. Calibração inválida (`occupied <= empty`) → voto definido (0 ou 1), nunca NaN/divisão por zero. Teste na Task 2.
3. Nenhum canal saudável / soma de pesos zero → `fuse` retorna `None`; nó mantém último estado e marca `degraded`. Testes nas Tasks 2 e 5.
4. Arquivo de cenário malformado (verdade fora de ordem, primeiro `at_s ≠ 0`, `to_s < from_s`, pose desconhecida) → erro com nome do arquivo, sem panic. Teste na Task 7.
5. Evento de sensor em estado onde não "cabe" (ocupação em `Blocked`, `CleaningPending`; desocupação em `Available`) → nunca rejeitado, vira alerta ou no-op. Testes na Task 6.

---

## File Structure

```
Cargo.toml                         workspace
rustfmt.toml, clippy.toml          guardrails
crates/giro-core/src/
  lib.rs          re-exports, Millis, constantes de índice
  sample.rs       Sample, RadarReading, Health
  config.rs       NodeConfig, IntegratorConfig, HealthConfig, Calibration + Default
  vote.rs         pressure_vote, radar_vote, fuse
  integrator.rs   Integrator (histerese)
  health.rs       HealthMonitor
  node.rs         EdgeNode, NodeOutput
crates/giro-state/src/
  lib.rs          BedState, Input, Alert, Outcome, Rejected, Bed, StateConfig
crates/giro-sim/src/
  lib.rs
  scenario.rs     Scenario + loader/validação
  physics.rs      PhysicsConfig, sample_at
  faults.rs       aplicação de falhas
  detector.rs     trait Detector, V1Threshold, V2Fusion
  run.rs          generate, detect
  metrics.rs      Confusion, EventStats, RunMetrics, evaluate
  report.rs       CSV + markdown
  sweep.rs        varredura T_on/T_off
  figures.rs      CDF em SVG (Task 11) e mapa de calor opcional (Task 12)
crates/giro-sim/src/bin/giro-eval.rs   CLI
scenarios/*.toml                       biblioteca de cenários
results/                               saídas versionadas
```

---

### Task 1: Workspace, guardrails e tipos do núcleo

**Files:**
- Create: `Cargo.toml`, `rustfmt.toml`, `clippy.toml`, `.gitignore` (`/target`)
- Create: `crates/giro-core/{Cargo.toml,src/lib.rs,src/sample.rs,src/config.rs}`
- Test: `crates/giro-core/src/config.rs` (mod tests)

**Interfaces:**
- Produces:
  ```rust
  pub type Millis = u64;
  pub const CHANNELS: usize = 5;           // A, B, C, D, radar
  pub const PRESSURE: [usize; 4] = [0, 1, 2, 3];
  pub const RADAR: usize = 4;

  #[derive(Clone, Copy, Debug, PartialEq, Eq)]
  pub struct RadarReading { pub presence: bool, pub moving: bool }
  #[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
  pub struct Sample { pub pressure: [Option<u16>; 4], pub radar: Option<RadarReading> }
  #[derive(Clone, Copy, Debug, PartialEq, Eq)]
  pub enum Health { Ok, Stuck, OutOfRange, Disagree, Missing }

  pub struct Calibration { pub empty: [u16; 4], pub occupied: [u16; 4] }
  pub struct IntegratorConfig { pub theta_on: f32, pub theta_off: f32, pub t_on_ms: u64, pub t_off_ms: u64, pub max_dt_ms: u64 }
  pub struct HealthConfig { pub adc_max: u16, pub stuck_window_ms: u64, pub stuck_epsilon: u16,
                            pub disagree_ms: u64, pub vote_high: f32, pub vote_low: f32 }
  pub struct NodeConfig { pub weights: [f32; CHANNELS], pub integrator: IntegratorConfig,
                          pub health: HealthConfig, pub calibration: Calibration }
  ```
  Todos `Clone, Copy, Debug, PartialEq`; `Default` para os configs (Calibration default: empty 80, occupied 1830 por canal).

- [x] **Step 1:** Workspace com `members = ["crates/*"]`, edition 2024, `[workspace.lints.clippy] pedantic = "warn"`; `giro-core` com `#![no_std]` e `[lints] workspace = true`.
- [x] **Step 2: Write the failing test**
  ```rust
  #[test]
  fn defaults_match_spec() {
      let c = NodeConfig::default();
      assert_eq!(c.weights, [1.0, 1.0, 1.0, 1.0, 1.5]);
      assert_eq!(c.integrator.theta_on, 0.6);
      assert_eq!(c.integrator.theta_off, 0.3);
      assert_eq!(c.integrator.t_on_ms, 5_000);
      assert_eq!(c.integrator.t_off_ms, 30_000);
      assert_eq!(c.integrator.max_dt_ms, 1_000);
      assert_eq!(c.health.adc_max, 4095);
      assert_eq!((c.health.vote_high, c.health.vote_low), (0.6, 0.3));
      assert_eq!((c.health.stuck_window_ms, c.health.stuck_epsilon), (60_000, 3));
      assert_eq!(c.health.disagree_ms, 30_000);
  }
  ```
- [x] **Step 3:** `cargo test -p giro-core` → FAIL (tipos não existem).
- [x] **Step 4:** Implementar tipos e `Default`.
- [x] **Step 5:** `cargo test -p giro-core` → PASS; `rustup target add riscv32imc-unknown-none-elf && cargo build -p giro-core --target riscv32imc-unknown-none-elf` → OK; clippy + fmt limpos.
- [ ] **Step 6:** Commit `build: add cargo workspace and giro-core types`.

---

### Task 2: Votos e fusão ponderada

**Files:** Create `crates/giro-core/src/vote.rs` (tests no próprio arquivo)

**Interfaces:**
- Consumes: `RadarReading`, `CHANNELS` (Task 1)
- Produces:
  ```rust
  pub fn pressure_vote(raw: u16, empty: u16, occupied: u16) -> f32;      // [0,1]
  pub fn radar_vote(r: RadarReading) -> f32;                             // presence → 1.0, senão 0.0
  pub fn fuse(votes: &[Option<f32>; CHANNELS], weights: &[f32; CHANNELS]) -> Option<f32>;
  ```

- [x] **Step 1: Write the failing tests**
  ```rust
  #[test] fn vote_is_linear_and_clamped() {
      assert_eq!(pressure_vote(80, 80, 1830), 0.0);
      assert_eq!(pressure_vote(1830, 80, 1830), 1.0);
      assert!((pressure_vote(955, 80, 1830) - 0.5).abs() < 1e-6);
      assert_eq!(pressure_vote(4000, 80, 1830), 1.0);
      assert_eq!(pressure_vote(0, 80, 1830), 0.0);
  }
  #[test] fn invalid_calibration_is_step_not_nan() {           // Review Focus 2
      assert_eq!(pressure_vote(100, 500, 500), 0.0);
      assert_eq!(pressure_vote(600, 500, 500), 1.0);
      assert_eq!(pressure_vote(600, 900, 500), 0.0);            // occupied < empty: raw <= empty → 0
  }
  #[test] fn fuse_skips_missing_and_normalizes() {
      let w = [1.0, 1.0, 1.0, 1.0, 1.5];
      let v = [Some(1.0), None, Some(0.0), Some(1.0), Some(1.0)];
      assert!((fuse(&v, &w).unwrap() - 3.5 / 4.5).abs() < 1e-6);
  }
  #[test] fn fuse_none_when_nothing_usable() {                  // Review Focus 3
      assert_eq!(fuse(&[None; 5], &[1.0; 5]), None);
      assert_eq!(fuse(&[Some(1.0); 5], &[0.0; 5]), None);
  }
  ```
- [x] **Step 2:** `cargo test -p giro-core vote` → FAIL.
- [x] **Step 3:** Implementar. Calibração com `occupied <= empty`: voto 1.0 se `raw > empty`, senão 0.0.
- [x] **Step 4:** PASS.
- [ ] **Step 5:** Commit `feat(core): add channel votes and weighted fusion`.

---

### Task 3: Integrador de evidência com histerese

**Files:** Create `crates/giro-core/src/integrator.rs`

**Interfaces:**
- Consumes: `IntegratorConfig`, `Millis`
- Produces:
  ```rust
  pub struct Integrator { /* cfg, occupied, evidence_ms, last, last_positive, absence_since */ }
  impl Integrator {
      pub fn new(cfg: IntegratorConfig) -> Self;          // começa livre
      pub fn step(&mut self, now: Millis, score: f32) -> bool; // retorna ocupado
      pub fn interrupt(&mut self); // invalida continuidade e referência de tempo, preserva ocupação
      pub fn occupied(&self) -> bool;
      pub fn evidence_ms(&self) -> u64;
  }
  ```

Algoritmo (fixado aqui; `dt = min(now.saturating_sub(last), max_dt_ms)`, 0 no primeiro passo):
```
Livre:   score >= θ_on em ambas as extremidades do intervalo → e += dt ; score <= θ_off → e = e.saturating_sub(dt) ; entre → mantém
         e >= t_on → Ocupado, e = 0
Ocupado: score <= θ_off → iniciar absence_since se necessário, e = now - absence_since
         score > θ_off → cancelar ausência, e = 0
         e >= t_off → Livre, cancelar ausência, e = 0
```

Enquanto ocupado, cancelar a sequência antes de processar uma leitura se o relógio voltar ou o intervalo bruto exceder `max_dt_ms`. Sem score, chamar `interrupt()` para cancelar a sequência e limpar `last`. A primeira leitura válida de ausência conta zero ms. Quando livre, preservar a evidência de presença durante uma interrupção, sem acumular tempo pela lacuna.

- [x] **Step 1: Write the failing tests** (helper `fn feed(i, from, to, step, score) -> bool` retorna o último estado)
  ```rust
  // Também testar a transição após uma fase livre. A primeira leitura alta soma 0 ms.
  #[test] fn enters_exactly_at_t_on() {
      let mut i = Integrator::new(IntegratorConfig::default());
      assert!(!feed(&mut i, 0, 4_900, 100, 0.9));
      assert!(i.step(5_000, 0.9));
  }
  #[test] fn exits_only_after_continuous_t_off() {
      let mut i = occupied_integrator();                       // helper: feed 0..=5_000 @0.9
      assert!(feed(&mut i, 5_100, 25_000, 100, 0.1));          // 20 s ausente
      assert!(i.step(25_100, 0.9));                            // blip zera ausência
      assert!(feed(&mut i, 25_200, 45_000, 100, 0.1));         // mais 20 s: ainda ocupado
      assert!(!feed(&mut i, 45_100, 56_000, 100, 0.1));        // passou de 30 s contínuos
  }
  #[test] fn presence_evidence_decays() {
      let mut i = Integrator::new(IntegratorConfig::default());
      feed(&mut i, 0, 3_000, 100, 0.9);
      feed(&mut i, 3_100, 6_000, 100, 0.1);
      assert!(!feed(&mut i, 6_100, 9_000, 100, 0.9));
  }
  #[test] fn middle_zone_breaks_continuous_absence() {
      let mut i = occupied_integrator();
      assert!(feed(&mut i, 5_100, 25_000, 100, 0.1));
      assert!(i.step(25_100, 0.45));
      assert!(feed(&mut i, 25_200, 55_100, 100, 0.1));
      assert!(!i.step(55_200, 0.1));
  }
  #[test] fn large_gap_is_capped() {
      let mut i = Integrator::new(IntegratorConfig::default());
      i.step(0, 0.9);
      assert!(!i.step(60_000, 0.9));
      assert_eq!(i.evidence_ms(), 1_000);
  }
  #[test] fn time_going_backwards_is_zero_dt() {                // Review Focus 1
      let mut i = Integrator::new(IntegratorConfig::default());
      i.step(10_000, 0.9);
      i.step(5_000, 0.9);
      assert_eq!(i.evidence_ms(), 0);
  }
  ```
- [x] **Step 2:** FAIL. **Step 3:** Implementar. **Step 4:** PASS.
- [ ] **Step 5:** Commit `feat(core): add hysteresis evidence integrator`.

---

### Task 4: Monitor de saúde dos canais

**Files:** Create `crates/giro-core/src/health.rs`

**Interfaces:**
- Consumes: `Sample`, `Health`, `HealthConfig`, `PRESSURE`, `RADAR`
- Produces:
  ```rust
  pub struct HealthMonitor { /* por canal: janela stuck (start, min, max), início de discordância */ }
  impl HealthMonitor {
      pub fn new(cfg: HealthConfig) -> Self;
      pub fn update(&mut self, now: Millis, s: &Sample, votes: &[Option<f32>; CHANNELS], occupied: bool) -> [Health; CHANNELS];
  }
  ```

Regras (precedência por canal: Missing > OutOfRange > Stuck > Disagree > Ok):
- **Missing:** leitura `None`.
- **OutOfRange:** pressão `> adc_max`.
- **Stuck (pressão):** janela reinicia quando `max - min > stuck_epsilon`; Stuck se `occupied` e janela atual dura `>= stuck_window_ms`. Volta a Ok quando a leitura varia.
- **Disagree pressão i:** `vote_i >= vote_high` e todos os outros canais de pressão saudáveis `<= vote_low` e radar (se presente) sem presença, **continuamente** por `disagree_ms`. (Leitura "fantasma" com leito vazio. Pressão baixa com paciente deitado de lado é legítima — não é Disagree.)
- **Disagree radar:** sem presença enquanto ≥ 3 votos de pressão `>= vote_high`, continuamente por `disagree_ms`.
- `votes` recebidos já calculados para todos os canais com leitura (Task 2), antes da máscara de saúde.

- [x] **Step 1: Write the failing tests** — nomes e asserções:
  - `missing_and_out_of_range`: `pressure[1] = None` → `h[1] == Missing`; `pressure[2] = Some(5000)` → `h[2] == OutOfRange`; radar `None` → `h[RADAR] == Missing`.
  - `stuck_only_when_occupied_and_flat`: canal A constante 1500 por 60 000 ms com `occupied = true` → `Stuck` em t=60 000, `Ok` em t=59 900; mesmo sinal com `occupied = false` → `Ok`; variação de 10 contagens em t=61 000 → `Ok`.
  - `breathing_signal_is_not_stuck`: A = 1500 ± 40 (alterna a cada 100 ms) por 120 s ocupado → sempre `Ok`.
  - `phantom_pressure_disagrees_after_window`: B voto 0.9, demais 0.0, radar sem presença → `Ok` em 29 900 ms, `Disagree` em 30 000 ms; condição interrompida 1 amostra → contador reinicia.
  - `side_lying_is_not_disagree`: A, C votos 1.0; B, D 0.1; radar presença → todos `Ok` após 120 s.
  - `radar_disagrees_when_pressure_says_occupied`: 4 votos 1.0, radar `presence: false` por 30 000 ms → `h[RADAR] == Disagree`.
- [x] **Step 2:** FAIL. **Step 3:** Implementar. **Step 4:** PASS.
- [ ] **Step 5:** Commit `feat(core): add per-channel health monitor`.

---

### Task 5: Nó de borda (composição)

**Files:** Create `crates/giro-core/src/node.rs`

**Interfaces:**
- Consumes: Tasks 2–4
- Produces:
  ```rust
  #[derive(Clone, Copy, Debug, PartialEq)]
  pub struct NodeOutput { pub occupied: bool, pub changed: bool, pub score: Option<f32>,
                          pub evidence_ms: u64, pub health: [Health; CHANNELS], pub degraded: bool }
  pub struct EdgeNode { /* cfg, Integrator, HealthMonitor */ }
  impl EdgeNode {
      pub fn new(cfg: NodeConfig) -> Self;
      pub fn step(&mut self, now: Millis, s: &Sample) -> NodeOutput;
  }
  ```

Passo: votos brutos → `health.update(now, s, &votes, integrator.occupied())` → mascarar canais `!= Ok` → `fuse` → se `Some(score)`: `integrator.step`; se `None`: `integrator.interrupt()` e mantém ocupação. `degraded = score.is_none() || !( (radar Ok && ≥1 pressão Ok) || ≥2 pressões Ok )`. `changed` = ocupação mudou neste passo.

- [x] **Step 1: Write the failing tests:**
  - `lying_patient_detected_within_t_on`: amostras todas ~1830 + radar presença a cada 100 ms → `occupied` primeira vez em t=5 000, `changed == true` só nesse passo.
  - `single_failed_channel_does_not_change_outcome`: mesmo cenário com A `Some(0)` → idem; com A `None` → idem e `degraded == false`.
  - `all_channels_missing_holds_state_and_degrades`: ocupado, depois `Sample::default()` por 120 s → `occupied == true`, `score == None`, `degraded == true`. (Review Focus 3)
  - `missing_data_breaks_absence`: ocupado, 20 s de ausência, 120 s sem canais, mais 10 s de ausência → ainda ocupado. Só sair após 30 s contínuos a partir da primeira leitura válida após a falha. Repetir com uma lacuna sem chamadas a `step`.
  - `nurse_leaning_on_empty_bed_does_not_enter`: B = 1580 (voto ≈ 0.86), demais 80, radar presença por 120 s → nunca ocupado.
- [x] **Step 2:** FAIL. **Step 3:** Implementar. **Step 4:** PASS + build `riscv32imc-unknown-none-elf`.
- [ ] **Step 5:** Commit `feat(core): add edge node composing health, fusion and hysteresis`.

---

### Task 6: Máquina de estados do leito

**Files:** Create `crates/giro-state/{Cargo.toml,src/lib.rs}` (std, sem deps de runtime)

**Interfaces:**
- Consumes: `giro_core::Millis`
- Produces:
  ```rust
  pub type StaffId = u32;
  #[derive(Clone, Copy, Debug, PartialEq, Eq)]
  pub enum BedState { Available, Reserved, Occupied, OccupiedAbsent { since: Millis, alerted: bool },
                      CleaningPending, Cleaning { started_at: Millis, staff: StaffId }, Blocked }
  #[derive(Clone, Copy, Debug, PartialEq, Eq)]
  pub enum Observation { Unknown, Occupied, Vacant }
  #[derive(Clone, Copy, Debug, PartialEq, Eq)]
  pub enum Input { Reserve, CancelReservation, OccupancyDetected, VacancyDetected, ObservationLost, Discharge,
                   BadgeTap { staff: StaffId }, Block, Unblock, Tick }
  #[derive(Clone, Copy, Debug, PartialEq, Eq)]
  pub enum Alert { UnregisteredAdmission, PossibleUnregisteredDischarge, CleaningTooShort { duration_ms: u64 },
                   OccupancyDuringCleaning, OccupancyWhileUnavailable, BadgeMismatch,
                   CleaningBedOccupied, CleaningObservationUnknown }
  pub struct Outcome { pub from: BedState, pub to: BedState, pub alerts: Vec<Alert> }
  #[derive(Debug, PartialEq, Eq)] pub struct Rejected { pub state: BedState, pub input: Input }
  pub struct StateConfig { pub t_discharge_alert_ms: u64, pub t_min_cleaning_ms: u64 }
  // Default: t_discharge_alert_ms = 7_200_000 (2 h, spec); t_min_cleaning_ms = 1_200_000 (20 min, chamada do plano)
  pub struct Bed { pub state: BedState, pub observation: Observation, cfg: StateConfig }
  impl Bed { pub fn new(cfg: StateConfig) -> Self; // começa Available
             pub fn apply(&mut self, now: Millis, input: Input) -> Result<Outcome, Rejected>; }
  ```

Tabela = spec §8, mais estas regras fixadas:
- `observation` começa em `Unknown`. Atualizar em todos os estados com `OccupancyDetected` → `Occupied`, `VacancyDetected` → `Vacant`, `ObservationLost` → `Unknown`. Comandos humanos preservam a observação. Essas entradas e `Tick` nunca retornam `Rejected`.
- Contrato com o Plano 2: emitir `ObservationLost` quando os dados estiverem atrasados ou sem score. Após reconexão, recuperar a observação pela telemetria atual mesmo sem mudança de ocupação. Processar eventos do nó em ordem, deduplicar por sequência e impedir que um crachá antigo encerre uma limpeza após uma nova confirmação de desocupação.
- `OccupancyDetected` em `CleaningPending`/`Blocked` → fica + `OccupancyWhileUnavailable`; em `Cleaning` → fica + `OccupancyDuringCleaning`.
- `Tick` em `OccupiedAbsent` com `now.saturating_sub(since) >= t_discharge_alert_ms` e `!alerted` → `PossibleUnregisteredDischarge` uma única vez (`alerted = true`).
- `BadgeTap` em `CleaningPending` inicia a limpeza. Em `Cleaning`, verificar nesta ordem: outro funcionário → `BadgeMismatch`, duração abaixo de `t_min_cleaning_ms` → `CleaningTooShort`, ocupado → `CleaningBedOccupied`, observação desconhecida → `CleaningObservationUnknown`. Calcular duração com `saturating_sub`. Cada recusa mantém início e responsável. Só um novo toque válido com `Vacant` leva a `Available`. Fora desses dois estados, rejeitar o crachá.
- `Block` durante limpeza → `Blocked` com registro de interrupção derivado de `Outcome.from` e `Outcome.to`. `Unblock` → `CleaningPending`, exigindo novo início.
- Comandos humanos inválidos (ex.: `Discharge` em `Available`, `Unblock` fora de `Blocked`) → `Rejected`.

- [x] **Step 1: Write the failing tests** — um teste por linha da tabela §8, incluindo observação desconhecida, crachá divergente e limpeza interrompida. Asserções-chave:
  ```rust
  #[test] fn unregistered_admission_alerts() {
      let mut b = Bed::new(StateConfig::default());
      let o = b.apply(0, Input::OccupancyDetected).unwrap();
      assert_eq!(o.to, BedState::Occupied);
      assert_eq!(o.alerts, vec![Alert::UnregisteredAdmission]);
  }
  #[test] fn cleaning_below_minimum_stays_and_alerts() {
      let mut b = bed_in(BedState::Cleaning { started_at: 0, staff: 7 });
      b.apply(0, Input::VacancyDetected).unwrap();
      let o = b.apply(600_000, Input::BadgeTap { staff: 7 }).unwrap();
      assert_eq!(o.to, BedState::Cleaning { started_at: 0, staff: 7 });
      assert_eq!(o.alerts, vec![Alert::CleaningTooShort { duration_ms: 600_000 }]);
      assert_eq!(b.apply(1_200_000, Input::BadgeTap { staff: 7 }).unwrap().to, BedState::Available);
  }
  #[test] fn cleaning_requires_new_tap_after_vacancy() {
      let mut b = Bed::new(StateConfig::default());
      let tap = Input::BadgeTap { staff: 7 };
      b.apply(0, Input::OccupancyDetected).unwrap();
      b.apply(100, Input::Discharge).unwrap();
      let cleaning = b.apply(200, tap).unwrap().to;
      let refused = b.apply(1_200_200, tap).unwrap();
      assert_eq!(refused.to, cleaning);
      assert_eq!(refused.alerts, vec![Alert::CleaningBedOccupied]);
      assert_eq!(b.apply(1_200_300, Input::VacancyDetected).unwrap().to, cleaning);
      b.apply(1_200_400, Input::ObservationLost).unwrap();
      let stale = b.apply(1_200_500, tap).unwrap();
      assert_eq!(stale.to, cleaning);
      assert_eq!(stale.alerts, vec![Alert::CleaningObservationUnknown]);
      assert_eq!(b.apply(1_200_600, Input::VacancyDetected).unwrap().to, cleaning);
      assert_eq!(b.apply(1_200_700, tap).unwrap().to, BedState::Available);
  }
  #[test] fn occupancy_during_cleaning_prevents_release() {
      let mut b = bed_in(BedState::Cleaning { started_at: 0, staff: 7 });
      b.apply(0, Input::VacancyDetected).unwrap();
      let occupied = b.apply(600_000, Input::OccupancyDetected).unwrap();
      assert_eq!(occupied.alerts, vec![Alert::OccupancyDuringCleaning]);
      let refused = b.apply(1_200_000, Input::BadgeTap { staff: 7 }).unwrap();
      assert_eq!(refused.to, BedState::Cleaning { started_at: 0, staff: 7 });
      assert_eq!(refused.alerts, vec![Alert::CleaningBedOccupied]);
  }
  #[test] fn discharge_alert_fires_once() { /* Tick em 7_199_999 → sem alerta; 7_200_000 → 1 alerta; 7_300_000 → sem alerta */ }
  #[test] fn sensor_inputs_are_never_rejected() {                // Review Focus 5
      for s in all_states() { for i in [Input::OccupancyDetected, Input::VacancyDetected, Input::ObservationLost, Input::Tick] {
          assert!(bed_in(s).apply(10_000_000, i).is_ok(), "{s:?} {i:?}");
      } }
  }
  ```
- [x] **Step 2:** FAIL. **Step 3:** Implementar com `match (self.state, input)` exaustivo (sem `_ =>` curinga). **Step 4:** PASS.
- [ ] **Step 5:** Commit `feat(state): add bed state machine`.

---

### Task 7: Cenários (formato, validação, biblioteca)

**Files:**
- Create: `crates/giro-sim/{Cargo.toml,src/lib.rs,src/scenario.rs}`
- Create: `scenarios/01-admissao-alta.toml` … `scenarios/09-turno-12h.toml`
- Test: `crates/giro-sim/src/scenario.rs` (mod tests) + `crates/giro-sim/tests/scenarios_load.rs`

**Interfaces:**
- Produces:
  ```rust
  #[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)] #[serde(rename_all = "snake_case")]
  pub enum Pose { Empty, LyingCenter, LyingLeft, LyingRight, SittingEdge, Repositioning }
  #[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)] #[serde(rename_all = "snake_case")]
  pub enum Target { A, B, C, D, Radar }
  #[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)] #[serde(rename_all = "snake_case")]
  pub enum FaultKind { Stuck, Zero, Noise, OutOfRange, Missing }
  pub struct PoseAt { pub at_s: f32, pub pose: Pose }
  pub struct FaultSpan { pub from_s: f32, pub to_s: Option<f32>, pub target: Target, pub kind: FaultKind }
  pub struct Span { pub from_s: f32, pub to_s: f32 }
  pub struct Scenario { pub name: String, pub duration_s: u32, #[serde(default = "ten")] pub sample_hz: u32,
                        pub truth: Vec<PoseAt>, #[serde(default)] pub faults: Vec<FaultSpan>,
                        #[serde(default)] pub nurse: Vec<Span> }
  impl Scenario { pub fn pose_at(&self, t_s: f32) -> Pose; pub fn nurse_at(&self, t_s: f32) -> bool; }
  pub fn load(path: &Path) -> Result<Scenario, ScenarioError>;
  pub fn load_dir(dir: &Path) -> Result<Vec<Scenario>, ScenarioError>; // ordenado por nome de arquivo
  // ScenarioError: Display inclui o caminho do arquivo e o motivo
  ```

Biblioteca (cada arquivo: propósito → linha do tempo resumida; durações em s):
| Arquivo | Propósito |
|---|---|
| 01-admissao-alta | vazio 60 → deitado centro 1200 → vazio 300 |
| 02-reposicionamento | deitado 120 → reposicionando 60 → deitado 120, 4 ciclos |
| 03-sentar-borda | deitado 300 → sentado na borda 180 → deitado 300 |
| 04-enfermeiro-apoiado | vazio com `nurse` 3× 60 s; depois deitado com `nurse` 2× 60 s |
| 05-banheiro | deitado 600 → vazio 300 → deitado 600 |
| 06-decubito-lateral | deitado à direita 1800 (comparar posições com cargas diferentes) |
| 07-falha-canal | deitado 1800; A `stuck` em 300–900; B `zero` em 900–1500; C `noise` 1200–1500 |
| 08-falha-radar | 01 com radar `missing` o tempo todo e depois `stuck` |
| 09-turno-12h | 43 200 s misturando tudo acima |

- [x] **Step 1: Write the failing tests:**
  - `pose_lookup_uses_last_entry_at_or_before`: truth `[0 Empty, 60 LyingCenter]` → `pose_at(59.9) == Empty`, `pose_at(60.0) == LyingCenter`.
  - `invalid_scenarios_are_errors_with_path` (Review Focus 4): para cada um — truth fora de ordem, primeiro `at_s != 0`, `to_s < from_s`, pose `"flying"` — `load` retorna `Err` e `err.to_string()` contém o nome do arquivo temporário.
  - `tests/scenarios_load.rs::library_loads`: `load_dir("../../scenarios")` → 9 cenários, nomes únicos.
- [x] **Step 2:** FAIL. **Step 3:** Implementar + escrever os 9 TOML. **Step 4:** PASS.
- [ ] **Step 5:** Commit `feat(sim): add scenario format and scenario library`.

---

### Task 8: Modelo físico e falhas (com seed)

**Files:** Create `crates/giro-sim/src/physics.rs`, `crates/giro-sim/src/faults.rs`

**Interfaces:**
- Consumes: `Pose`, `FaultSpan`, `giro_core::{Sample, RadarReading, Calibration}`
- Produces:
  ```rust
  pub struct PhysicsConfig { pub empty_adc: u16, pub body_adc_total: f32, pub noise_sigma: f32,
      pub breathing_amp: f32, pub breathing_hz: f32, pub radar_miss_prob: f32,
      pub nurse_adc: u16, pub repositioning_period_s: f32 }
  // Default: 80, 7000.0, 15.0, 40.0, 0.25, 0.02, 1500, 2.0
  impl PhysicsConfig { pub fn calibration(&self) -> Calibration; } // empty = empty_adc; occupied = empty_adc + 0.25*body_adc_total
  pub fn sample_at(t_s: f32, pose: Pose, nurse: bool, cfg: &PhysicsConfig, rng: &mut ChaCha8Rng) -> Sample;
  pub struct FaultState { /* valores congelados por alvo */ }
  impl FaultState { pub fn new() -> Self;
      pub fn apply(&mut self, t_s: f32, active: &[FaultSpan], s: Sample, rng: &mut ChaCha8Rng) -> Sample; }
  ```

Valores fixados (frações de carga `[A cabeça-E, B cabeça-D, C pés-E, D pés-D]`):
- `LyingCenter [0.30,0.30,0.20,0.20]` · `LyingLeft [0.50,0.05,0.40,0.05]` · `LyingRight [0.05,0.50,0.05,0.40]` · `SittingEdge [0.05,0.40,0.05,0.50]` · `Empty [0;4]`. Em `LyingRight`, o modelo prevê ~430 no canal A e ~3580 no B antes do ruído e da respiração. Documentar essas frações como hipóteses da simulação.
- `Repositioning`: alterna Left → Right → SittingEdge a cada `repositioning_period_s`; nos primeiros 0,5 s de cada período a carga total cai a 40%.
- Leitura = `empty_adc + fração·body_adc_total + respiração (se ocupado) + N(0, noise_sigma)` + `nurse_adc` em B se `nurse`; clamp `0..=4095`.
- Radar: `presence = (ocupado && !miss) || nurse`; `moving = Repositioning || nurse`.
- Falhas: `Stuck` congela o valor no início da falha; `Zero` → 0 (radar: sem presença); `Noise` → `+N(0, 600)` (radar: presença aleatória 50%); `OutOfRange` → 65 535; `Missing` → `None`.

- [x] **Step 1: Write the failing tests:**
  - `same_seed_same_samples`: duas RNG `seed_from_u64(42)` → 1 000 amostras iguais.
  - `lying_right_starves_channel_a`: média de A em `LyingRight` (sem ruído: `noise_sigma = 0`, `breathing_amp = 0`) == `80 + 350`.
  - `empty_bed_reads_near_empty_adc`: média 1 000 amostras `Empty` ∈ `[70, 90]`.
  - `stuck_freezes_first_value`: falha Stuck em A de 10 s a 20 s → todas leituras de A nesse intervalo iguais à de t=10 s.
  - `missing_radar_is_none`.
- [x] **Step 2:** FAIL. **Step 3:** Implementar (`rand_distr::Normal`). **Step 4:** PASS.
- [ ] **Step 5:** Commit `feat(sim): add seeded sensor physics and fault injection`.

---

### Task 9: Detectores e execução

**Files:** Create `crates/giro-sim/src/detector.rs`, `crates/giro-sim/src/run.rs`

**Interfaces:**
- Consumes: `EdgeNode`, `NodeConfig`, `Scenario`, `sample_at`, `FaultState`
- Produces:
  ```rust
  pub trait Detector { fn name(&self) -> &'static str; fn step(&mut self, now: Millis, s: &Sample) -> bool; }
  pub enum V1Threshold { A, B, C, D }             // "v1-a" … "v1-d": só pressure[i] > 500 (None → false)
  pub struct V2Fusion(pub EdgeNode);              // "v2"
  pub struct Frame { pub t_ms: Millis, pub truth: bool, pub sample: Sample }
  pub fn generate(sc: &Scenario, seed: u64, phys: &PhysicsConfig) -> Vec<Frame>; // passo = 1000/sample_hz ms
  pub fn detect(frames: &[Frame], d: &mut dyn Detector) -> Vec<bool>;
  ```
  `truth = pose != Empty`. RNG: `ChaCha8Rng::seed_from_u64(seed)`. Gerar os quadros uma vez por (cenário, seed). Executar `v1-a`, `v1-b`, `v1-c`, `v1-d` e `v2` nessa ordem com estado inicial novo. A v2 roda uma única vez por conjunto de quadros.

- [x] **Step 1: Write the failing tests** (em `tests/detectors.rs`, carregando `scenarios/`):
  - `v1_uses_only_selected_channel`: pressões [500, 501, ausente, 0] → [livre, ocupado, livre, livre]. Variar os demais canais e o radar sem mudar a decisão do canal escolhido.
  - `v2_matches_edge_node`: cenário 07, seed 0 → decisões iguais às de um `EdgeNode` novo alimentado com os mesmos quadros. Medir e publicar eventuais saídas falsas.
  - `generate_is_deterministic`: `generate(06, 3)` duas vezes → iguais.
- [x] **Step 2:** FAIL. **Step 3:** Implementar. **Step 4:** PASS. Corrigir divergências de implementação. Não alterar a física, os casos ou os limiares para favorecer um detector. Identificar análises de sensibilidade separadamente.
- [ ] **Step 5:** Commit `feat(sim): add v1 baseline and v2 fusion detectors`.

---

### Task 10: Métricas

**Files:** Create `crates/giro-sim/src/metrics.rs`

**Interfaces:**
- Produces:
  ```rust
  #[derive(Default, Clone, Copy, Debug, PartialEq, Eq)] pub struct Confusion { pub tp: u64, pub fp: u64, pub tn: u64, pub fn_: u64 }
  impl Confusion { pub fn accuracy(&self) -> f64; pub fn precision(&self) -> f64; pub fn recall(&self) -> f64; pub fn f1(&self) -> f64; } // 0/0 → 0.0
  #[derive(Clone, Copy, Debug, PartialEq, Eq)]
  pub enum Event {
      Matched { truth_ms: u64, detected_ms: u64 },
      Missed { truth_ms: u64 },
      False { detected_ms: u64 },
  }
  #[derive(Default, Clone, Debug, PartialEq)] pub struct EventStats { pub events: Vec<Event> }
  // Derivar matched(), missed(), false_count() e latencies_ms() dos mesmos eventos.
  #[derive(Clone, Debug, PartialEq)] pub struct RunMetrics { pub confusion: Confusion, pub entries: EventStats, pub exits: EventStats }
  pub const MATCH_WINDOW_MS: u64 = 60_000;
  pub fn evaluate(frames: &[Frame], detected: &[bool]) -> RunMetrics;
  pub fn percentile(sorted: &[u64], p: f64) -> Option<u64>; // nearest-rank
  ```

Para cada transição de verdade em `t`, associar a primeira detecção do mesmo tipo em até 60 000 ms (limite inclusivo), estritamente antes da próxima mudança de verdade. Cada detecção pode ser usada uma única vez. Registrar `Matched` com ambos os tempos, `Missed` para transição sem par e `False` para detecção sem par. Latência = `detected_ms - truth_ms` somente em `Matched`.

- [x] **Step 1: Write the failing tests** com vetores escritos à mão (10 Hz):
  - `perfect_detector`: detected == truth → `fp = fn_ = 0`, latências todas 0, `false_count() == 0`.
  - `delayed_entry_latency`: verdade entra em 1 000 ms, detector em 6 000 ms → `entries.latencies_ms() == [5_000]`, confusão com 50 `fn_`.
  - `flapping_counts_false_transitions`: verdade ocupada em todos os quadros; detector `[occ, free, occ, free, occ, free, occ]` (blocos de 10 quadros) → `entries.matched() == 1`, `exits.false_count() == 3`, `entries.false_count() == 3`.
  - `matches_only_current_episode`: entradas reais em 0 e 20 s, saída em 10 s, única detecção em 25 s → primeira entrada e saída perdidas, segunda entrada detectada com 5 s de latência.
  - `match_window_boundary`: em dois casos independentes sem outra mudança real, atraso de 60 000 ms gera um par, 60 100 ms gera uma perda e uma detecção falsa.
  - Convenção: antes do quadro 0, verdade e detector valem "livre"; ocupado no quadro 0 conta como entrada em `t = frames[0].t_ms`.
  - `percentile_nearest_rank`: `[10,20,30,40]` → p50 = 20, p95 = 40; vazio → `None`.
- [x] **Step 2:** FAIL. **Step 3:** Implementar. **Step 4:** PASS.
- [ ] **Step 5:** Commit `feat(sim): add confusion and event latency metrics`.

---

### Task 11: CLI `giro-eval run`, eventos individuais, CDF e relatório versionado

**Files:** Create `crates/giro-sim/src/report.rs`, `crates/giro-sim/src/figures.rs`, `crates/giro-sim/src/bin/giro-eval.rs`, `results/` (gerado), `crates/giro-sim/tests/determinism.rs`

**Interfaces:**
- Consumes: Tasks 7–10
- Produces:
  ```
  giro-eval run [--scenarios scenarios] [--seeds 30] [--out results]
  ```
  - `results/runs.csv`: uma linha por `(scenario, seed, detector)`: `scenario,seed,detector,tp,fp,tn,fn,accuracy,f1,entries_matched,entries_missed,entries_false,exits_matched,exits_missed,exits_false,entry_p50_ms,entry_p95_ms,exit_p50_ms,exit_p95_ms`
  - `results/events.csv`: uma linha por evento da Task 10. Colunas `scenario,seed,detector,direction,status,truth_ms,detected_ms,latency_ms`. Usar `entry|exit` e `matched|missed|false`. Em `missed`, deixar detecção e latência vazias. Em `false`, deixar verdade e latência vazias. Preservar latência zero de pares simultâneos. Ordenar por cenário, seed, detector, tempo de referência (verdade ou, se ausente, detecção), direção e status.
  - `results/fig-latency.svg`: gerar de `events.csv` uma CDF empírica em degraus por detector, com painéis separados para entrada e saída. Para cada tempo `x`, usar `número de latências ≤ x / número de pares`, reunindo todas as seeds e cenários por curva. Exibir tamanho da amostra, perdas e detecções falsas. Se não houver pares, indicar “sem pares” e omitir a curva.
  - `results/summary.md`: tabela por cenário × detector e total por detector. Somar as matrizes de confusão antes de calcular acurácia e F1. Mostrar pares, perdas, falsas e p50/p95 por direção. Calcular percentis sobre as latências individuais agrupadas, deixando ausentes os percentis sem pares. Identificar as quatro posições hipotéticas, a escala simulada, os parâmetros usados, as seeds, o comando de reprodução e o link para a CDF. Formatar floats com 4 casas.
  ```rust
  pub fn write_runs_csv(rows: &[RunRow], w: impl Write) -> io::Result<()>;
  pub fn write_events_csv(rows: &[RunRow], w: impl Write) -> io::Result<()>;
  pub fn write_summary_md(rows: &[RunRow], params: &NodeConfig, command: &str, w: impl Write) -> io::Result<()>;
  pub struct RunRow { pub scenario: String, pub seed: u64, pub detector: &'static str, pub metrics: RunMetrics }
  ```

- [x] **Step 1: Write the failing tests**
  - `tests/determinism.rs::two_runs_are_byte_identical`: executar `run` com 3 seeds em duas pastas temporárias. Os dois CSVs, o Markdown e o SVG devem ser idênticos byte a byte.
  - `events_reconcile_with_runs`: reagrupar `events.csv` por execução e direção e reproduzir contagens e percentis de `runs.csv`. Testar também uma execução sem eventos.
  - `cdf_uses_individual_matches`: latências [0, 100, 100, 300] ms, uma perda e uma falsa → F(0) = 0,25, F(100) = 0,75 e F(300) = 1. Sem pares → sem curva.
- [x] **Step 2:** FAIL. **Step 3:** Implementar (clap derive, plotters SVG). **Step 4:** PASS.
- [x] **Step 5:** `cargo run --release -p giro-sim --bin giro-eval -- run` → conferir 9 × 30 × 5 = 1 350 linhas de dados únicas em `runs.csv`, reconciliação com `events.csv` e reprodução dos arquivos. Publicar também empates e cenários em que a v1 se sair melhor.
- [ ] **Step 6:** Commit `feat(sim): add giro-eval run with versioned report` (inclui `results/`).

---

### Task 12: Varredura T_on/T_off e mapa de calor *(corte nº 4 — último a cair)*

**Files:** Create `crates/giro-sim/src/sweep.rs`; modificar `figures.rs`, `report.rs`, `giro-eval.rs`

**Interfaces:**
- Produces:
  ```
  giro-eval run [--t-on 1000,3000,5000,10000] [--t-off 10000,20000,30000,60000] [--skip-sweep]
  ```
  - `results/sweep.csv`: `t_on_ms,t_off_ms,accuracy,f1,false_transitions,entry_p50_ms,exit_p50_ms` (v2, todos os cenários).
  - `results/fig-sweep.svg`: heatmap acurácia × (T_on, T_off).
  - Manter as opções e saídas da Task 11. A varredura usa os mesmos cenários e seeds. Com `--skip-sweep`, gerar somente as saídas da Task 11 em pasta limpa.
  ```rust
  pub fn sweep(scenarios: &[Scenario], seeds: u64, t_on: &[u64], t_off: &[u64]) -> Vec<SweepRow>;
  ```
- [x] **Step 1: Write the failing test** `sweep_matches_standalone_runs`: grade 2×2 com 1 seed → 4 combinações únicas. Conferir cada linha contra execução isolada da v2 com os mesmos parâmetros.
- [x] **Step 2:** FAIL. **Step 3:** Implementar. **Step 4:** PASS.
- [x] **Step 5:** Rodar `run`, adicionar seção "Sensibilidade" no `summary.md` com link para o mapa de calor e incluir os novos arquivos no teste de determinismo. Confirmar que a CDF e os CSVs principais são idênticos com e sem varredura.
- [ ] **Step 6:** Commit `feat(sim): add t_on/t_off sweep and figures`.

---

## Fim do plano 1 — verificação

- `cargo test --workspace` verde; clippy/fmt limpos; `giro-core` compila para `riscv32imc-unknown-none-elf`.
- `cargo run --release -p giro-sim --bin giro-eval -- run` regera `results/` sem diff no git.
- `results/summary.md` e CDF prontos para o TCC, com limites da simulação e desempenho por posição hipotética. Nenhum teste exige superioridade da v2.
