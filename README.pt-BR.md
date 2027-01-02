<img src="icon/discko.svg" width="112" alt="">

# Discko

[Site](https://discko.vercel.app/pt) · [English](README.md)

Um toca-discos aconchegante pro seu segundo monitor. Mostra num vinil o que está tocando no computador. Pra macOS, Windows e Linux. Código nativo, sem Electron, leve de CPU e memória.

![Discko](docs/discko.webp)

## Instalar

| | Baixar |
|---|---|
| **Windows** 10 ou 11 | [Instalador](https://github.com/yagodaoud/Discko/releases/latest/download/Discko-Windows-Setup.exe) · [zip portátil](https://github.com/yagodaoud/Discko/releases/latest/download/Discko-Windows-Portable.zip) |
| **macOS** 14 ou mais novo, chip Apple ou Intel | [Discko.dmg](https://github.com/yagodaoud/Discko/releases/latest/download/Discko.dmg) |
| **Linux** x86-64 | [AppImage](https://github.com/yagodaoud/Discko/releases/latest/download/Discko-Linux-x86_64.AppImage) · [.deb](https://github.com/yagodaoud/Discko/releases/latest/download/Discko-Linux-amd64.deb) · [tar.gz](https://github.com/yagodaoud/Discko/releases/latest/download/Discko-Linux-x86_64.tar.gz) |

O app não tem certificado pago, então o sistema avisa na primeira vez:

- **Windows:** clique em **Mais informações** e em **Executar assim mesmo**.
- **macOS:** arraste o Discko pra Aplicativos e abra; depois vá em **Ajustes do Sistema → Privacidade e Segurança** e clique em **Abrir Mesmo Assim**.
- **Linux:** torne o AppImage executável (`chmod +x`). Precisa de Ubuntu 20.04, Debian 11 ou mais novo.

O Discko olha o GitHub uma vez por dia. Quando sai versão nova, aparece um botão no canto de cima, à esquerda: é só clicar e o app se atualiza. No `.deb`, o botão abre a página de download.

O app fala português e inglês. Ele segue o idioma do sistema, e dá pra trocar nos Ajustes.

## O que faz

- Acompanha o Spotify e o Spotifast em todos os sistemas, o Apple Music no Mac, o YouTube Music no navegador e qualquer outro app de música no Windows e no Linux
- Play, pausa, pular, avançar, volume, aleatório e repetir, com seus álbuns recentes na prateleira
- Letra sincronizada na parede; clique num verso pra pular até ele
- Cenas de manhã, hora dourada, noite, chuva, neve e cidade, ou nas cores da capa do álbum
- As salas Casa na árvore e Nave, e um editor pra criar seu próprio tema
- Luz do abajur, cor do toca-discos, madeira e clima do seu jeito nas cenas do app
- Janela, tela cheia ou um relógio quando a música para
- Papel de parede ao vivo atrás dos ícones, no Mac e no Windows

**Fila e busca no Spotify** são opcionais. Precisam de Spotify Premium e de um app seu no Spotify, de graça; o Discko mostra o passo a passo. Não existe servidor do Discko. As letras vêm do [LRCLIB](https://lrclib.net).

## Crie seu tema

![Uma sala feita com IA, antes e depois de o Discko pôr o disco e as capas no lugar](docs/themes.webp)

Um tema é uma foto mais o lugar de cada peça. Vá em **Ajustes → Criar tema**:

1. Cole uma foto com ⌘V ou Ctrl+V, ou arraste uma. Não tem foto? Escreva uma ideia e copie o pedido e o molde pra IA de imagem que você usa.
2. Arraste a luz, o disco, as capas e a letra pro lugar. Nas fotos feitas com o pedido, as peças vêm em cores fortes, e o Discko acha tudo sozinho.
3. Salve ou exporte um arquivo `.disckotheme` pra compartilhar. Ele abre com dois cliques.

Um tema só tem imagens e posições, nunca código, e o mesmo arquivo serve no Mac, no Windows e no Linux. O [formato](docs/themes.md) está documentado em inglês.

## Dentro do Spotify

Usa o [Spicetify](https://spicetify.app)? O Discko também é uma [extensão](spicetify/README.md) que abre a sala dentro do app do Spotify no computador.

## Compilar

```sh
git clone https://github.com/yagodaoud/Discko.git
cd Discko
```

**macOS** (Swift, em `mac/`) precisa das ferramentas de linha de comando da Apple: `sh build.sh` e depois `open build/Discko.app`.

**Windows e Linux** (Rust, em `pc/`) precisam do [Rust](https://rustup.rs): `cd pc` e depois `cargo run --release -p app`.

## Apoiar

O Discko é de graça. Se gostou, dá pra me pagar um café:

[![GitHub Sponsors](https://img.shields.io/badge/GitHub_Sponsors-EA4AAA?style=for-the-badge&logo=githubsponsors&logoColor=white)](https://github.com/sponsors/yagodaoud)
[![Ko-fi](https://img.shields.io/badge/Ko--fi-FF5E5B?style=for-the-badge&logo=kofi&logoColor=white)](https://ko-fi.com/yagodaoud)

- **Pix (chave aleatória):** `630e3820-672f-41b4-b9d3-277e46708acf`
- **Bitcoin:** `bc1quzsglc3w6v6sks8mtrlk2jmxk835hqmvffty7w`

## Licença

[MIT](LICENSE). Sem ligação com Spotify, Apple ou Spotifast.
