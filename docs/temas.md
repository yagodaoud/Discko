# Temas da comunidade

O que está marcado como pronto funciona no Mac, a partir da versão 1.1.0. Windows e Linux ainda não leem temas.

## A ideia

Como nos sprites do Castle Crashers: a pessoa traz a foto de um lugar qualquer e o Discko passa a morar ali. Uma casa na árvore, uma nave, o quarto dela. O app só precisa saber onde fica cada coisa: a luz, o disco, o braço, a capa que está tocando, a prateleira (recentes, playlists ou fila) e a letra.

Um tema é **uma foto e uma lista de posições**. Nunca tem programa dentro. É isso que permite abrir o tema de um desconhecido.

## O que está pronto no Mac

- **Editor** em Visual › Tema › Criar tema, com três passos: Foto, Peças e Salvar. A foto entra com ⌘V, arrastando ou por arquivo. A sala de verdade aparece embaixo das alças e muda durante o arrasto.
- **Encaixe do disco.** A pessoa veste um contorno na borda do vinil (dois lados, alto e base) e põe um ponto no pino. O app tira daí a câmera inteira, e a conta é exata. Se a foto tem vinil e papéis brancos, o app acha as bordas sozinho e a pessoa só confere.
- **Foto sem toca-discos também serve.** O app pinta o vinil, a base do braço e as capas.
- **Salvar, exportar, abrir, instalar.** Um `.disckotheme` abre com dois cliques. Antes de instalar aparecem nome, autor e licença.
- **Temas nos lugares de sempre**: Ajustes, barra e menu. Botão direito nos Ajustes edita ou manda para o Lixo.
- **Recarrega sozinho** quando a foto ou o `theme.json` muda na pasta. Testado com o editor aberto; a sala usa o mesmo mecanismo, mas ainda não foi testada assim.
- **Dois temas já vêm no app**: Casa na árvore e Nave, em `nativo/temas`. Não dá para mudá-los, mas dá para editar uma cópia.
- **Cor da letra** escolhida por tema.
- **Foto inteira.** Foto 16:9 perderia os lados num MacBook (1,54). O editor completa em cima e embaixo, esticando só a faixa vazia da borda; num monitor 16:9 o acréscimo fica de fora. Embaixo da foto dá para ver a sala em MacBook e Monitor.
- **Marcas de cor.** O pedido manda a IA pintar as capas de rosa `#FF00FF`, o disco de verde `#00FF00` e a base do braço de azul `#0000FF`, sempre chapados. O app acha as marcas, encaixa cada peça (com quantas capas houver na prateleira) e apaga a cor.
- **Pedidos para IA.** A pessoa escreve a ideia, escolhe quantas capas quer na prateleira e copia o pedido e o molde, um desenho com cada peça no lugar. O app não chama nenhuma IA e não guarda chave.

Nos dois testes com um gerador de imagem, a casa na árvore (pedido com molde) saiu quase encaixada na primeira tentativa. A nave, sem toca-discos de propósito, ficou boa com o disco pintado pelo app.

## O formato

Uma pasta com `theme.json` e imagens. O `.disckotheme` é um zip dela.

```json
{
  "format": "discko-theme", "version": 1,
  "id": "casa-na-arvore-7ed65c", "name": "Casa na árvore",
  "author": { "name": "Ana", "link": "https://exemplo.com" },
  "license": "CC-BY-4.0", "source": "ai",
  "mood": "night", "weather": "none",
  "colors": { "swatch": ["#ffb060", "#3a2015"], "light": "#ffa145", "lyrics": "#ffe9c8" },
  "wide": {
    "image": "wide.jpg", "size": [2720, 1530],
    "record": { "center": [979, 1120], "width": 307, "depth": 100, "skew": -35, "perspective": 0.14, "rise": 294, "riseShrink": 0.02, "painted": false },
    "arm": { "base": [1335, 1050], "painted": false },
    "light": [410, 900],
    "cover": { "corners": [[1500, 615], [2101, 614], [2112, 1217], [1502, 1218]], "blank": true },
    "shelf": { "covers": [], "blank": true },
    "lyrics": [690, 548, 760, 400],
    "front": { "paths": [], "mask": "frente.png" }
  }
}
```

| Parte | Precisa? | Observação |
|---|---|---|
| `format`, `version`, `id`, `name` | sim | `id`: letras minúsculas, números e hífens |
| `wide` ou `tall` | pelo menos uma | se faltar uma, a outra é recortada |
| `image`, `size`, `record`, `cover` | sim, em cada foto | posições em pixels do `size` informado |
| `arm`, `light`, `shelf`, `lyrics`, `front` | não | o que faltar não aparece |
| `author`, `license`, `source`, `colors`, `mood`, `weather` | não | a galeria deve exigir os três primeiros |

- `painted: true`: a foto não tem aquilo, e o app pinta. `blank: true`: há um papel branco, e a capa herda a luz dele.
- Em `record`, `width` é meia largura; `depth` e `skew` levam do centro à borda da frente; `perspective` é quanto o fundo encolhe; `rise` e `riseShrink` são a altura. O editor calcula tudo.
- `colors.lyrics`: cor da letra. Sem o campo, o app escolhe.
- `shelf.float: true`: não há prateleira na foto, e as capas boiam de leve no ar. Sem o campo, ficam paradas.
- A fila usa a prateleira, como hoje. Um lugar só para ela ficaria para a versão 2.
- Campo desconhecido é ignorado. `version` maior é recusada com o aviso de atualizar o app.

### Um tema é tratado como hostil

O zip tem até 40 MB e 64 arquivos, e até 40 MB aberto. Cada imagem tem até 20 MB, 8192 pixels de lado e 34 milhões no total, só JPG, PNG ou WebP parados. O tamanho é visto no cabeçalho, antes de abrir a imagem. São recusados `..`, caminho absoluto, pasta, endereço da internet, atalho, nome repetido, senha e tamanho mentiroso. Só vai para o disco o que o `theme.json` cita. Uma foto trazida para o editor é regravada, sem local nem câmera.

### Provas

- `Discko --theme-proof`: as 6 cenas de hoje viram pacote e voltam. São 420 peças comparadas byte a byte, **0 diferentes**.
- Janela inteira, app original contra app novo e contra o pacote (4 cenas, 2 formatos): diferença máxima de 3 níveis em 255, em até 111 canais de cor de uma imagem com milhões. O app original varia de modo parecido entre duas execuções.
- `python3 testes/temas.py build/Discko.app/Contents/MacOS/Discko`: cerca de 100 pacotes quebrados ou maliciosos e 200 com bytes ao acaso. Nenhum derrubou o app, e todo pacote ruim montado à mão foi recusado com mensagem.
- `Discko --theme-fit`: desencaixa e reencaixa as peças das fotos do app. O erro chega a 5 pixels na capa e 31 no disco, em fotos de 1530 e 2720 de largura. É um bom começo, não o fim: por isso as alças.

Também existem `--theme-check`, `--theme-export`, `--theme-pack`, `--theme-install`, `--theme-guide` e `--theme-prompt`.

## A galeria

| | Repositório público no GitHub | Marketplace com envio |
|---|---|---|
| Como entra um tema | pull request; um robô confere e uma pessoa aprova | conta e envio pelo app ou site |
| Como o app lê | um `index.json` com nome, autor, miniatura, link e SHA-256 | uma API |
| Moderação | antes de aparecer, em volume pequeno | contínua: fila, denúncia, bloqueio, recurso |
| Direito de imagem | licença e origem obrigatórias; retirar é apagar a entrada | precisa de termos, canal de denúncia e resposta rápida |
| Segurança | o mesmo leitor do app roda no robô; o hash garante o arquivo | o mesmo, mais contas, senhas, abuso e dados pessoais |
| Custo | perto de zero em dinheiro; tempo de revisão | servidor, armazenamento e, principalmente, gente |
| Limite | quem não usa GitHub depende de ajuda para enviar | poucos |

**Recomendação: o repositório.** O risco de uma galeria é a moderação, não a hospedagem, e o repositório põe uma pessoa antes de cada publicação. O marketplace só vale a pena se a fila de pedidos passar do que se consegue revisar.

**Menor primeiro passo:** nenhum código novo. Um repositório `discko-themes` com 3 a 5 temas da casa, as regras e os arquivos `.disckotheme` para baixar e abrir com dois cliques. Depois, nesta ordem: o robô que confere, o `index.json` com a galeria dentro do app e o envio por formulário para quem não usa GitHub.

Regras mínimas: licença que permita redistribuir, origem declarada (foto própria, IA, desenho), sem personagens, marcas, capas de discos reais ou rostos de terceiros, e um contato para pedir retirada.

## O que falta

**Windows e Linux: nada foi feito.** O formato foi pensado para os dois, mas ainda não foi lido pelo app em Rust. Tamanho aproximado:

| Peça | Onde | Tamanho |
|---|---|---|
| Ler e conferir pasta e zip | arquivo novo | médio, umas 350 linhas |
| Câmera e foto deixam de ser fixas no programa | `camera.rs`, `forno.rs`, `braco.rs`, `lib.rs` | médio, umas 200 linhas em código delicado |
| Pintar vinil e base do braço, capa em perspectiva, frente | `forno.rs` | médio, umas 250 linhas |
| Escolher, instalar, recarregar, associar o arquivo | `settings.rs`, instaladores | pequeno, umas 150 linhas |
| Editor | arquivo novo | grande, umas 800 linhas; pode esperar |

Os testes de `testes/temas.py` servem para o PC se ele tiver um `--theme-check` igual.

**No Mac:**

- Testar o editor com gente de verdade. Os testes usaram cliques simulados, fora da tela; arrastar a foto do Finder, os painéis de abrir e salvar e o alerta de instalação ainda não foram usados à mão.
- A janela em pé com só uma foto deitada recorta demais: a letra e a prateleira podem sair cortadas. O editor pede uma foto em pé.
- Quando o toca-discos cobre a capa, o app recorta só o disco. A caixa precisa ser contornada em "Na frente".
- A máscara com transparência é lida, mas o editor ainda não deixa escolher uma.

## Riscos

- **Imagem sem direito** é o maior. Só regra e revisão resolvem; o app não tem como saber.
- **Tema feio ou desencaixado** faz o Discko parecer malfeito. Por isso a revisão e o molde.
- **O formato vira promessa.** Depois do primeiro tema público, a versão 1 precisa abrir para sempre. Convém ler no PC antes de divulgar.
- **Falha no leitor de imagens do sistema.** Os limites reduzem o risco, mas não acabam com ele.

## O que o dono precisa decidir

1. Galeria por repositório, como recomendado, ou marketplace?
2. Quem revisa os pedidos, e em quanto tempo?
3. Imagens de IA entram? Sugestão: sim, sempre com a origem declarada.
4. Quais licenças valem na galeria? Sugestão: CC0, CC BY e CC BY-NC.
5. O editor sai no Mac antes de o PC ler temas, ou os dois juntos? Sugestão: primeiro o leitor no PC, para firmar o formato.
6. O editor é para todos ou começa como experimental?
