<div align="center">

<img src="../../src-tauri/icons/128x128@2x.png" alt="" width="128" height="128">

# Marswind

**Legendas e tradução ao vivo do áudio do seu computador. Totalmente offline.**

[![Licença: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)
[![Plataforma: macOS 14.4+](https://img.shields.io/badge/platform-macOS%2014.4%2B-lightgrey.svg)](#plataformas)
[![Version](https://img.shields.io/badge/version-0.2.2-brightgreen.svg)](https://github.com/glenau/marswind/releases/latest)

[English](../../README.md) ·
[Русский](README.ru.md) ·
[Deutsch](README.de.md) ·
[Español](README.es.md) ·
[Français](README.fr.md) ·
[Italiano](README.it.md) ·
**Português** ·
[Polski](README.pl.md) ·
[Türkçe](README.tr.md) ·
[Українська](README.uk.md) ·
[中文](README.zh.md) ·
[日本語](README.ja.md) ·
[한국어](README.ko.md)

<img src="../screenshot.png" alt="A janela do Marswind: o original à esquerda, a tradução para espanhol à direita" width="900">

</div>

O Marswind cria legendas em tempo real para o áudio do seu Mac, seja de um
vídeo, de uma chamada ou de um ficheiro local. Com a tradução ativa, o texto
traduzido aparece ao lado do original à medida que a pessoa fala.

## Funcionalidades

- Capta todo o áudio do sistema ou apenas o de uma aplicação através do Core
  Audio, sem controladores de áudio virtuais.
- Deteta automaticamente a língua falada e transcreve-a em tempo real. Nas
  definições é também possível escolher a língua de origem.
- Instala, dentro da aplicação, seis modelos Whisper e quatro modelos de
  tradução. Apresenta o tamanho, a licença e o progresso e verifica as
  transferências por SHA-256.
- Guarda as transcrições no **Histórico** local e permite exportá-las como
  texto, SRT ou JSON.
- Inclui quatro exemplos de áudio, temas claro e escuro e texto de tamanho
  ajustável.

### Idiomas

A interface e a tradução estão disponíveis em inglês, russo, alemão, espanhol,
francês, italiano, português, polaco, turco, ucraniano, chinês, japonês e
coreano. O reconhecimento de fala abrange as línguas suportadas pelo Whisper.
No primeiro arranque, o Marswind utiliza a primeira língua do sistema que seja
suportada para a interface e para a tradução. Se nenhuma for suportada, utiliza
o inglês.

## Como funciona

O Marswind converte o áudio para mono a 16 kHz. O Silero deteta os trechos com
fala, o whisper.cpp transcreve-os e o llama.cpp traduz os fragmentos confirmados
num processo separado. Durante o carregamento dos modelos, o áudio fica numa
memória intermédia. O Whisper pode reutilizar a saída do codificador na
deteção automática da língua. Em Apple Silicon, a versão padrão limita o
contexto do codificador para áudio em inglês com o Large v3 Turbo. Nessa
plataforma, o Silero reutiliza o estado dos blocos já processados quando a
mesma janela de áudio aumenta.

[Arquitetura](../ARCHITECTURE.md) · [Medições de desempenho](../PERFORMANCE.md) · [Guia de testes](../../tests/README.md)

## Plataformas

O Marswind suporta **macOS 14.4 ou posterior** em Apple Silicon e Intel.
A captura de áudio ainda está indisponível em Windows e Linux.

Recomendam-se 8 GB de RAM para o reconhecimento e 16 GB com tradução. Um
modelo de reconhecimento, o Silero e um modelo de tradução opcional ocupam,
no total, cerca de 80 MB a 6,7 GB em disco.
[Tamanhos e licenças dos modelos](../MODELS.md)

## Instalação

### Descarregar

Na [versão mais recente](https://github.com/glenau/marswind/releases/latest),
escolha a imagem `-arm64.dmg` para Apple Silicon ou `-x86_64.dmg` para Intel.
Abra-a e arraste o Marswind para **Aplicações**.

A aplicação tem uma assinatura ad hoc. Se o macOS bloquear a primeira
abertura, verifique a imagem com a soma SHA-256 publicada. Em seguida, aceda
a **Definições do Sistema → Privacidade e Segurança** e confirme a abertura
do Marswind.

### Primeiro arranque

1. Em **Definições → Modelos**, instale um modelo de reconhecimento. O Marswind
   descarrega também o Silero VAD. Para traduzir, instale um modelo de tradução
   e escolha a língua de destino em **Geral**. Sem um modelo de tradução,
   o Marswind mostra apenas o texto original.
2. Carregue em **Começar a ouvir** e autorize a gravação do áudio do sistema
   quando o macOS pedir.
3. Reproduza algo com fala ou um dos exemplos em **Definições → Geral**.

No modo **Automático**, o Marswind utiliza o modelo recomendado para a
quantidade de RAM assim que este for instalado. Até lá, utiliza o primeiro
modelo da respetiva categoria que já esteja instalado, pela ordem do catálogo.

| RAM | Reconhecimento | Tradução |
|---|---|---|
| 16 GB ou mais | Large v3 Turbo (compressed) | Qwen3 4B Instruct |
| De 8 GB a menos de 16 GB | Small | Qwen3 1.7B |
| Menos de 8 GB | Base | Qwen3 1.7B |

Em **Definições → Geral** pode escolher um modelo específico. **Tencent Hy-MT3
1.8B** é uma alternativa compacta para tradução.

### Atualizar

Abra **Definições → Sobre → Procurar atualizações**. Se houver uma versão
mais recente, selecione **Descarregar**. O Marswind verifica a imagem para o
seu Mac com a soma SHA-256 publicada e mostra-a no Finder. Em seguida, arraste
a aplicação para **Aplicações**.

### Compilar a partir do código-fonte

Instale as ferramentas de linha de comandos do Xcode (`xcode-select --install`),
[Rust](https://rustup.rs) estável, [Node.js](https://nodejs.org) 20 ou posterior
com npm e [CMake](https://cmake.org).

```bash
git clone https://github.com/glenau/marswind.git
cd marswind
bash scripts/install-macos.sh
```

O script instala as versões fixadas das dependências npm quando necessário.
Compila, assina e verifica a aplicação e copia-a para
`/Applications/Marswind.app`. Para instalar uma versão mais recente, atualize o
código-fonte, feche o Marswind e volte a executar o script.

## Desenvolvimento e testes

`npm run dev:macos` compila e arranca uma aplicação de depuração assinada.
`npm run check` verifica os tipos de Svelte e TypeScript.
`npm run build:dmg` cria uma imagem de disco e o respetivo ficheiro SHA-256.
[Desenvolvimento](../../CONTRIBUTING.md) · [Testes](../../tests/README.md) · [Publicação](../RELEASING.md)

## Privacidade

O áudio é processado em memória. Os modelos escolhidos são descarregados uma
vez e depois funcionam offline. A aplicação acede à rede a pedido para os
modelos e as atualizações. As transcrições ficam na pasta de dados da aplicação
e podem ser eliminadas no Histórico. O Marswind funciona sem conta e sem
telemetria.

## Licença

O código-fonte é distribuído sob a [licença MIT](../../LICENSE).
[Licenças de terceiros](../../THIRD-PARTY-NOTICES.md) · [Licenças dos modelos](../MODELS.md#licenses)
