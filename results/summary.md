# Giro · Avaliação offline de ocupação

Cada detector recebe as mesmas amostras simuladas. O circuito v1 do Cirkit Design não definiu a posição do único FSR. As quatro hipóteses usam leitura acima de 500 na escala simulada de 0 a 4095. A e B ficam na cabeceira, à esquerda e à direita. C e D ficam nos pés, na mesma ordem. A v2 combina os quatro canais e o radar. As medições descrevem o modelo simulado, sem validação em colchão real.

## Resultados

Cada direção mostra **pares / perdas / falsas** e **p50 / p95** em milissegundos. O traço indica ausência de pares. Os percentis usam todas as latências pareadas em cada grupo. A acurácia e o F1 usam a soma das matrizes de confusão, com maior peso para cenários com mais amostras.

| Cenário | Detector | Acurácia | F1 | Entradas | p50 / p95 (ms) | Saídas | p50 / p95 (ms) |
|---|---|---:|---:|---:|---:|---:|---:|
| 01-admissao-alta | v1-a | 1.0000 | 1.0000 | 30 / 0 / 0 | 0 / 0 | 30 / 0 / 0 | 0 / 0 |
| 01-admissao-alta | v1-b | 1.0000 | 1.0000 | 30 / 0 / 0 | 0 / 0 | 30 / 0 / 0 | 0 / 0 |
| 01-admissao-alta | v1-c | 1.0000 | 1.0000 | 30 / 0 / 0 | 0 / 0 | 30 / 0 / 0 | 0 / 0 |
| 01-admissao-alta | v1-d | 1.0000 | 1.0000 | 30 / 0 / 0 | 0 / 0 | 30 / 0 / 0 | 0 / 0 |
| 01-admissao-alta | v2 | 0.9776 | 0.9856 | 30 / 0 / 0 | 5000 / 5000 | 30 / 0 / 0 | 30000 / 30000 |
| 02-reposicionamento | v1-a | 0.8670 | 0.9288 | 30 / 0 / 1336 | 0 / 0 | 0 / 0 / 1336 | — |
| 02-reposicionamento | v1-b | 0.9336 | 0.9656 | 30 / 0 / 1280 | 0 / 0 | 0 / 0 / 1280 | — |
| 02-reposicionamento | v1-c | 0.8671 | 0.9288 | 30 / 0 / 1360 | 0 / 0 | 0 / 0 / 1360 | — |
| 02-reposicionamento | v1-d | 0.9335 | 0.9656 | 30 / 0 / 1272 | 0 / 0 | 0 / 0 / 1272 | — |
| 02-reposicionamento | v2 | 0.9958 | 0.9979 | 30 / 0 / 0 | 5000 / 5000 | 0 / 0 / 0 | — |
| 03-sentar-borda | v1-a | 0.7699 | 0.8700 | 30 / 0 / 183 | 0 / 0 | 0 / 0 / 183 | — |
| 03-sentar-borda | v1-b | 1.0000 | 1.0000 | 30 / 0 / 0 | 0 / 0 | 0 / 0 / 0 | — |
| 03-sentar-borda | v1-c | 0.7700 | 0.8701 | 30 / 0 / 207 | 0 / 0 | 0 / 0 / 207 | — |
| 03-sentar-borda | v1-d | 1.0000 | 1.0000 | 30 / 0 / 0 | 0 / 0 | 0 / 0 / 0 | — |
| 03-sentar-borda | v2 | 0.9936 | 0.9968 | 30 / 0 / 0 | 5000 / 5000 | 0 / 0 / 0 | — |
| 04-enfermeiro-apoiado | v1-a | 1.0000 | 1.0000 | 30 / 0 / 0 | 0 / 0 | 0 / 0 / 0 | — |
| 04-enfermeiro-apoiado | v1-b | 0.7500 | 0.7692 | 30 / 0 / 90 | 0 / 0 | 0 / 0 / 90 | — |
| 04-enfermeiro-apoiado | v1-c | 1.0000 | 1.0000 | 30 / 0 / 0 | 0 / 0 | 0 / 0 / 0 | — |
| 04-enfermeiro-apoiado | v1-d | 1.0000 | 1.0000 | 30 / 0 / 0 | 0 / 0 | 0 / 0 / 0 | — |
| 04-enfermeiro-apoiado | v2 | 0.9931 | 0.9916 | 30 / 0 / 0 | 5000 / 5000 | 0 / 0 / 0 | — |
| 05-banheiro | v1-a | 1.0000 | 1.0000 | 60 / 0 / 0 | 0 / 0 | 30 / 0 / 0 | 0 / 0 |
| 05-banheiro | v1-b | 1.0000 | 1.0000 | 60 / 0 / 0 | 0 / 0 | 30 / 0 / 0 | 0 / 0 |
| 05-banheiro | v1-c | 1.0000 | 1.0000 | 60 / 0 / 0 | 0 / 0 | 30 / 0 / 0 | 0 / 0 |
| 05-banheiro | v1-d | 1.0000 | 1.0000 | 60 / 0 / 0 | 0 / 0 | 30 / 0 / 0 | 0 / 0 |
| 05-banheiro | v2 | 0.9733 | 0.9835 | 60 / 0 / 0 | 5000 / 5000 | 30 / 0 / 0 | 30000 / 30000 |
| 06-decubito-lateral | v1-a | 0.0032 | 0.0064 | 24 / 6 / 1671 | 16900 / 48700 | 0 / 0 / 1695 | — |
| 06-decubito-lateral | v1-b | 1.0000 | 1.0000 | 30 / 0 / 0 | 0 / 0 | 0 / 0 / 0 | — |
| 06-decubito-lateral | v1-c | 0.0032 | 0.0063 | 24 / 6 / 1667 | 13000 / 53300 | 0 / 0 / 1691 | — |
| 06-decubito-lateral | v1-d | 1.0000 | 1.0000 | 30 / 0 / 0 | 0 / 0 | 0 / 0 / 0 | — |
| 06-decubito-lateral | v2 | 0.9971 | 0.9986 | 30 / 0 / 0 | 5200 / 5400 | 0 / 0 / 0 | — |
| 07-falha-canal | v1-a | 1.0000 | 1.0000 | 30 / 0 / 0 | 0 / 0 | 0 / 0 / 0 | — |
| 07-falha-canal | v1-b | 0.6667 | 0.8000 | 30 / 0 / 30 | 0 / 0 | 0 / 0 / 30 | — |
| 07-falha-canal | v1-c | 0.9914 | 0.9957 | 30 / 0 / 4382 | 0 / 0 | 0 / 0 / 4382 | — |
| 07-falha-canal | v1-d | 1.0000 | 1.0000 | 30 / 0 / 0 | 0 / 0 | 0 / 0 / 0 | — |
| 07-falha-canal | v2 | 0.9972 | 0.9986 | 30 / 0 / 0 | 5000 / 5000 | 0 / 0 / 0 | — |
| 08-falha-radar | v1-a | 1.0000 | 1.0000 | 60 / 0 / 0 | 0 / 0 | 60 / 0 / 0 | 0 / 0 |
| 08-falha-radar | v1-b | 1.0000 | 1.0000 | 60 / 0 / 0 | 0 / 0 | 60 / 0 / 0 | 0 / 0 |
| 08-falha-radar | v1-c | 1.0000 | 1.0000 | 60 / 0 / 0 | 0 / 0 | 60 / 0 / 0 | 0 / 0 |
| 08-falha-radar | v1-d | 1.0000 | 1.0000 | 60 / 0 / 0 | 0 / 0 | 60 / 0 / 0 | 0 / 0 |
| 08-falha-radar | v2 | 0.9776 | 0.9856 | 60 / 0 / 0 | 5000 / 5000 | 60 / 0 / 0 | 30000 / 30000 |
| 09-turno-12h | v1-a | 0.8795 | 0.9285 | 120 / 0 / 5299 | 0 / 0 | 60 / 60 / 5359 | 0 / 0 |
| 09-turno-12h | v1-b | 0.8089 | 0.8822 | 120 / 0 / 8314 | 0 / 0 | 120 / 0 / 8314 | 0 / 0 |
| 09-turno-12h | v1-c | 0.8792 | 0.9283 | 120 / 0 / 10363 | 0 / 0 | 60 / 60 / 10423 | 0 / 0 |
| 09-turno-12h | v1-d | 0.8431 | 0.9048 | 120 / 0 / 7407 | 0 / 0 | 120 / 0 / 7407 | 0 / 0 |
| 09-turno-12h | v2 | 0.9968 | 0.9982 | 120 / 0 / 0 | 5000 / 5000 | 120 / 0 / 0 | 30000 / 30000 |
| Total | v1-a | 0.8682 | 0.9203 | 414 / 6 / 8489 | 0 / 1200 | 180 / 60 / 8573 | 0 / 0 |
| Total | v1-b | 0.8363 | 0.8998 | 420 / 0 / 9714 | 0 / 0 | 240 / 0 / 9714 | 0 / 0 |
| Total | v1-c | 0.8677 | 0.9199 | 414 / 6 / 17979 | 0 / 1300 | 180 / 60 / 18063 | 0 / 0 |
| Total | v1-d | 0.8768 | 0.9259 | 420 / 0 / 8679 | 0 / 0 | 240 / 0 / 8679 | 0 / 0 |
| Total | v2 | 0.9944 | 0.9969 | 420 / 0 / 0 | 5000 / 5000 | 240 / 0 / 0 | 30000 / 30000 |

![Distribuição acumulada de latência por detector (CDF)](fig-latency.svg)

[Execuções e matrizes de confusão](runs.csv) · [Eventos individuais](events.csv)

## Reprodução

```sh
cargo run --locked --release -p giro-sim --bin giro-eval -- run --seeds 30 --t-on 1000,3000,5000,10000 --t-off 10000,20000,30000,60000
```

- Sementes usadas em cada cenário — 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29.
- Cada mudança real aceita a primeira detecção do mesmo tipo em até 60000 ms e antes da próxima mudança real.
- Pesos da v2 em ordem A, B, C, D e radar — [1.0000, 1.0000, 1.0000, 1.0000, 1.5000]. Calibração de vazio [80, 80, 80, 80] e de ocupação [1830, 1830, 1830, 1830].
- Entrada com limiar 0.6000 por 5000 ms de evidência. Saída com limiar 0.3000 por 30000 ms contínuos. Intervalo máximo entre leituras de 1000 ms.
- Canal travado com variação de até 3 por 60000 ms. Discordância por 30000 ms com limites 0.3000 e 0.6000.

## Sensibilidade

A [varredura de tempos de confirmação](sweep.csv) usa os mesmos cenários e sementes. A comparação principal mantém os parâmetros iniciais.

![Acurácia da v2 por tempos de entrada e saída](fig-sweep.svg)
