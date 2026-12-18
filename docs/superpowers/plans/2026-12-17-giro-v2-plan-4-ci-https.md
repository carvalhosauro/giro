# Giro v2 — Plano 4 · Integração contínua e HTTPS

O [repositório público](https://github.com/carvalhosauro/giro) distribui o código e os resultados reproduzíveis. A demonstração com os dez leitos continua local. A publicação externa foi adiada pelo autor até a contratação da VPS e do domínio.

## Verificações automáticas

O [workflow Giro](../../../.github/workflows/ci.yml) roda em cada envio, pull request ou execução manual. Consulte as [execuções no GitHub Actions](https://github.com/carvalhosauro/giro/actions/workflows/ci.yml).

- **Reprodução.** Compila o painel, testa o TypeScript, verifica Rust com rustfmt e Clippy, executa os testes do workspace e compila o núcleo para RISC-V. Regenera os seis arquivos em uma pasta temporária e compara o conteúdo byte a byte com [results](../../../results).
- **Consistência.** O [verificador](../../../scripts/check-results.py) reconstrói as matrizes, confere pares de eventos, percentis e contagens da CDF e testa alterações em cópias temporárias. A comparação admite qualquer ordem de desempenho entre os detectores. Mudanças intencionais de acurácia devem ser explicadas na revisão.
- **Integração.** Cria credenciais e volumes exclusivos no executor, sobe a frota, o Mosquitto, o servidor e o proxy HTTPS. Verifica ACL, certificados, sessões, WebSocket, falhas, recuperação e higienização. O [teste do painel](../../../scripts/check-panel.cjs) usa Chromium com os três perfis. As etapas que alteram a demonstração são sequenciais.

Para comparar os resultados localmente, use Python 3.10 ou posterior e Rust 1.100.1. Execute na raiz do repositório.

```sh
out=$(mktemp -d)
cargo run --release --locked -p giro-sim --bin giro-eval -- run --out "$out"
diff -qr results "$out"
python3 scripts/check-results.py --self-test "$out"
```

O [roteiro do painel](2026-12-17-giro-v2-plan-3-panel.md) descreve os fluxos. Os testes de navegador e de falhas reiniciam a demonstração. Execute-os em uma cópia isolada, com credenciais próprias. Na CI, a limpeza mínima é de 1 s. A configuração padrão permanece em 20 minutos.

## Ensaio local de HTTPS

O arquivo [compose.https.yaml](../../../compose.https.yaml) adiciona o [Caddy](../../../infra/Caddyfile) à instalação local. Por padrão, as portas ficam acessíveis apenas no computador que executa o Docker.

```sh
./scripts/bootstrap.sh
docker compose -f compose.yaml -f compose.https.yaml up -d --build
./scripts/check-https.sh
```

O script verifica o redirecionamento, a cadeia do certificado local, o atributo Secure dos cookies, a recusa de origem incorreta e a abertura do WebSocket autenticado. Extrai apenas o certificado público da autoridade local para `.giro/proxy.crt`. A confiança fica restrita ao processo de teste. O navegador pode emitir um aviso de certificado em `https://localhost:19443`. O [acesso local padrão](http://127.0.0.1:18080/) permanece disponível.

```sh
curl --cacert .giro/proxy.crt https://localhost:19443/health
docker compose -f compose.yaml -f compose.https.yaml down
```

O comando de encerramento preserva os volumes. A API de automação usa o token apenas no endereço local. O proxy descarta o cabeçalho Authorization e aceita as sessões do navegador.

## Quando houver VPS e domínio

1. Instale Docker com Compose na VPS e aponte o DNS escolhido para o servidor. Reserve as portas TCP 80 e 443 para o Caddy. Mantenha o MQTT, o simulador e o banco na rede privada.
2. Obtenha o código na VPS e execute `./scripts/bootstrap.sh` para criar credenciais novas. Mantenha as chaves e os volumes sob controle do administrador. Compartilhe somente a senha de demonstração por um canal privado.
3. Configure o domínio real e as portas na VPS. As variáveis abaixo habilitam acesso externo apenas quando definidas explicitamente.

```sh
export GIRO_DOMAIN=demo.example.org
export GIRO_BIND_IP=0.0.0.0
export GIRO_REDIRECT_PORT=80
export GIRO_HTTPS_PORT=443
docker compose -f compose.yaml -f compose.https.yaml up -d --build
curl -fsS "https://$GIRO_DOMAIN/health"
```

4. Verifique o certificado público, o login, o WebSocket e a recuperação dos dez leitos pelo navegador externo. O limite de tentativas de login é compartilhado por conexões que chegam do mesmo proxy. O perfil Demonstração permite reiniciar o servidor e restaurar todos os leitos. Reserve uma instância exclusiva para a banca.

A CI executa verificações sem publicar a aplicação ou acessar uma VPS. O Plano 5 prevê o firmware opcional no Wokwi. A revisão do texto do TCC é uma entrega separada.
